package app.justmaple.aperture.data

import android.graphics.Bitmap
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive

/** Loads grid tiles, visible first; only the 512 px ones are remembered. */
internal class ThumbnailTiles(
    val cache: ThumbnailBitmapCache,
    private val queue: WantedLoadQueue = WantedLoadQueue(DECODE_SLOTS),
    private val decode: suspend (Photo, Int) -> Bitmap?,
) {
    fun cached(photo: Photo, revision: String?): Bitmap? = cache[key(photo, TILE_EDGE, revision)]

    suspend fun load(photo: Photo, edge: Int, revision: String?): Bitmap? {
        val bitmap = queue.run(photo.uri.toString()) { decode(photo, edge) } ?: return null
        currentCoroutineContext().ensureActive()
        if (edge == TILE_EDGE) cache.put(key(photo, edge, revision), bitmap)
        return bitmap
    }

    /**
     * What the grid shows, best first (on screen, a page ahead, a page behind), as photo URIs. Waiting
     * loads start in this order and these tiles are never evicted from the cache.
     */
    fun want(photoUris: List<String>) {
        queue.setWanted(photoUris)
        cache.pin(photoUris.toSet())
    }

    private fun key(photo: Photo, edge: Int, revision: String?) =
        TileKey(photo.uri.toString(), photo.key, edge, revision)

    companion object {
        const val TILE_EDGE = 512
        val DECODE_SLOTS = (Runtime.getRuntime().availableProcessors() / 2).coerceIn(2, 6)
    }
}

/**
 * The photo URIs a grid wants, best first: [onScreen] in order, then as many again after the last one,
 * then as many again before the first (nearest first). [ordered] is the grid's photo order.
 */
internal fun wantedTileUris(onScreen: List<String>, ordered: List<String>, indexOf: Map<String, Int>): List<String> {
    val positions = onScreen.mapNotNull(indexOf::get)
    val first = positions.minOrNull() ?: return emptyList()
    val last = positions.max()
    val page = last - first + 1
    val ahead = ordered.subList(last + 1, minOf(ordered.size, last + 1 + page))
    val behind = ordered.subList(maxOf(0, first - page), first).asReversed()
    return ordered.subList(first, last + 1) + ahead + behind
}
