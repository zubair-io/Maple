package app.justmaple.aperture

import android.app.Activity
import android.graphics.Bitmap
import android.graphics.Rect
import android.os.Handler
import android.os.Looper
import android.view.PixelCopy
import android.view.SurfaceView
import android.view.View
import android.view.ViewGroup
import androidx.test.platform.app.InstrumentationRegistry
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import org.junit.Assert.*

/** Read the actual native canvas buffer, independently of floating UI overlays. */
internal fun renderedPixel(activity: MainActivity): Int {
    val pixel = renderedPixels(activity) { view -> Rect(view.width / 2, view.height / 2, view.width / 2 + 1, view.height / 2 + 1) }
    return try {
        pixel.getPixel(0, 0)
    } finally {
        pixel.recycle()
    }
}

/** What the first surface of [activity]'s window shows at [area], in the surface's own pixels. */
internal fun renderedPixels(activity: Activity, area: (SurfaceView) -> Rect): Bitmap {
    val instrumentation = InstrumentationRegistry.getInstrumentation()
    fun find(view: View): SurfaceView? {
        if (view is SurfaceView) return view
        if (view is ViewGroup)
            for (index in 0 until view.childCount) find(view.getChildAt(index))?.let {
                return it
            }
        return null
    }
    val ready = CountDownLatch(1)
    lateinit var bitmap: Bitmap
    var result = PixelCopy.ERROR_SOURCE_NO_DATA
    instrumentation.runOnMainSync {
        val view = find(activity.window.decorView) ?: error("No native surface")
        val rect = area(view)
        bitmap = Bitmap.createBitmap(rect.width(), rect.height(), Bitmap.Config.ARGB_8888)
        PixelCopy.request(
            view,
            rect,
            bitmap,
            {
                result = it
                ready.countDown()
            },
            Handler(Looper.getMainLooper()),
        )
    }
    assertTrue("Native frame read timed out", ready.await(10, TimeUnit.SECONDS))
    assertEquals(PixelCopy.SUCCESS, result)
    return bitmap
}
