package app.justmaple.aperture.ui

import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.rememberScrollableState
import androidx.compose.foundation.gestures.scrollable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.test.TouchInjectionScope
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.unit.dp
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [36])
class RustGridPinchTest {
    @get:Rule val compose = createComposeRule()

    private class Zoomed : PinchTarget {
        var hasPhotos = true
        val begins = mutableListOf<Offset>()
        val scales = mutableListOf<Float>()
        var ends = 0

        override fun pinchBegin(x: Float, y: Float): Boolean {
            begins += Offset(x, y)
            return hasPhotos
        }

        override fun pinchMove(x: Float, y: Float, scale: Float, seconds: Double) {
            scales += scale
        }

        override fun pinchEnd(seconds: Double) {
            ends += 1
        }
    }

    private val zoomed = Zoomed()
    private var scrolled = 0f
    private var taps = 0

    @Before
    fun content() {
        compose.setContent {
            val state = rememberScrollableState { delta -> scrolled += delta; delta }
            Box(
                Modifier.size(400.dp)
                    .rustGridPinch(zoomed, 1f)
                    .scrollable(state, Orientation.Vertical)
                    .pointerInput(Unit) { detectTapGestures { taps += 1 } }
                    .testTag("grid")
            )
        }
    }

    private fun touch(block: TouchInjectionScope.() -> Unit) =
        compose.onNodeWithTag("grid").performTouchInput(block)

    @Test
    fun twoFingersZoomAroundTheirMiddleAndDoNotScroll() {
        touch {
            down(0, Offset(100f, 100f))
            down(1, Offset(200f, 100f))
            updatePointerTo(0, Offset(50f, 100f))
            updatePointerTo(1, Offset(250f, 100f))
            move()
            up(1)
            moveTo(0, Offset(50f, 300f))
            up(0)
        }
        compose.waitForIdle()
        assertEquals(listOf(Offset(150f, 100f)), zoomed.begins)
        assertEquals(2f, zoomed.scales.last(), 0.01f)
        assertEquals(1, zoomed.ends)
        assertEquals("what is left of the touch does nothing", 0f, scrolled)
        assertEquals(0, taps)
    }

    @Test
    fun oneFingerStillScrollsAndTapsAfterAPinch() {
        touch { down(0, Offset(100f, 100f)); down(1, Offset(200f, 100f)); up(0); up(1) }
        touch { advanceEventTime(500); down(center); moveBy(Offset(0f, 100f)); up() }
        compose.waitForIdle()
        assertTrue(scrolled > 0f)
        touch { advanceEventTime(500); down(center); up() }
        compose.waitForIdle()
        assertEquals(1, taps)
        assertEquals(1, zoomed.begins.size)
    }

    @Test
    fun aSecondFingerTurnsAScrollIntoAPinch() {
        touch { down(0, Offset(100f, 100f)); moveBy(0, Offset(0f, 80f)) }
        compose.waitForIdle()
        val before = scrolled
        assertTrue(before > 0f)
        touch { down(1, Offset(200f, 180f)); moveBy(0, Offset(0f, 60f)); up(0); up(1) }
        compose.waitForIdle()
        assertEquals(before, scrolled)
        assertEquals(1, zoomed.ends)
    }

    @Test
    fun theRegularGridsColumnsAreTheRustGridsLevels() {
        for (columns in listOf(1, 3, 5, 9, MOST_GRID_COLUMNS))
            assertEquals(columns, rustGridColumns(rustGridZoom(columns)))
        assertEquals(0f, rustGridZoom(1))
        assertTrue(rustGridZoom(3) < 0f)
    }
}
