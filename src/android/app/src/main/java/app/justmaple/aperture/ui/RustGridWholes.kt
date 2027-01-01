package app.justmaple.aperture.ui

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Rect
import app.justmaple.aperture.data.NativeBridge
import app.justmaple.aperture.data.Photo
import app.justmaple.aperture.data.ThumbnailTiles
import java.nio.ByteBuffer
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlin.math.max
import kotlin.math.roundToInt

private const val PLACE_LIMIT_MS = 1_000L
private const val PREVIEW_EDGE = 2048

private class WholePixels(val width: Int, val height: Int, val rgba: ByteBuffer)

/**
 * Large, uncropped photos for the Rust grid's largest zoom (#6876), where every photo fills the width.
 * The tile's thumbnail stands in until the larger one is decoded.
 */
internal class RustGridWholes(private val tiles: ThumbnailTiles) {
    private class Ready(val id: Int, val pixels: WholePixels, val sharp: Boolean)

    private val loads = HashMap<Int, Job>()
    private val ready = ArrayDeque<Ready>()

    /** Once a frame: hands over at most one photo, each being several megabytes to copy, and starts the next. */
    fun update(grid: Long, scope: CoroutineScope, edited: Set<Int>, photoAt: (Int) -> Photo?) {
        ready.removeFirstOrNull()?.let { next ->
            if (next.sharp) loads.remove(next.id)
            NativeBridge.gridSetAspect(grid, next.id, next.pixels.width.toFloat() / next.pixels.height)
            NativeBridge.gridDeliverWhole(
                grid, next.id, next.pixels.width, next.pixels.height, next.pixels.rgba, next.sharp)
        }
        generateSequence { NativeBridge.gridNextWholeDropped(grid).takeIf { it >= 0 } }.forEach(::stop)
        generateSequence { NativeBridge.gridNextWholeRequest(grid).takeIf { it >= 0 } }.forEach { id ->
            val photo = photoAt(id)
            stop(id)
            if (photo == null) NativeBridge.gridFailWhole(grid, id)
            else loads[id] = scope.launch { load(grid, id, photo, NativeBridge.gridWholeSide(grid), id in edited) }
        }
    }

    fun stop(id: Int) {
        loads.remove(id)?.cancel()
        ready.removeAll { it.id == id }
    }

    fun stopAll() {
        loads.values.forEach { it.cancel() }
        loads.clear()
        ready.clear()
    }

    private suspend fun load(grid: Long, id: Int, photo: Photo, side: Int, isEdited: Boolean) = coroutineScope {
        val patience = launch {
            delay(PLACE_LIMIT_MS)
            NativeBridge.gridWaitWhole(grid, id)
        }
        tiles.cached(photo, null)?.takeIf { !isEdited }?.let { small ->
            show(id, withContext(Dispatchers.Default) { runCatching { wholePixels(small, side) }.getOrNull() }, false)
        }
        val caller = currentCoroutineContext().minusKey(Job)
        var delivered = false
        val large = withContext(Dispatchers.Default) {
            runCatching {
                tiles.load(photo, PREVIEW_EDGE, null) { early ->
                    val ready = wholePixels(early, side)
                    withContext(caller) {
                        patience.cancel()
                        show(id, ready, true)
                    }
                    delivered = true
                }
                    ?.takeIf { !delivered }
                    ?.let { wholePixels(it, side) }
            }.getOrNull()
        }
        patience.cancel()
        if (delivered) return@coroutineScope
        if (large == null) {
            loads.remove(id)
            NativeBridge.gridFailWhole(grid, id)
        } else {
            show(id, large, true)
        }
    }

    private fun show(id: Int, pixels: WholePixels?, sharp: Boolean) {
        if (pixels == null) return
        // A sharp photo makes a stand-in that is still waiting pointless.
        ready.removeAll { it.id == id }
        ready.addLast(Ready(id, pixels, sharp))
    }
}

private fun wholePixels(source: Bitmap, side: Int): WholePixels {
    val scale = minOf(1f, side.toFloat() / max(source.width, source.height))
    val width = (source.width * scale).roundToInt().coerceAtLeast(1)
    val height = (source.height * scale).roundToInt().coerceAtLeast(1)
    val software = if (source.config == Bitmap.Config.HARDWARE) source.copy(Bitmap.Config.ARGB_8888, false) else source
    val whole = Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888)
    Canvas(whole).drawBitmap(software, null, Rect(0, 0, width, height), Paint(Paint.FILTER_BITMAP_FLAG))
    val rgba = ByteBuffer.allocateDirect(width * height * 4)
    whole.copyPixelsToBuffer(rgba)
    whole.recycle()
    if (software !== source) software.recycle()
    rgba.rewind()
    return WholePixels(width, height, rgba)
}
