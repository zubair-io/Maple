package app.justmaple.aperture.data

import android.view.Surface
import app.justmaple.aperture.generated.AdjustmentFields
import java.util.concurrent.Executors
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.asCoroutineDispatcher
import kotlinx.coroutines.withContext
import org.json.JSONObject
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock

/**
 * Native `values()` as the editor state reads it: every adjustment field, plus each piece
 * of session metadata (`_`-prefixed) the app reads, which only reaches the state if listed here.
 */
internal fun sessionValues(json: String): Map<String, Float> {
    val values = JSONObject(json)
    return AdjustmentFields.all.associate { it.name to values.optDouble(it.name, it.initial.toDouble()).toFloat() } +
        mapOf(
            "_uncropped_aspect" to values.getDouble("_uncropped_aspect").toFloat(),
            "_aspect" to values.optDouble("_aspect", 1.5).toFloat(),
            "_raw" to values.optDouble("_raw", 0.0).toFloat(),
            "_shot_temperature" to values.getDouble("_shot_temperature").toFloat(),
            "_shot_tint" to values.getDouble("_shot_tint").toFloat(),
            // The EXIF orientation a sensor-framed repair list converts through (HealSession).
            "_orientation" to values.getDouble("_orientation").toFloat(),
        )
}

/** The handle, GPU and ANativeWindow belong to exactly one serial worker. */
class EditorRenderer(library: PhotoLibrary, private val onPresented: (Int) -> Unit) : PreviewRenderer {
    private val nativeDetail = NativeDetailRenderer(library) { expectedEpoch ->
        withContext(NonCancellable + dispatcher) {
            check(handle != 0L && epoch == expectedEpoch) { "The photo changed before native detail could start" }
            val source = if (values["_raw"] == 1f) NativeBridge.copyNativeDetail(handle) else 0L
            source to NativeBridge.outputPrimaries(handle)
        }
    }
    override suspend fun nativeDimensions(photo: Photo) = nativeDetail.dimensions(photo)
    override suspend fun nativeDetail(request: NativeDetailRequest) = nativeDetail.render(request)
    override fun cancelNativeDetail() = nativeDetail.invalidate()

    private val analysisLock = Mutex()
    private val dispatcher =
        Executors.newSingleThreadExecutor { task ->
                Thread(null, task, "Maple render", 16L * 1024 * 1024)
            }
            .asCoroutineDispatcher()
    private val preparationDispatcher =
        Executors.newSingleThreadExecutor { task ->
                Thread(null, task, "Maple refine", 16L * 1024 * 1024)
            }
            .asCoroutineDispatcher()
    private val importedWhiteBalance =
        ImportedAutoWhiteBalanceEstimate(NativeImportedAutoWhiteBalance, dispatcher.executor)
    @Volatile
    private var importedWhiteBalanceListener: ((Int, Result<Map<String, Float>>) -> Unit)? = null
    // The native model renders an adopted name-only imported Auto pair (#4669):
    // its WB is not authored, so the view model's WB values are display-only.
    private var importedWhiteBalanceAdopted = false
    private var importedWhiteBalanceCheckPending = true
    private var handle = 0L
    private var renderer = 0L
    @Volatile private var opened = false
    private val drawLock = Any()
    private var cancellation = NativeBridge.createCancellation()
    private var refinementCancellation = 0L
    private var appliedRevision = -1

    data class SurfaceBinding(
        val surface: Surface?,
        val width: Int,
        val height: Int,
        val wideColor: Boolean = false,
    )

    @Volatile private var currentSurface = SurfaceBinding(null, 0, 0)
    private var attachedSurface: SurfaceBinding? = null
    private var epoch = 0
    @Volatile
    override var hasPresented = false
        private set

    @Volatile
    override var revision = 0
        private set

    override fun invalidateDraws(): Int =
        synchronized(drawLock) {
            revision += 1
            NativeBridge.setCancellation(cancellation, true)
            NativeBridge.setCancellation(refinementCancellation, true)
            revision
        }

    private fun beginDraw(expectedRevision: Int): Boolean =
        synchronized(drawLock) {
            if (cancellation == 0L || expectedRevision != revision) false
            else {
                NativeBridge.setCancellation(cancellation, false)
                true
            }
        }

    private var modelXml = ""
    // Counted, not flagged: a draw already running when a restore arrives
    // reloads for the invalidation it saw and leaves the newer one pending.
    @Volatile private var invalidations = 0
    private var reloadedInvalidation = 0
    private var values = emptyMap<String, Float>()

    override fun invalidateModel() {
        invalidations += 1
    }

    override suspend fun open(
        path: String,
        document: String,
        edge: Int,
        generation: Int,
    ): Map<String, Float> = open(document, generation) { NativeBridge.open(path, document, edge, it) }

