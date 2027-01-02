package app.justmaple.aperture.data

import android.app.ActivityManager
import android.content.Context
import android.graphics.Bitmap
import android.net.Uri
import android.provider.DocumentsContract
import android.system.Os
import java.io.File
import java.util.UUID
import org.json.JSONArray

enum class PanoramaStrategy(val label: String) {
    Auto("Auto"),
    Rotation("Rotation (tripod pan)"),
    Tile("Tile (translated mosaic)"),
}

data class PanoramaChoices(
    val dropWeak: Boolean = false,
    val localAlign: Boolean = true,
    val strategy: PanoramaStrategy = PanoramaStrategy.Auto,
)

/** A quick look at the panorama, and about how large the merged one will be. */
class PanoramaPreview(val image: Bitmap, val width: Int, val height: Int)

/** The Rust stitcher; see `native/src/panorama.rs`. */
internal object PanoramaBridge {
    init {
        System.loadLibrary("maple_jni")
    }

    /** [paths] is a JSON array of the frames' files, in merge order. */
    external fun create(paths: String): Long

    external fun close(handle: Long)

    /** The stage in the high half and its thousandths done in the low half. */
    external fun progress(handle: Long): Long

    external fun preview(handle: Long, dropWeak: Boolean, localAlign: Boolean, strategy: Int, memory: Long,
        cancellation: Long, full: IntArray): Bitmap

    external fun merge(handle: Long, dropWeak: Boolean, localAlign: Boolean, strategy: Int, memory: Long,
        cancellation: Long, destination: String)
}

/** One set of frames being merged. [preview] and [merge] block, one at a time, until done or [cancel]. */
internal interface PanoramaStitcher : AutoCloseable {
    fun preview(choices: PanoramaChoices): PanoramaPreview

    fun merge(choices: PanoramaChoices, destination: File)

    /** The stage reached and how much of it is done. */
    fun progress(): Pair<Int, Float>

    /** Stops the call that is running, or with false lets the next one start. */
    fun cancel(stop: Boolean)
}

internal class NativePanoramaStitcher(private val context: Context, frames: List<File>) : PanoramaStitcher {
    private val cancellation = NativeBridge.createCancellation()
    private val handle: Long

    init {
        // The stitcher keeps its decoded frames in the system's temporary folder, which must be the app's own.
        Os.setenv("TMPDIR", context.cacheDir.absolutePath, false)
        handle = PanoramaBridge.create(JSONArray(frames.map { it.absolutePath }).toString())
    }

    override fun preview(choices: PanoramaChoices): PanoramaPreview {
        val full = IntArray(2)
        val image = PanoramaBridge.preview(handle, choices.dropWeak, choices.localAlign, choices.strategy.ordinal,
            freeMemory(), cancellation, full)
        return PanoramaPreview(image, full[0], full[1])
    }

    override fun merge(choices: PanoramaChoices, destination: File) =
        PanoramaBridge.merge(handle, choices.dropWeak, choices.localAlign, choices.strategy.ordinal,
            freeMemory(), cancellation, destination.absolutePath)

    override fun progress(): Pair<Int, Float> {
        val reached = PanoramaBridge.progress(handle)
        return (reached shr 32).toInt() to (reached and 0xFFFF_FFFF) / 1000f
    }

    override fun cancel(stop: Boolean) = NativeBridge.setCancellation(cancellation, stop)

    override fun close() {
        PanoramaBridge.close(handle)
        NativeBridge.closeCancellation(cancellation)
    }

    /** What the system can spare before it starts closing apps. */
    private fun freeMemory(): Long {
        val memory = ActivityManager.MemoryInfo()
        context.getSystemService(ActivityManager::class.java).getMemoryInfo(memory)
        return (memory.availMem - memory.threshold).coerceAtLeast(0)
    }
}

/** Private copies of the frames, which the stitcher reads by path and more than once. */
internal class PanoramaFolder(private val context: Context) : AutoCloseable {
    private val folder = File(root(context), UUID.randomUUID().toString())
    val merged = File(folder, "merged.png")

    fun copy(photos: List<Photo>, each: (Int) -> Unit): List<File> {
        check(folder.mkdirs()) { "The photos can't be copied" }
        val needed = photos.sumOf { it.size }
        check(folder.usableSpace > needed) { "There isn't enough free storage to merge these photos" }
        return photos.mapIndexed { index, photo ->
            each(index)
            File(folder, "%04d.%s".format(index, photo.extension)).also { copy ->
                val original = context.contentResolver.openInputStream(photo.uri) ?: error("${photo.name} can't be read")
                original.use { from -> copy.outputStream().use(from::copyTo) }
            }
        }
    }

    override fun close() {
        folder.deleteRecursively()
    }

    companion object {
        private fun root(context: Context) = File(context.cacheDir, "panorama")

        /** Removes what a merge left behind when the app was closed during it. */
        fun sweep(context: Context) {
            root(context).deleteRecursively()
        }
    }
}

/** Saves the finished panorama beside [first] under a name nothing there holds, and returns that name. */
internal fun savePanorama(context: Context, documents: LocalDocuments, merged: File, first: Photo): String {
    val folder = first.parent ?: error("Only photos in a folder can be merged")
    val resolver = context.contentResolver
    var saved: Uri? = null
    try {
        val taken = documents.list(folder, fresh = true).map { it.name.lowercase() }.toSet()
        val name = panoramaNames(first.name).first { it.lowercase() !in taken }
        val target = DocumentsContract.createDocument(resolver, folder, "image/png", name) ?: error(UNWRITABLE)
        saved = target
        val output = resolver.openOutputStream(target, "w") ?: error(UNWRITABLE)
        output.use { to -> merged.inputStream().use { it.copyTo(to) } }
        val id = DocumentsContract.getDocumentId(target)
        // The storage picks another name when a file took this one since the folder was read.
        val held = documents.list(folder, fresh = true).firstOrNull { DocumentsContract.getDocumentId(it.uri) == id }
        // A provider may not know a document's size, so one that doesn't match is counted.
        val whole = held != null && (held.size == merged.length() || savedLength(context, target) == merged.length())
        check(whole) { "The panorama was not saved whole" }
        return held.name
    } catch (failure: Exception) {
        saved?.let { partial -> runCatching { DocumentsContract.deleteDocument(resolver, partial) } }
        throw failure
    } finally {
        documents.invalidateAll()
    }
}

private fun savedLength(context: Context, saved: Uri): Long? =
    context.contentResolver.openInputStream(saved)?.use { from ->
        val buffer = ByteArray(1 shl 16)
        generateSequence { from.read(buffer).takeIf { it >= 0 } }.fold(0L) { total, read -> total + read }
    }

/** `<first frame>-pano.png`, then numbered names. */
internal fun panoramaNames(first: String): Sequence<String> {
    val stem = RawJpegPairing.stem(first)
    return sequenceOf("$stem-pano.png") + generateSequence(2) { it + 1 }.map { "$stem-pano-$it.png" }
}

private const val UNWRITABLE = "The panorama can't be written to this folder"
