package app.justmaple.aperture.ui

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Test

class StallRecorderTest {
    private val ms = 1_000_000L

    @Test
    fun ignoresFramesUnder250Ms() {
        assertNull(StallRecorder().add("browse", 0, 249 * ms))
    }

    @Test
    fun coalescesRepeatsOfOneTagWithinFiveSecondsAndKeepsTheWorst() {
        val recorder = StallRecorder()
        assertNotNull(recorder.add("grid-scroll", 0, 300 * ms))
        assertNull(recorder.add("grid-scroll", 4_000 * ms, 600 * ms))

        val record = recorder.records().single()
        assertEquals(2, record.count)
        assertEquals(600 * ms, record.durationNanos)
        assertEquals(4_600 * ms, record.lastSeenNanos)

        assertNotNull(recorder.add("grid-scroll", 20_000 * ms, 300 * ms))
        assertNotNull(recorder.add("editor", 20_100 * ms, 300 * ms))
        assertEquals(3, recorder.records().size)
    }

    @Test
    fun keepsTheLast200() {
        val recorder = StallRecorder()
        repeat(StallRecorder.MAX_RECORDS + 3) { recorder.add("browse", it * 10_000 * ms, 300 * ms) }
        assertEquals(StallRecorder.MAX_RECORDS, recorder.records().size)
        assertEquals(30_000 * ms, recorder.records().first().startNanos)
    }
}
