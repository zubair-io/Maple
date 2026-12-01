package app.justmaple.aperture

import android.graphics.BitmapFactory
import android.net.Uri
import androidx.test.platform.app.InstrumentationRegistry
import app.justmaple.aperture.data.PhotoLibrary
import app.justmaple.aperture.data.XmpDocument
import java.io.File
import java.util.UUID
import kotlinx.coroutines.runBlocking
import org.junit.Assert.*
import org.junit.Test

class ThumbnailMemoryTest {
    @Test
    fun nativeThumbnailFallbackHashesLargeSidecarsWithoutAWholeDocumentCopy() =
        runBlocking<Unit> {
            val i = InstrumentationRegistry.getInstrumentation()
            val context = i.targetContext
            val directory =
                File(context.cacheDir, "thumbnail-xmp-${UUID.randomUUID()}").apply { mkdirs() }
            val source = File(directory, "photo.png")
            var sidecar: File? = null
            try {
                i.context.assets.open("rgb-gradient.png").use { input ->
                    source.outputStream().use { input.copyTo(it) }
                }
                val original = source.readBytes()
                val library = PhotoLibrary(context)
                val photo = library.single(Uri.fromFile(source))
                val parts = XmpDocument.EMPTY.split("<rdf:Description", limit = 2)
                val large =
                    File(
                        File(context.filesDir, "sidecars").apply { mkdirs() },
                        "${PhotoLibrary.digest("private-sidecar-v3:${photo.key}")}.xmp",
                    )
                sidecar = large
                large.bufferedWriter().use { output ->
                    output.write(parts[0])
                    output.write("<!--")
                    val chunk = "x".repeat(16 * 1024)
                    repeat(17 * 64) { output.write(chunk) }
                    output.write("--><rdf:Description")
                    output.write(parts[1])
                }
                val thumbnail = library.thumbnailPath(photo)
                assertTrue(thumbnail.length() > 0)
                val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
                BitmapFactory.decodeFile(thumbnail.path, bounds)
                assertTrue(bounds.outWidth in 1..512 && bounds.outHeight in 1..512)
                assertTrue(large.length() > 17L * 1024 * 1024)
                assertArrayEquals(original, source.readBytes())
            } finally {
                sidecar?.delete()
                directory.deleteRecursively()
            }
        }
}
