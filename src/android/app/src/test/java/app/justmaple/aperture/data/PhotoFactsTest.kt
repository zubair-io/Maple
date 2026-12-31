package app.justmaple.aperture.data

import android.graphics.Bitmap
import android.net.Uri
import android.media.ExifInterface
import java.io.File
import java.time.LocalDateTime
import kotlinx.coroutines.flow.last
import kotlinx.coroutines.runBlocking
import org.junit.Assert.*
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.GraphicsMode

@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class PhotoFactsTest {
    @get:Rule val temporary = TemporaryFolder()

    private fun jpeg(name: String, exif: ExifInterface.() -> Unit = {}): Photo {
        val file = File(temporary.root, name)
        file.outputStream().use { Bitmap.createBitmap(30, 20, Bitmap.Config.ARGB_8888).compress(Bitmap.CompressFormat.JPEG, 80, it) }
        ExifInterface(file).apply { exif(); saveAttributes() }
        return Photo(Uri.fromFile(file), name, file.length(), file.lastModified(), null)
    }

    @Test
    fun theHeaderGivesTheDateTheCameraAndTheShapeAsTheCameraWasHeld() = runBlocking {
        val upright =
            jpeg("a.jpg") {
                setAttribute(ExifInterface.TAG_DATETIME_ORIGINAL, "2026:03:07 12:30:00")
                setAttribute(ExifInterface.TAG_MODEL, "X-T5")
                setAttribute(ExifInterface.TAG_ORIENTATION, "6")
            }
        val undated = jpeg("b.jpg") { setAttribute(ExifInterface.TAG_DATETIME_ORIGINAL, "0000:00:00 00:00:00") }
        val broken = Photo(Uri.fromFile(File(temporary.root, "missing.jpg")), "missing.jpg", 1, 1, null)
        val library = PhotoLibrary(RuntimeEnvironment.getApplication())
        val photos = listOf(upright, undated, broken)

        assertTrue(library.facts.known(photos).isEmpty())
        val facts = library.facts.read(photos).last()

        val first = facts.getValue(upright.uri.toString())
        assertEquals(LocalDateTime.of(2026, 3, 7, 12, 30), first.captured)
        assertEquals("X-T5", first.camera)
        assertEquals(20f / 30f, first.aspect!!, .01f)
        assertNull(facts.getValue(undated.uri.toString()).captured)
        assertEquals(1.5f, facts.getValue(undated.uri.toString()).aspect!!, .01f)
        assertEquals(PhotoFacts(), facts.getValue(broken.uri.toString()))
        assertEquals(facts, library.facts.known(photos))
    }
}
