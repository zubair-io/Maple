package app.justmaple.aperture.data

import android.graphics.Bitmap
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive

/**
 * Loads grid tiles, visible first. The 512 px ones are remembered, and so is the last larger image
 * (Preview's, or the editor's settled frame), so the photo is back at once when a rotation rebuilds the screen.
 */
internal class ThumbnailTiles(
    val cache: ThumbnailBitmapCache,
    private val queue: WantedLoadQueue = WantedLoadQueue(DECODE_SLOTS),
    private val decode: suspend (Photo, Int, early: suspend (Bitmap) -> Unit) -> Bitmap?,
) {
    @Volatile private var lastFitted: Pair<TileKey, Bitmap>? = null

    fun cached(photo: Photo, revision: String?): Bitmap? = cache[key(photo, TILE_EDGE, revision)]

    fun fitted(photo: Photo, revision: String?): Bitmap? =
        lastFitted?.takeIf { (held, _) -> held == key(photo, held.edge, revision) }?.second

    /** The editor's own settled frame of [photo] at [revision], for its stand-in after a rotation. */
    fun keepFitted(photo: Photo, revision: String?, bitmap: Bitmap) {
        lastFitted = key(photo, maxOf(bitmap.width, bitmap.height), revision) to bitmap
    }

    /** A photo nobody has seen yet hands its picture to [early] before its derivative is saved and returned. */
    suspend fun load(
        photo: Photo,
        edge: Int,
        revision: String?,
        early: suspend (Bitmap) -> Unit = {},
    ): Bitmap? {
        val bitmap =
            queue.run(photo.uri.toString()) {
                decode(photo, edge) { first ->
                    remember(photo, edge, revision, first)
                    early(first)
                }
            } ?: return null
        remember(photo, edge, revision, bitmap)
        return bitmap
    }

    private suspend fun remember(photo: Photo, edge: Int, revision: String?, bitmap: Bitmap) {
        currentCoroutineContext().ensureActive()
        if (edge == TILE_EDGE) cache.put(key(photo, edge, revision), bitmap)
        else lastFitted = key(photo, edge, revision) to bitmap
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
