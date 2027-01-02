package app.justmaple.aperture.ui

import app.justmaple.aperture.data.NativeBridge
import app.justmaple.aperture.data.Photo
import app.justmaple.aperture.data.ThumbnailTiles
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.delay
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

private const val PLACE_LIMIT_MS = 1_000L
private const val PREVIEW_EDGE = 2048

/**
 * Large photos for tiles wider than the grid's small pictures are sharp at. The tile's thumbnail stands in
 * until the larger one is decoded.
 */
internal class BrowseGridWholes(private val tiles: ThumbnailTiles, private val onReady: () -> Unit) {
    private class Ready(val load: GridLoad, val pixels: GridPixels, val sharp: Boolean)

    private val loads = GridLoads()
    private val ready = ArrayDeque<Ready>()

    /** Once a frame: hands over at most one photo, each being several megabytes to copy, and starts the next. */
    fun update(grid: Long, scope: CoroutineScope, photoAt: (Int) -> Photo?, revisionOf: (Photo) -> String?) {
        ready.removeFirstOrNull()?.let { next ->
            // A crop or a turn gives the photo another shape than its file's header says.
            NativeBridge.gridSetAspect(grid, next.load.id, next.pixels.width.toFloat() / next.pixels.height)
            NativeBridge.gridDeliverWhole(
                grid, next.load.id, next.pixels.width, next.pixels.height, next.pixels.rgba, next.sharp)
        }
        generateSequence { NativeBridge.gridNextWholeDropped(grid).takeIf { it >= 0 } }.forEach(::stop)
        generateSequence { NativeBridge.gridNextWholeRequest(grid).takeIf { it >= 0 } }.forEach { id ->
            val photo = photoAt(id)
            stop(id)
            if (photo == null) NativeBridge.gridFailWhole(grid, id)
            else loads.start(scope, id) { load(grid, it, photo, NativeBridge.gridWholeSide(grid), revisionOf(photo)) }
        }
    }

    val isWaiting get() = ready.isNotEmpty()

    fun stop(id: Int) {
        loads.stop(id)
        ready.removeAll { it.load.id == id }
    }

    fun stopAll() {
        loads.stopAll()
        ready.clear()
    }

    fun renumber(next: Map<Int, Int>) {
        ready.removeAll { it.load.id !in next }
        val waiting = ready.map { it.load }.toSet()
        loads.renumber(next)
        // A load that has finished is no longer among the loads, but its photo may still wait here.
        waiting.filterNot(loads::holds).forEach { it.id = next.getValue(it.id) }
    }

    private suspend fun load(grid: Long, load: GridLoad, photo: Photo, side: Int, revision: String?) = coroutineScope {
        val patience = launch {
            delay(PLACE_LIMIT_MS)
            NativeBridge.gridWaitWhole(grid, load.id)
            onReady()
        }
        tiles.cached(photo, revision)?.let { small ->
            show(load, withContext(Dispatchers.Default) { runCatching { wholePixels(small, side) }.getOrNull() }, false)
        }
        val caller = currentCoroutineContext().minusKey(Job)
        val large = withContext(Dispatchers.Default) {
            runCatching {
                tiles.load(photo, PREVIEW_EDGE, revision) { early ->
                    val ready = wholePixels(early, side)
                    withContext(caller) {
                        patience.cancel()
                        NativeBridge.gridWaitWhole(grid, load.id)
                        show(load, ready, false)
                    }
                }?.let { wholePixels(it, side) }
            }.getOrNull()
        }
        ensureActive()
        patience.cancel()
        if (large != null) show(load, large, true)
        else {
            NativeBridge.gridFailWhole(grid, load.id)
            onReady()
        }
    }

    private fun show(load: GridLoad, pixels: GridPixels?, sharp: Boolean) {
        if (pixels == null) return
        // A sharp photo makes a stand-in that is still waiting pointless.
        ready.removeAll { it.load === load }
        ready.addLast(Ready(load, pixels, sharp))
        onReady()
    }
}
