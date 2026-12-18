package app.justmaple.aperture.data

import android.app.ActivityManager
import android.content.ComponentCallbacks2
import android.content.Context
import android.graphics.Bitmap

/** The identity of one decoded grid tile: a different photo, folder, size or revision is a different key. */
internal data class TileKey(val photoUri: String, val photoKey: String, val edge: Int, val revision: String?)

/**
 * Decoded grid tiles, kept only so a tile that scrolls back in has pixels on its first frame. Every
 * tile still runs its normal load and freshness check and replaces what was cached. The tiles the grid
 * pins (on screen plus a page) are never evicted.
 */
internal class ThumbnailBitmapCache(val maxBytes: Long) {
    private val bitmaps = PinnedByteLru<TileKey, Bitmap, String>(maxBytes, Bitmap::getByteCount, TileKey::photoUri)

    val bytes: Int
        get() = bitmaps.bytes.toInt()

    operator fun get(key: TileKey): Bitmap? = bitmaps[key]

    fun put(key: TileKey, bitmap: Bitmap) {
        bitmaps.put(key, bitmap)
    }

    /** Replaces the pinned photos with [photoUris]. */
    fun pin(photoUris: Set<String>) {
        bitmaps.setPinned(photoUris)
    }

    /** Told the photo URI each time an edit drops its tiles. */
    @Volatile var onDrop: ((String) -> Unit)? = null

    fun drop(photoUri: String) {
        bitmaps.removeWhere { it.photoUri == photoUri }
        onDrop?.invoke(photoUri)
    }

    fun onTrimMemory(level: Int) {
        @Suppress("DEPRECATION")
        if (level >= ComponentCallbacks2.TRIM_MEMORY_RUNNING_LOW) bitmaps.trimUnpinned()
    }

    companion object {
        /** An eighth of the app's memory class. */
        fun forDevice(context: Context): ThumbnailBitmapCache {
            val memoryClassMegabytes =
                (context.getSystemService(Context.ACTIVITY_SERVICE) as ActivityManager).memoryClass
            return ThumbnailBitmapCache(memoryClassMegabytes * 1024L * 1024 / 8)
        }
    }
}
