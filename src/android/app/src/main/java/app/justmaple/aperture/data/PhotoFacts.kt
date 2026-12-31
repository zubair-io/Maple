package app.justmaple.aperture.data

import android.graphics.BitmapFactory
import android.media.ExifInterface
import java.time.LocalDateTime
import java.time.format.DateTimeFormatter
import java.util.concurrent.ConcurrentHashMap
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.channelFlow
import kotlinx.coroutines.flow.flowOn
import kotlinx.coroutines.withTimeoutOrNull

/** What placing a photo in the folder grid needs from its header; null where the photo doesn't say. */
internal data class PhotoFacts(
    val captured: LocalDateTime? = null,
    val camera: String? = null,
    val aspect: Float? = null,
)

/** Each listed photo's facts, read once per version of the file and kept for the app's life. */
@OptIn(ExperimentalCoroutinesApi::class)
internal class PhotoFactsReader(private val library: PhotoLibrary) {
    private val known = ConcurrentHashMap<String, PhotoFacts>()
    private val readers = Dispatchers.IO.limitedParallelism(READERS)

    fun known(photos: List<Photo>): Map<String, PhotoFacts> =
        buildMap { for (photo in photos) known[photo.key]?.let { put(photo.uri.toString(), it) } }

    /** Emits all that is known after each batch; batches grow, so a big folder re-forms only a few times. */
    fun read(photos: List<Photo>): Flow<Map<String, PhotoFacts>> = channelFlow {
        known.keys.retainAll(photos.mapTo(HashSet()) { it.key })
        val unread = photos.filterNot { known.containsKey(it.key) }
        var start = 0
        var size = FIRST_BATCH
        while (start < unread.size) {
            val end = minOf(start + size, unread.size)
            val batch = unread.subList(start, end).map { async(readers) { known[it.key] = factsOf(it) } }
            if (start == 0 && withTimeoutOrNull(FIRST_LOOK_MILLIS) { batch.awaitAll() } == null) send(known(photos))
            batch.awaitAll()
            send(known(photos))
            start = end
            size *= 4
        }
        if (unread.isEmpty()) send(known(photos))
    }.flowOn(Dispatchers.Default)

    private fun factsOf(photo: Photo): PhotoFacts {
        val header = library.peek(photo) { facts(ExifInterface(it)) } ?: PhotoFacts()
        return if (header.aspect != null) header else header.copy(aspect = library.peek(photo, ::decodedAspect))
    }

    private fun facts(exif: ExifInterface): PhotoFacts {
        val width = exif.getAttributeInt(ExifInterface.TAG_IMAGE_WIDTH, 0)
        val height = exif.getAttributeInt(ExifInterface.TAG_IMAGE_LENGTH, 0)
        val turned = exif.getAttributeInt(ExifInterface.TAG_ORIENTATION, 1) in ExifInterface.ORIENTATION_TRANSPOSE..ExifInterface.ORIENTATION_ROTATE_270
        return PhotoFacts(
            captured = exif.getAttribute(ExifInterface.TAG_DATETIME_ORIGINAL)?.let(::capturedAt),
            camera = exif.getAttribute(ExifInterface.TAG_MODEL)?.trim()?.ifEmpty { null },
            aspect = if (turned) aspectOf(height, width) else aspectOf(width, height),
        )
    }

    private fun decodedAspect(input: java.io.InputStream): Float? {
        val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeStream(input, null, bounds)
        return aspectOf(bounds.outWidth, bounds.outHeight)
    }

    private companion object {
        const val READERS = 4
        const val FIRST_BATCH = 60
        const val FIRST_LOOK_MILLIS = 400L
    }
}

private val EXIF_TIME = DateTimeFormatter.ofPattern("yyyy:MM:dd HH:mm:ss")

internal fun capturedAt(value: String): LocalDateTime? =
    runCatching { LocalDateTime.parse(value.trim().take(19), EXIF_TIME) }.getOrNull()

private fun aspectOf(width: Int, height: Int): Float? =
    if (width > 0 && height > 0) width.toFloat() / height else null
