package app.justmaple.aperture

import android.content.Context
import app.justmaple.aperture.data.NativePanoramaStitcher
import app.justmaple.aperture.data.PanoramaChoices
import app.justmaple.aperture.data.PanoramaFolder
import app.justmaple.aperture.data.PanoramaPreview
import app.justmaple.aperture.data.PanoramaStitcher
import app.justmaple.aperture.data.Photo
import app.justmaple.aperture.data.PhotoLibrary
import app.justmaple.aperture.data.RawJpegPairing
import app.justmaple.aperture.data.savePanorama
import java.io.File
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

enum class PanoramaJob { Preview, Merge }

/** The Merge Panorama sheet, which lives through a rotation. */
data class PanoramaState(
    val frames: List<Photo>,
    val choices: PanoramaChoices = PanoramaChoices(),
    val job: PanoramaJob? = null,
    val progress: String = "",
    val fraction: Float = 0f,
    val stopping: Boolean = false,
    val preview: PanoramaPreview? = null,
    /** The choices [preview] was built with. */
    val previewed: PanoramaChoices? = null,
    val problem: String? = null,
    /** The name the merged panorama was saved under. */
    val saved: String? = null,
)

/** The RAW photos among [photos] in file-name order, or none when they can't make a panorama. */
internal fun panoramaFrames(photos: List<Photo>): List<Photo> =
    photos.filter { it.extension in RawJpegPairing.RAW_EXTENSIONS && it.parent != null }
        .sortedBy { it.name.lowercase() }
        .takeIf { it.size >= 2 }
        .orEmpty()

/** Merges RAW frames into a panorama saved beside the first one; nothing is left behind when it stops. */
class PanoramaMerge internal constructor(
    private val context: Context,
    private val library: PhotoLibrary,
    private val scope: CoroutineScope,
    private val onSaved: (Photo) -> Unit,
    private val io: CoroutineDispatcher = Dispatchers.IO,
    private val stitcher: (List<File>) -> PanoramaStitcher = { NativePanoramaStitcher(context, it) },
) {
    private class Session(val folder: PanoramaFolder, val stitcher: PanoramaStitcher) : AutoCloseable {
        override fun close() {
            stitcher.close()
            folder.close()
        }
    }

    private val mutable = MutableStateFlow<PanoramaState?>(null)
    val state = mutable.asStateFlow()
    private var session: Session? = null
    private var running: Job? = null
    private var swept = false

    fun begin(photos: List<Photo>) {
        val frames = panoramaFrames(photos)
        if (frames.isEmpty() || mutable.value != null) return
        mutable.value = PanoramaState(frames)
    }

    fun choose(choices: PanoramaChoices) = mutable.update { if (it?.job == null) it?.copy(choices = choices) else it }

    fun preview() = run(PanoramaJob.Preview) { session, state ->
        val built = withContext(io) { session.stitcher.preview(state.choices) }
        mutable.update { it?.copy(preview = built, previewed = state.choices) }
    }

    fun merge() = run(PanoramaJob.Merge) { session, state ->
        val first = state.frames.first()
        val name = withContext(io) {
            session.stitcher.merge(state.choices, session.folder.merged)
            savePanorama(context, library.local, session.folder.merged, first)
        }
        mutable.update { it?.copy(saved = name) }
        onSaved(first)
    }

    fun stop() {
        if (running == null) return
        mutable.update { it?.copy(stopping = true) }
        session?.stitcher?.cancel(true)
    }

    /** Closes the sheet. The sheet only offers this between jobs, but the app can go away during one: a running job is stopped and its files are removed once it has returned. */
    fun close() {
        stop()
        val ended = running
        val used = session
        session = null
        mutable.value = null
        if (used != null)
            CoroutineScope(Dispatchers.IO).launch {
                ended?.join()
                used.close()
            }
    }

    private fun run(job: PanoramaJob, work: suspend (Session, PanoramaState) -> Unit) {
        val state = mutable.value?.takeIf { it.job == null && it.saved == null } ?: return
        mutable.value = state.copy(job = job, progress = "", fraction = 0f, stopping = false, problem = null)
        running = scope.launch {
            val problem =
                try {
                    val session = opened(state.frames)
                    session.stitcher.cancel(mutable.value?.stopping != false)
                    watching(session.stitcher) { work(session, state) }
                    null
                } catch (cancelled: CancellationException) {
                    throw cancelled
                } catch (failure: Exception) {
                    failure.message ?: "The panorama could not be made"
                } finally {
                    running = null
                }
            mutable.update { it?.copy(job = null, stopping = false, problem = if (it.stopping) null else problem) }
        }
    }

    private suspend fun opened(frames: List<Photo>): Session {
        session?.let { return it }
        val folder = withContext(io) {
            if (!swept) PanoramaFolder.sweep(context)
            swept = true
            PanoramaFolder(context)
        }
        try {
            val copies = withContext(io) {
                folder.copy(frames) { index ->
                    check(mutable.value?.stopping == false) { "Cancelled" }
                    show("Copying photos", index / frames.size.toFloat())
                }
            }
            val opened = Session(folder, withContext(io) { stitcher(copies) })
            if (mutable.value == null) {
                opened.close()
                throw CancellationException("The sheet was closed")
            }
            session = opened
            return opened
        } catch (failure: Throwable) {
            withContext(NonCancellable + io) { folder.close() }
            throw failure
        }
    }

    /** Shows how far [work] has come, and stops the stitcher when this is cancelled while it runs. */
    private suspend fun watching(stitcher: PanoramaStitcher, work: suspend () -> Unit) = coroutineScope {
        val watch = launch {
            try {
                while (true) {
                    val (stage, fraction) = stitcher.progress()
                    show(STAGES.getOrElse(stage) { "Working" }, fraction)
                    delay(WATCH_MILLIS)
                }
            } finally {
                stitcher.cancel(true)
            }
        }
        work()
        watch.cancel()
    }

    private fun show(stage: String, fraction: Float) = mutable.update { it?.copy(progress = stage, fraction = fraction) }

    private companion object {
        const val WATCH_MILLIS = 200L

        /** By the stage numbers `maple_pano::stitch` counts. */
        val STAGES = listOf("Reading frames", "Finding features", "Matching frames", "Refining matches",
            "Solving alignment", "Blending")
    }
}
