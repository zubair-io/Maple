package app.justmaple.aperture.ui

import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.rememberScrollableState
import androidx.compose.foundation.gestures.scrollable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.TouchInjectionScope
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.performMouseInput
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.test.swipeDown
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
class ElasticOverscrollTest {
    @get:Rule val compose = createComposeRule()
    private val pulls = mutableListOf<Float>()
    private var scroll = 0f
    private val last get() = pulls.lastOrNull() ?: 0f

    @Before
    fun content() {
        val elastic = ElasticOverscroll { pulls += it }
        compose.setContent {
            val state = rememberScrollableState { delta ->
                val before = scroll
                scroll = (before - delta).coerceIn(0f, END)
                before - scroll
            }
            Box(
                Modifier.size(400.dp)
                    .scrollable(state, Orientation.Vertical, overscrollEffect = elastic)
                    .testTag("list")
            )
        }
    }

    private fun touch(block: TouchInjectionScope.() -> Unit) =
        compose.onNodeWithTag("list").performTouchInput(block)

    /** Past the touch slop, so later moves count in full. */
    private fun TouchInjectionScope.grab(direction: Float) {
        down(center)
        moveBy(Offset(0f, direction * (viewConfiguration.touchSlop + 1f)))
    }

    @Test
    fun aHeldPullPastTheTopStaysUntilReleaseThenSpringsBack() {
        touch { grab(1f); moveBy(Offset(0f, 60f)) }
        compose.waitForIdle()
        assertEquals(61f, last, 1f)
        assertEquals(0f, scroll)

        touch { advanceEventTime(200); up() }
        compose.waitForIdle()
        assertEquals(0f, last)
        assertTrue("springs back over several frames", pulls.count { it in 1f..59f } > 5)
        assertTrue("never crosses the edge or stretches further", pulls.all { it in 0f..62f })
    }

    @Test
    fun theBottomStretchesTheOtherWay() {
        scroll = END
        touch { grab(-1f); moveBy(Offset(0f, -60f)) }
        compose.waitForIdle()
        assertEquals(-61f, last, 1f)
        assertEquals(END, scroll)
    }

    @Test
    fun draggingBackUnwindsTheStretchBeforeItScrolls() {
        touch { grab(1f); moveBy(Offset(0f, 60f)); moveBy(Offset(0f, -40f)) }
        compose.waitForIdle()
        assertEquals(21f, last, 1f)
        assertEquals(0f, scroll)

        touch { moveBy(Offset(0f, -40f)) }
        compose.waitForIdle()
        assertEquals(0f, last)
        assertEquals(19f, scroll, 1f)
    }

    @Test
    fun aFlickBouncesOffTheEndItReaches() {
        scroll = 300f
        touch { swipeDown(startY = 100f, endY = 300f, durationMillis = 60) }
        compose.waitForIdle()
        assertEquals(0f, scroll)
        assertTrue("stretches", pulls.max() > 5f)
        assertEquals(0f, last)
    }

    @Test
    fun aFlickBackFromAStretchCarriesOnIntoThePhotos() {
        touch {
            grab(1f)
            moveBy(Offset(0f, 120f))
            repeat(5) { moveBy(Offset(0f, -20f), delayMillis = 8) }
            up()
        }
        compose.waitForIdle()
        assertEquals(0f, last)
        assertTrue("scrolls on", scroll > 20f)
    }

    @Test
    fun aFingerCatchesTheStretchPartWay() {
        touch { grab(1f); moveBy(Offset(0f, 100f)) }
        compose.mainClock.autoAdvance = false
        touch { advanceEventTime(200); up() }
        compose.mainClock.advanceTimeBy(80)
        touch { down(center); moveBy(Offset(0f, 10f)) }
        compose.mainClock.advanceTimeBy(32)
        val caught = last
        assertTrue("caught part-way: $caught", caught > 10f && caught < 100f)
        compose.mainClock.advanceTimeBy(1_000)
        assertEquals(caught, last)
        touch { up() }
        compose.mainClock.autoAdvance = true
        compose.waitForIdle()
        assertEquals(0f, last)
    }

    @OptIn(ExperimentalTestApi::class)
    @Test
    fun aMouseWheelStopsAtTheEnd() {
        compose.onNodeWithTag("list").performMouseInput { moveTo(center); scroll(-5f) }
        compose.waitForIdle()
        assertTrue(pulls.isEmpty())
    }

    private companion object {
        const val END = 1000f
    }
}
