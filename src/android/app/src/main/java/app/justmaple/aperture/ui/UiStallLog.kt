package app.justmaple.aperture.ui

import android.os.Handler
import android.os.HandlerThread
import android.util.Log
import android.view.FrameMetrics
import android.view.Window

/** What the UI thread is doing, for the stall log (#6467). Set at a few points; read on a frame callback. */
internal object UiActivity {
    @Volatile var tag: String = "idle"
}

internal data class StallRecord(
    val tag: String,
    val startNanos: Long,
    val durationNanos: Long,
    val count: Int,
    val lastSeenNanos: Long,
)

/**
 * Frames of 250 ms or more, coalescing repeats of one tag within 5 s into one record that keeps the
 * worst frame, and keeping the last 200 records.
 */
internal class StallRecorder {
    private val records = ArrayDeque<StallRecord>()

    @Synchronized fun records(): List<StallRecord> = records.toList()

    /** The new record when [durationNanos] starts one, else null (too short, or coalesced). */
    @Synchronized
    fun add(tag: String, startNanos: Long, durationNanos: Long): StallRecord? {
        if (durationNanos < THRESHOLD_NANOS) return null
        val end = startNanos + durationNanos
        val repeat = records.indexOfLast { it.tag == tag && startNanos - it.lastSeenNanos <= COALESCE_NANOS }
        if (repeat >= 0) {
            val previous = records[repeat]
            records[repeat] =
                previous.copy(
                    durationNanos = maxOf(previous.durationNanos, durationNanos),
                    count = previous.count + 1,
                    lastSeenNanos = end,
                )
            return null
        }
        val record = StallRecord(tag, startNanos, durationNanos, 1, end)
        records.addLast(record)
        if (records.size > MAX_RECORDS) records.removeFirst()
        return record
    }

    companion object {
        const val THRESHOLD_NANOS = 250_000_000L
        const val COALESCE_NANOS = 5_000_000_000L
        const val MAX_RECORDS = 200
    }
}

/**
 * Feeds a window's frame timings to a [StallRecorder] on a background thread, in release builds too.
 * One thread and one record serve the whole process, so a recreated activity adds neither.
 */
internal class UiStallMonitor(val recorder: StallRecorder = processRecorder) {
    private val listener =
        Window.OnFrameMetricsAvailableListener { _, metrics, _ ->
            val start = metrics.getMetric(FrameMetrics.INTENDED_VSYNC_TIMESTAMP)
            val duration = metrics.getMetric(FrameMetrics.TOTAL_DURATION)
            recorder.add(UiActivity.tag, start, duration)?.let { stall ->
                Log.w(TAG, "UI stall ${stall.durationNanos / 1_000_000} ms during ${stall.tag}")
            }
        }

    fun attach(window: Window) = window.addOnFrameMetricsAvailableListener(listener, processHandler)

    fun detach(window: Window) = window.removeOnFrameMetricsAvailableListener(listener)

    private companion object {
        const val TAG = "MapleStall"
        val processRecorder = StallRecorder()
        val processHandler by lazy { Handler(HandlerThread("maple-frame-metrics").apply { start() }.looper) }
    }
}
