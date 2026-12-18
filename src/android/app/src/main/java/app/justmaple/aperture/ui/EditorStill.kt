package app.justmaple.aperture.ui

import android.graphics.Bitmap
import android.os.Handler
import android.os.Looper
import android.view.PixelCopy
import android.view.Surface
import kotlin.coroutines.resume
import kotlin.coroutines.suspendCoroutine
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.withContext

private const val STILL_EDGE = 1600

/** A copy of the editor's settled frame, at most [STILL_EDGE] on its long side; null when the surface can't be read. */
internal suspend fun copyEditorStill(surface: Surface, width: Int, height: Int): Bitmap? {
    if (!surface.isValid || width <= 0 || height <= 0) return null
    val scale = minOf(1f, STILL_EDGE.toFloat() / maxOf(width, height))
    val still = Bitmap.createBitmap(
        (width * scale).toInt().coerceAtLeast(1), (height * scale).toInt().coerceAtLeast(1), Bitmap.Config.ARGB_8888)
    // PixelCopy owns the destination until its callback, even on cancellation.
    val result = withContext(NonCancellable) {
        suspendCoroutine { continuation ->
            try {
                PixelCopy.request(surface, still, { continuation.resume(it) }, Handler(Looper.getMainLooper()))
            } catch (_: IllegalArgumentException) {
                continuation.resume(PixelCopy.ERROR_SOURCE_INVALID)
            }
        }
    }
    return still.takeIf { result == PixelCopy.SUCCESS }
}
