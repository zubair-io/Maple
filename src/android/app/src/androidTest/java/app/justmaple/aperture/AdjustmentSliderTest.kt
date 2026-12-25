package app.justmaple.aperture

import androidx.activity.ComponentActivity
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.toPixelMap
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.test.*
import androidx.compose.ui.unit.dp
import app.justmaple.aperture.generated.AdjustmentFields
import app.justmaple.aperture.ui.*
import org.junit.Assert.*
import org.junit.Rule
import org.junit.Test

class AdjustmentSliderTest {
    @get:Rule val compose = mainThreadComposeRule<ComponentActivity>()

    @Test
    fun verticalSwipeAcrossSlidersScrollsWithoutEditing() {
        val values = mutableMapOf<String, Float>()
        var commits = 0
        val list = LazyListState()
        compose.setContent {
            MapleTheme {
                LazyColumn(Modifier.width(320.dp).height(220.dp), state = list) {
                    items(EditorGroup.Detail.fields.size) { index ->
                        val field = EditorGroup.Detail.fields[index]
                        AdjustmentSlider(field, field.initial, true,
                            { values[field.name] = it }, { commits++ })
                    }
                }
            }
        }
        compose.onNodeWithContentDescription("Sharpen Masking adjustment").performTouchInput {
            // Slight diagonal drift must still belong to vertical scrolling.
            swipe(center, center + Offset(4f, -120f), 500)
        }
        compose.runOnIdle {
            assertTrue("Swipe over a slider must scroll the list",
                list.firstVisibleItemIndex > 0 || list.firstVisibleItemScrollOffset > 0)
            assertTrue("Scrolling must not edit an adjustment", values.isEmpty())
            assertEquals(0, commits)
        }
    }

    @Test
    fun horizontalScrubStillChangesValueAndCommitsOnce() {
        val field = AdjustmentFields.byName.getValue("temperature")
        var value by mutableFloatStateOf(field.initial)
        var commits = 0
        compose.setContent {
            MapleTheme {
                Box(Modifier.width(320.dp)) {
                    AdjustmentSlider(field, value, true, { value = it }, { commits++ })
                }
            }
        }
        compose.onNodeWithContentDescription("Temp adjustment").performTouchInput {
            swipe(centerLeft + Offset(20f, 0f), centerRight - Offset(20f, 0f), 500)
        }
        compose.runOnIdle {
            assertTrue(value > field.initial)
            assertEquals(1, commits)
        }
    }

    @Test
    fun theLineTurnsAmberFromItsRestingPlaceToTheValue() {
        val field = AdjustmentFields.byName.getValue("shadows")
        compose.setContent {
            MapleTheme {
                Box(Modifier.width(320.dp).testTag("slider")) { AdjustmentSlider(field, 80f, true, {}, {}) }
            }
        }
        val pixels = compose.onNodeWithTag("slider").captureToImage().toPixelMap()
        fun at(position: Float) = pixels[(pixels.width * position).toInt(), pixels.height / 2]
        assertTrue("Changed part is amber", at(.7f).red - at(.7f).blue > .3f)
        assertTrue("Unchanged part is neutral", at(.2f).red - at(.2f).blue < .1f)
    }
}
