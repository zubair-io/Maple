package app.justmaple.aperture.ui

import android.graphics.Bitmap
import android.net.Uri
import app.justmaple.aperture.data.NATIVE_BRIDGE
import app.justmaple.aperture.data.Photo
import app.justmaple.aperture.data.ThumbnailBitmapCache
import app.justmaple.aperture.data.ThumbnailTiles
import kotlinx.coroutines.delay
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [36], instrumentedPackages = [NATIVE_BRIDGE], shadows = [ShadowNativeGrid::class])
class BrowseGridWholesTest {
    @Test
    fun aCroppedPhotoTakesTheShapeOfItsPictureAtTheLargestZoom() = runBlocking {
        val photo = Photo(Uri.parse("file:///none/wide.jpg"), "wide.jpg", 1, 1, null)
        val tiles = ThumbnailTiles(ThumbnailBitmapCache(1_000_000)) { _, _, _ ->
            Bitmap.createBitmap(300, 400, Bitmap.Config.ARGB_8888)
        }
        val wholes = BrowseGridWholes(tiles) {}
        ShadowNativeGrid.wholeRequests += 3

        withTimeout(10_000) {
            while (3 !in ShadowNativeGrid.wholes) {
                wholes.update(1L, this, { photo }) { "cropped" }
                delay(5)
            }
        }

        assertEquals(300 to 400, ShadowNativeGrid.wholes[3])
        assertEquals(.75f, ShadowNativeGrid.aspects[3])
    }
}
