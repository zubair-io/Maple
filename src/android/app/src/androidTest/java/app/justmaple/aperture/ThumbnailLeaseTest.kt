package app.justmaple.aperture

import android.graphics.BitmapFactory
import android.net.Uri
import androidx.test.platform.app.InstrumentationRegistry
import app.justmaple.aperture.data.PhotoLibrary
import java.io.File
import java.io.FileDescriptor
import java.io.RandomAccessFile
import java.util.UUID
import kotlinx.coroutines.*
import org.junit.Assert.*
import org.junit.Test

class ThumbnailLeaseTest {
    @Test
    fun concurrentEvictionCannotInvalidateAnOpenDecoderAndCancellationClosesItsDescriptor() =
        runBlocking<Unit> {
            val i = InstrumentationRegistry.getInstrumentation()
            val context = i.targetContext
            val directory =
                File(context.cacheDir, "thumbnail-lease-${UUID.randomUUID()}").apply { mkdirs() }
            val source = File(directory, "photo.png")
            val release = CompletableDeferred<Unit>()
            val pressure =
                File(context.cacheDir, "thumbnails/reader-pressure-${UUID.randomUUID()}.bin")
            val overflow =
                File(context.cacheDir, "thumbnails/reader-overflow-${UUID.randomUUID()}.bin")
            try {
                i.context.assets.open("rgb-gradient.png").use { input ->
                    source.outputStream().use { input.copyTo(it) }
                }
                val original = source.readBytes()
                val library = PhotoLibrary(context)
                val photo = library.single(Uri.fromFile(source))
                val warm = library.thumbnailPath(photo)
                val warmSize = warm.length()
                val opened = CompletableDeferred<FileDescriptor>()
                val reader =
                    async(Dispatchers.IO) {
                        library.withThumbnail(photo) { leased, input ->
                            val file = checkNotNull(leased)
                            assertEquals(warm, file)
                            assertTrue(file.setLastModified(1))
                            opened.complete(input.fd)
                            release.await()
                            assertFalse(
                                "The test must actually evict the path before decoding",
                                file.exists(),
                            )
                            val bitmap =
                                checkNotNull(BitmapFactory.decodeFileDescriptor(input.fd))
                            try {
                                bitmap.width to bitmap.height
                            } finally {
                                bitmap.recycle()
                            }
                        }
                    }
                val descriptor = withTimeout(30_000) { opened.await() }
                // Eviction keeps entries newest first down to 90% of the budget: the fresh tile plus
                // the pressure leave room for less than the old tile, and the overflow forces the trim.
                RandomAccessFile(pressure, "rw").use {
                    it.setLength(PhotoLibrary.THUMBNAIL_BYTES * 9 / 10 - warmSize * 3 / 2)
                }
                assertTrue(pressure.setLastModified(System.currentTimeMillis() + 60_000))
                RandomAccessFile(overflow, "rw").use {
                    it.setLength(PhotoLibrary.THUMBNAIL_BYTES / 10)
                }
                assertTrue(overflow.setLastModified(System.currentTimeMillis() + 30_000))
                // A second library instance inserts the same-sized image under another edge.
                val dimensions =
                    withTimeout(30_000) {
                        PhotoLibrary(context).withThumbnail(photo, 2048) { _, input ->
                            val bitmap =
                                checkNotNull(BitmapFactory.decodeFileDescriptor(input.fd))
                            try {
                                bitmap.width to bitmap.height
                            } finally {
                                bitmap.recycle()
                            }
                        }
                    }
                assertFalse(warm.exists())
                release.complete(Unit)
                assertEquals(dimensions, reader.await())
                assertFalse(
                    "Completed decoders must release their descriptor",
                    descriptor.valid(),
                )
                assertArrayEquals(original, source.readBytes())

                val cancellationEntered = CompletableDeferred<FileDescriptor>()
                val cancelled =
                    launch(Dispatchers.IO) {
                        library.withThumbnail(photo, 256) { _, input ->
                            cancellationEntered.complete(input.fd)
                            awaitCancellation()
                        }
                    }
                val cancelledDescriptor = withTimeout(30_000) { cancellationEntered.await() }
                cancelled.cancelAndJoin()
                assertFalse(
                    "Cancellation must release the descriptor",
                    cancelledDescriptor.valid(),
                )
            } finally {
                release.complete(Unit)
                pressure.delete()
                overflow.delete()
                directory.deleteRecursively()
            }
        }
}