    override suspend fun openAt(fd: Int, extension: String, document: String, edge: Int, generation: Int) =
        open(document, generation) { NativeBridge.openAt(fd, extension, document, edge, it) }

    private suspend fun open(document: String, generation: Int, session: (renderer: Long) -> Long): Map<String, Float> {
        opened = true
        return withContext(dispatcher) {
            release()
            epoch = generation
            handle = session(ensureRenderer())
            modelXml = document
            reloadedInvalidation = invalidations
            values = readValues()
            appliedRevision = revision
            applySurface(currentSurface)
            values
        }
    }

    override suspend fun prepare() {
        withContext(dispatcher) { ensureRenderer() }
    }

    private fun ensureRenderer(): Long {
        if (renderer == 0L) renderer = NativeBridge.createRenderer()
        return renderer
    }

    override suspend fun modelValues(document: String): Map<String, Float> =
        withContext(dispatcher) {
            check(handle != 0L) { "Open a photo before reading its settings" }
            NativeBridge.setModel(handle, document)
            modelXml = document
            reloadedInvalidation = invalidations
            values = readValues()
            importedWhiteBalanceCheckPending = true
            values
        }

    // Called synchronously inside SurfaceHolder callbacks, before Android can
    // abandon the old BufferQueue. Pending worker jobs see the new identity.
    override fun recordSurface(next: Surface?, w: Int, h: Int, wideColor: Boolean): SurfaceBinding =
        SurfaceBinding(next, w, h, wideColor).also {
            currentSurface = it
            hasPresented = false
        }

    override suspend fun attach(binding: SurfaceBinding) =
        withContext(dispatcher) {
            if (handle != 0L) applySurface(binding)
        }

    private fun applySurface(binding: SurfaceBinding) {
        if (binding !== currentSurface) return
        if (
            binding.surface != null &&
                (!binding.surface.isValid || binding.width <= 0 || binding.height <= 0)
        )
            return
        try {
            NativeBridge.attach(
                handle,
                binding.surface,
                binding.width,
                binding.height,
                binding.wideColor,
            )
            attachedSurface = binding.takeIf { it.surface != null }
            renderCurrent(revision)
        } catch (failure: Exception) {
            // A replaced SurfaceView can lose its queue during configuration.
            // Only that retired binding is discarded; current failures surface.
            if (binding === currentSurface) throw failure
        }
    }

    private fun renderCurrent(expectedRevision: Int) {
        val binding = attachedSurface ?: return
        if (binding !== currentSurface || binding.surface?.isValid != true) return
        if (!beginDraw(expectedRevision)) return
        try {
            val presented = NativeBridge.render(handle, cancellation)
            if (
                presented &&
                    expectedRevision == revision &&
                    binding === currentSurface
            ) {
                EditorDrawPlan.afterPresentation(
                    firstFrame = !hasPresented,
                    notifyFirstFrame = {
                        hasPresented = true
                        onPresented(epoch)
                    },
                    resolveImportedWhiteBalance = { startImportedAutoWhiteBalance() },
                )
            }
        } catch (failure: Exception) {
            if (expectedRevision == revision && binding === currentSurface) throw failure
        }
    }

    override suspend fun draw(
        next: Map<String, Float>,
        expectedRevision: Int,
        xml: String,
    ) =
        withContext(dispatcher) {
            if (handle == 0L || expectedRevision != revision) return@withContext
            val seenInvalidation = invalidations
            if (EditorDrawPlan.needsReload(xml, modelXml, seenInvalidation, reloadedInvalidation)) {
                importedWhiteBalanceCheckPending = true
                NativeBridge.setModel(handle, xml)
                modelXml = xml
                reloadedInvalidation = seenInvalidation
                values = readValues()
            }
            EditorDrawPlan.forEachFieldToApply(values, next, importedWhiteBalanceAdopted) { field, value ->
                NativeBridge.setField(handle, field.index, value)
            }
            values = next
            appliedRevision = expectedRevision
            renderCurrent(expectedRevision)
        }

    override suspend fun refine(expectedRevision: Int) {
        var work = 0L
        var flag = 0L
        try {
            withContext(dispatcher) {
                if (
                    handle != 0L &&
                        expectedRevision == revision &&
                        appliedRevision == expectedRevision
                )
                    work = NativeBridge.createPreparation(handle)
            }
            if (work == 0L) return
            synchronized(drawLock) {
                if (expectedRevision == revision && cancellation != 0L) {
                    flag = NativeBridge.createCancellation()
                    refinementCancellation = flag
                }
            }
            if (flag == 0L) return
            val ready =
                withContext(preparationDispatcher) { NativeBridge.runPreparation(work, flag) }
            if (ready)
                withContext(dispatcher) {
                    if (
                        handle != 0L &&
                            expectedRevision == revision &&
                            appliedRevision == expectedRevision &&
                            NativeBridge.applyPreparation(handle, work, flag)
                    )
                        renderCurrent(expectedRevision)
                }
        } finally {
            // withContext does not leave a synchronous JNI call running behind
            // this cleanup, including prompt coroutine cancellation on return.
            withContext(NonCancellable + Dispatchers.Default) {
                NativeBridge.closePreparation(work)
                synchronized(drawLock) {
                    if (refinementCancellation == flag) refinementCancellation = 0L
                    NativeBridge.closeCancellation(flag)
                }
            }
        }
    }

