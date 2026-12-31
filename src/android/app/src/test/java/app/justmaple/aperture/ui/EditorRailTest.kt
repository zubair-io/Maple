package app.justmaple.aperture.ui

import androidx.compose.foundation.layout.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import app.justmaple.aperture.MapleState
import app.justmaple.aperture.MapleViewModel
import app.justmaple.aperture.generated.AdjustmentFields
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.UnconfinedTestDispatcher
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.setMain
import org.junit.After
import org.junit.Assert.*
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

/** The rail over the panel it opens, as the phone stacks them. */
@Composable
internal fun RailUnderPanel(
    model: MapleViewModel,
    state: MapleState,
    rail: RailEditorState,
    layout: RailLayout,
    height: Dp = 480.dp,
) {
    Column(Modifier.width(400.dp)) {
        if (rail.panelOpen) EditorPanel(model, state, rail, layout, height)
        EditorRail(model, state, rail, row = true)
    }
}

@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(RobolectricTestRunner::class)
@Config(qualifiers = "w412dp-h915dp")
class EditorRailTest {
    @get:Rule val compose = createComposeRule()

    private lateinit var fixture: MaskFixture
    private val model get() = fixture.model
    private val rail = RailEditorState()

    @Before
    fun setUp() {
        Dispatchers.setMain(UnconfinedTestDispatcher())
        fixture = MaskFixture("editor-rail-")
    }

    @After
    fun tearDown() {
        fixture.close()
        Dispatchers.resetMain()
    }

    private fun show(layout: RailLayout) =
        compose.setContent {
            val state by model.state.collectAsState()
            RailUnderPanel(model, state, rail, layout)
        }

    private fun value(field: String) =
        model.state.value.values[field] ?: AdjustmentFields.byName.getValue(field).initial

    @Test
    fun everyWindowGetsTheDesignsLayout() {
        assertEquals(RailLayout.Ruler, RailLayout.of(412.dp, 915.dp))
        assertEquals(RailLayout.Short, RailLayout.of(915.dp, 412.dp))
        assertEquals(RailLayout.Stacked, RailLayout.of(800.dp, 1280.dp))
        assertEquals(RailLayout.Side, RailLayout.of(1280.dp, 800.dp))
        assertEquals("An open foldable is still a phone", RailLayout.Ruler, RailLayout.of(700.dp, 840.dp))
    }

    @Test
    fun theSidePanelStaysBelowTheHeaderAndInsideTheWindow() {
        for (height in listOf(561.dp, 700.dp, 800.dp, 1400.dp)) {
            assertTrue(railSideTop(height) >= EDITOR_HEADER_CLEARANCE)
            assertTrue(railSideTop(height) + RailLayout.Side.panelMaxHeight(height) <= height)
        }
    }

    @Test
    fun eachToolOpensItsPanelAndTheOpenOneFoldsIt() {
        show(RailLayout.Ruler)
        compose.onNodeWithTag("editor-tool-exposure").assertIsSelected()
        for ((tool, field) in listOf("color" to "temperature", "effects" to "clarity", "detail" to "sharpen_amount")) {
            compose.onNodeWithTag("editor-rail-$tool").performClick().assertIsSelected()
            compose.onNodeWithTag("editor-tool-$field").assertIsSelected()
        }
        compose.onNodeWithTag("editor-rail-crop").performClick()
        compose.onNodeWithTag("editor-crop-toolbar").assertExists()
        compose.onNodeWithTag("editor-rail-crop").performClick()
        compose.onNodeWithTag("adjustments-panel").assertDoesNotExist()
        compose.onNodeWithTag("editor-rail-light").performClick()
        compose.onNodeWithTag("adjustments-panel").assertExists()
    }

    @Test
    @GraphicsMode(GraphicsMode.Mode.NATIVE) // Real text widths; the legacy mode's are too narrow to overflow.
    fun pickingANameCutOffInASidewaysPhonesColumnShowsAllOfIt() {
        compose.setContent {
            val state by model.state.collectAsState()
            Box(Modifier.width(SHORT_COLUMN_WIDTH)) { EditorPanel(model, state, rail, RailLayout.Short, 246.dp) }
        }
        compose.runOnIdle { rail.open(EditorGroup.Color) }
        val richness = compose.onNodeWithTag("editor-tool-richness")
        fun shownWidth() = richness.fetchSemanticsNode().boundsInRoot.width.toInt()
        val whole = richness.fetchSemanticsNode().size.width
        assertTrue("Richness starts cut off", shownWidth() in 1 until whole)
        richness.performTouchInput { click(centerLeft + Offset(4f, 0f)) }
        compose.waitForIdle()
        richness.assertIsSelected()
        assertEquals(whole, shownWidth())
    }

    @Test
    fun theRulersTapeIncreasesTheValueWhenPulledLeftAndDoubleTapResets() {
        show(RailLayout.Ruler)
        compose.onNodeWithTag("editor-drag-bar").performTouchInput {
            down(center)
            moveBy(Offset(-60f, 0f))
            moveBy(Offset(-60f, 0f))
        }
        compose.runOnIdle {
            assertEquals("exposure", rail.dragged)
            assertTrue(value("exposure") > 0f)
        }
        compose.onNodeWithTag("editor-drag-bar").performTouchInput { up() }
        compose.runOnIdle {
            assertNull(rail.dragged)
            assertTrue("One drag is one undo entry", model.state.value.canUndo)
        }
        compose.onNodeWithTag("editor-drag-bar").performTouchInput { doubleClick() }
        compose.runOnIdle { assertEquals(0f, value("exposure"), 0f) }
    }

    @Test
    fun thePanelShowsEverySliderAndResetsOnlyWhatChanged() {
        show(RailLayout.Side)
        compose.onNodeWithContentDescription("Reset Light").assertDoesNotExist()
        compose.onNodeWithContentDescription("Exposure adjustment").performTouchInput {
            swipe(center, center + Offset(60f, 0f), 200)
        }
        compose.runOnIdle { assertTrue(value("exposure") > 0f) }
        compose.onNodeWithTag("editor-rail-light").assert(hasStateDescription("Edited"))
        compose.onNodeWithContentDescription("Reset Light").performClick()
        compose.runOnIdle { assertEquals(0f, value("exposure"), 0f) }
        compose.onNodeWithTag("editor-rail-light").assert(hasStateDescription("Edited").not())
        for (field in EditorGroup.Light.fields)
            compose.onNodeWithContentDescription("${fieldLabel(field)} adjustment").assertExists()
        compose.onNodeWithContentDescription("Hide adjustments").performClick()
        compose.onNodeWithTag("adjustments-panel").assertDoesNotExist()
    }

    @Test
    fun moreOpensEachExtraTool() {
        show(RailLayout.Side)
        for (tool in ExtraTool.entries.filter { it != ExtraTool.ToneCurve }) {
            compose.onNodeWithTag("editor-rail-more").performClick()
            compose.onNodeWithTag("editor-tool-${tool.id}").performClick()
            compose.onNodeWithTag("editor-panel-title").assertTextEquals(tool.label)
            compose.onNodeWithTag("editor-rail-more").assertIsSelected()
        }
    }
}
