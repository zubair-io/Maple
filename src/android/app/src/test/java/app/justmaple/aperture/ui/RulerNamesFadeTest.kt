package app.justmaple.aperture.ui

import android.graphics.Bitmap
import android.graphics.Canvas
import android.view.View
import androidx.compose.foundation.ScrollState
import androidx.compose.foundation.background
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.*
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.AbsoluteAlignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import org.junit.Assert.*
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.GraphicsMode

@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class RulerNamesFadeTest {
    @get:Rule val compose = createComposeRule()

    /** Opacity just inside the left and right edges of an overflowing row at its start. */
    private fun edges(direction: LayoutDirection): Pair<Int, Int> {
        lateinit var view: View
        val scroll = ScrollState(0)
        compose.setContent {
            view = LocalView.current
            CompositionLocalProvider(LocalLayoutDirection provides direction) {
                Box(Modifier.fillMaxSize(), contentAlignment = AbsoluteAlignment.TopLeft) {
                    Box(Modifier.width(100.dp).fadingWhereItScrolls(scroll).horizontalScroll(scroll)) {
                        Box(Modifier.size(300.dp, 20.dp).background(Color.White))
                    }
                }
            }
        }
        compose.waitForIdle()
        val width = (100 * view.resources.displayMetrics.density).toInt()
        val drawn = Bitmap.createBitmap(width, 10, Bitmap.Config.ARGB_8888)
        compose.runOnUiThread { view.draw(Canvas(drawn)) }
        return (drawn.getPixel(1, 5) ushr 24) to (drawn.getPixel(width - 2, 5) ushr 24)
    }

    @Test
    fun aRowReadLeftToRightFadesOnTheRight() {
        val (left, right) = edges(LayoutDirection.Ltr)
        assertEquals(255, left)
        assertTrue("right edge $right", right < 64)
    }

    @Test
    fun aRowReadRightToLeftFadesOnTheLeft() {
        val (left, right) = edges(LayoutDirection.Rtl)
        assertEquals(255, right)
        assertTrue("left edge $left", left < 64)
    }
}