    override suspend fun autoWhiteBalance(document: String): app.justmaple.aperture.WhiteBalanceRecommendation =
        analysisLock.withLock {
            // Keep allocation, CPU use and release in one cancellation-safe
            // lifetime. Waiting analyses acquire no extra RAW reference.
            withContext(NonCancellable) {
                val work = withContext(dispatcher) {
                    check(handle != 0L) { "Open a RAW photo before Auto white balance" }
                    NativeBridge.createAutoWhiteBalance(handle, document)
                }
                // The work owns immutable RAW data; navigation and GPU draws
                // remain free to use/release the live renderer independently.
                withContext(Dispatchers.Default) {
                    try {
                        val result = JSONObject(NativeBridge.runAutoWhiteBalance(work))
                        app.justmaple.aperture.WhiteBalanceRecommendation(
                            result.getDouble("temperature").toFloat(), result.getDouble("tint").toFloat(),
                            result.getDouble("algorithmVersion").toFloat(),
                        )
                    } finally { NativeBridge.closeAutoWhiteBalance(work) }
                }
            }
        }

    override fun observeImportedWhiteBalance(
        listener: (generation: Int, values: Result<Map<String, Float>>) -> Unit
    ) {
        importedWhiteBalanceListener = listener
    }

    /**
     * After the As Shot first frame, estimate a name-only imported Auto WB once per session off
     * the render thread, then adopt it here, re-render once and publish the estimate's own slider
     * pair (#4669), not the current model's: a WB edit made while it ran stays authored and must
     * not be recorded as the Auto result. Failure or cancellation keeps As Shot; the next open
     * retries.
     */
    private fun startImportedAutoWhiteBalance() {
        if (!importedWhiteBalanceCheckPending) return
        importedWhiteBalanceCheckPending = false
        val openEpoch = epoch
        val openHandle = handle
        importedWhiteBalance.start(openHandle, { openEpoch == epoch && openHandle == handle }) { work ->
            val adopted = runCatching {
                NativeBridge.adoptImportedAutoWhiteBalance(handle, work)
                val json = NativeBridge.values(handle)
                val native = JSONObject(json)
                values = readValues(json)
                renderCurrent(revision)
                mapOf(
                    "temperature" to native.getDouble("_imported_temperature").toFloat(),
                    "tint" to native.getDouble("_imported_tint").toFloat(),
                )
            }
            importedWhiteBalanceListener?.invoke(openEpoch, adopted)
        }
    }

    // With no photo ever opened there is nothing to release, and waiting would hold Preview up behind [prepare].
    override suspend fun shutdown() {
        if (opened) withContext(dispatcher) { release() }
    }

    /** Also records whether the native model now renders an adopted imported pair. */
    private fun readValues(json: String = NativeBridge.values(handle)): Map<String, Float> {
        importedWhiteBalanceAdopted = JSONObject(json).optDouble("_imported_wb", 0.0) == 1.0
        return sessionValues(json)
    }

    override suspend fun sampleMaskRange(document: String, x: Float, y: Float): String =
        analysisLock.withLock {
            withContext(NonCancellable) {
                val work = withContext(dispatcher) {
                    check(handle != 0L) { "Open a RAW photo before sampling a colour" }
                    NativeBridge.createMaskRange(handle, document)
                }
                withContext(Dispatchers.Default) {
                    try { NativeBridge.runMaskRange(work, x, y) } finally { NativeBridge.closeMaskRange(work) }
                }
            }
        }

    private fun release() {
        importedWhiteBalance.cancel()
        importedWhiteBalanceAdopted = false
        importedWhiteBalanceCheckPending = true
        nativeDetail.clear()
        if (handle != 0L) NativeBridge.close(handle)
        handle = 0L
        attachedSurface = null
        hasPresented = false
        values = emptyMap()
    }

    override fun close() {
        importedWhiteBalance.cancel()
        nativeDetail.close()
        invalidateDraws()
        // Enqueue teardown behind any native call; never close a rendering handle.
        dispatcher.executor.execute {
            try {
                release()
            } finally {
                if (renderer != 0L) NativeBridge.closeRenderer(renderer)
                renderer = 0L
                synchronized(drawLock) {
                    NativeBridge.closeCancellation(cancellation)
                    cancellation = 0L
                }
            }
        }
        dispatcher.close()
        preparationDispatcher.close()
    }
}
