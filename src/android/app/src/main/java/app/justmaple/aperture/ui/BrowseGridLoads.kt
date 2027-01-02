package app.justmaple.aperture.ui

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Rect
import app.justmaple.aperture.generated.GridContract
import java.nio.ByteBuffer
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch

/** One photo on its way; [id] follows the photo when the grid lists its photos anew. */
internal class GridLoad(var id: Int) {
    var job: Job? = null
}

/** The loads under way, by photo index. */
internal class GridLoads {
    private val loads = HashMap<Int, GridLoad>()

    fun start(scope: CoroutineScope, id: Int, work: suspend (GridLoad) -> Unit) {
        stop(id)
        val load = GridLoad(id)
        loads[id] = load
        load.job = scope.launch {
            work(load)
            if (holds(load)) loads.remove(load.id)
        }
    }

    fun holds(load: GridLoad) = loads[load.id] === load

    fun stop(id: Int) {
        loads.remove(id)?.job?.cancel()
    }

    fun stopAll() {
        val before = loads.values.toList()
        loads.clear()
        before.forEach { it.job?.cancel() }
    }

    /** [next] gives each old index its new one; the load of a photo without one stops. */
    fun renumber(next: Map<Int, Int>) {
        val before = loads.values.toList()
        loads.clear()
        for (load in before) {
            val id = next[load.id]
            if (id == null) load.job?.cancel()
            else {
                load.id = id
                loads[id] = load
            }
        }
    }
}

internal class GridPixels(val width: Int, val height: Int, val rgba: ByteBuffer)

/** A photo small enough for one of the grid's tiles. */
internal fun tilePixels(source: Bitmap): GridPixels =
    scaledPixels(source, min(
        GridContract.PHOTO_LONG.toFloat() / max(source.width, source.height), GridContract.PHOTO_SHORT.toFloat() / min(source.width, source.height)))

/** A photo at most [side] long. */
internal fun wholePixels(source: Bitmap, side: Int): GridPixels =
    scaledPixels(source, side.toFloat() / max(source.width, source.height))

private fun scaledPixels(source: Bitmap, fit: Float): GridPixels {
    val scale = min(1f, fit)
    val width = (source.width * scale).roundToInt().coerceAtLeast(1)
    val height = (source.height * scale).roundToInt().coerceAtLeast(1)
    val software = if (source.config == Bitmap.Config.HARDWARE) source.copy(Bitmap.Config.ARGB_8888, false) else source
    val scaled = Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888)
    Canvas(scaled).drawBitmap(software, null, Rect(0, 0, width, height), Paint(Paint.FILTER_BITMAP_FLAG))
    val rgba = ByteBuffer.allocateDirect(width * height * 4)
    scaled.copyPixelsToBuffer(rgba)
    scaled.recycle()
    if (software !== source) software.recycle()
    rgba.rewind()
    return GridPixels(width, height, rgba)
}
