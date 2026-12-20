package app.justmaple.aperture.ui

import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import app.justmaple.aperture.generated.CanvasZoomAbi.SETTLE_FRAME_LEN

/** A zoom as drawn: Compose pixels per image pixel (never 0 for fit), and the pan in pixels. */
internal data class ShownZoomFrame(val scale: Double, val x: Double, val y: Double)

/**
 * The eased settle after a pinch release (#6773; docs/zoom.md § Continuity). The release commits
 * where the zoom lands at once; the picture then moves there from the frame the fingers left,
 * along the shared core's spring (`maple_android_canvas_settle_frame`). Only the frame clock lives
 * here. A press pauses it on the frame shown: a pinch takes over from that frame, anything else
 * lets it carry on.
 */
@Stable
internal class CanvasZoomSettle(private val native: CanvasZoomNative) {
    /** The frame to draw instead of the model's while the settle runs. */
    var shown by mutableStateOf<ShownZoomFrame?>(null)
        private set

    /** Bumped for each run, to key the frame loop. */
    var run by mutableIntStateOf(0)
        private set

    private var from: ShownZoomFrame? = null
    private var to: ShownZoomFrame? = null
    private var startNanos: Long? = null
    private var paused = false
    private val frame = DoubleArray(SETTLE_FRAME_LEN)

    fun start(from: ShownZoomFrame, to: ShownZoomFrame) {
        stop()
        if (frameAt(from, to, 0.0) == null) return
        this.from = from
        this.to = to
        shown = from
        run += 1
    }

    fun stop() {
        from = null
        to = null
        startNanos = null
        paused = false
        shown = null
    }

    fun pause() {
        if (shown != null) paused = true
    }

    /** A paused settle carries on from the frame it stopped on. */
    fun resume() {
        val stoppedOn = shown ?: return
        val landing = to ?: return
        if (paused) start(stoppedOn, landing)
    }

    /** Advances on each frame until the settle arrives, pauses or stops. */
    suspend fun animate() {
        while (true) {
            val nanos = withFrameNanos { it }
            if (!advance(nanos)) return
        }
    }

    private fun advance(nanos: Long): Boolean {
        val from = from ?: return false
        val to = to ?: return false
        if (paused) return false
        val start = startNanos ?: nanos.also { startNanos = it }
        val next = frameAt(from, to, (nanos - start) / 1e9)
        if (next == null) {
            stop()
            return false
        }
        shown = next
        return true
    }

    private fun frameAt(from: ShownZoomFrame, to: ShownZoomFrame, seconds: Double): ShownZoomFrame? =
        if (native.settleFrame(frame, from.scale, from.x, from.y, to.scale, to.x, to.y, seconds))
            ShownZoomFrame(frame[0], frame[1], frame[2])
        else null
}
