package app.justmaple.aperture.ui

import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import app.justmaple.aperture.data.Photo
import app.justmaple.aperture.data.ThumbnailTiles
import kotlinx.coroutines.CancellationException

@Stable
internal class TileImage(initial: ImageBitmap?) {
    var image by mutableStateOf(initial)
    var failed by mutableStateOf(false)
    private var remembered = initial != null

    /** Stands in for the image still being saved, so a failure drops it as it does a remembered one. */
    fun arrivedEarly(next: ImageBitmap) {
        remembered = true
        image = next
        failed = false
    }

    fun loaded(next: ImageBitmap?) {
        remembered = false
        image = next
        failed = next == null
    }

    // A remembered bitmap only fills the cell while the load runs; today's failure display wins once it fails.
    fun failedToLoad() {
        if (remembered) image = null
        remembered = false
        failed = true
    }
}

@Composable
internal fun rememberTileImage(
    photo: Photo,
    tiles: ThumbnailTiles,
    fit: Boolean,
    revision: String?,
): TileImage {
    val tile =
        remember(photo.key) {
            TileImage(gridTile(photo, tiles, fit, revision)?.asImageBitmap())
        }
    LaunchedEffect(photo.key, revision, fit) {
        try {
            val edge = if (fit) 2048 else ThumbnailTiles.TILE_EDGE
            val saved = tiles.load(photo, edge, revision) { tile.arrivedEarly(it.asImageBitmap()) }
            tile.loaded(saved?.asImageBitmap())
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (_: Exception) {
            tile.failedToLoad()
        }
    }
    return tile
}

// Preview opens on the tile the grid last drew, as on iPhone, until its larger preview decodes.
private fun gridTile(photo: Photo, tiles: ThumbnailTiles, fit: Boolean, revision: String?) =
    if (fit) tiles.fitted(photo, revision) ?: tiles.cached(photo, revision) ?: tiles.cached(photo, null)
    else tiles.cached(photo, revision)
