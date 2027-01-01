package app.justmaple.aperture

import android.net.Uri
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.*
import androidx.lifecycle.ViewModelProvider
import androidx.test.platform.app.InstrumentationRegistry
import java.io.File
import org.junit.Assert.*
import org.junit.Rule
import org.junit.Test

class LayoutWalkthroughTest {
    @get:Rule val compose = mainThreadComposeRule<MainActivity>()

    @Test
    fun libraryPreviewEditorAndSettingsRemainReachable() {
        val instrumentation = InstrumentationRegistry.getInstrumentation()
        val context = instrumentation.targetContext
        val source = File(context.filesDir, "layout-gradient.png")
        instrumentation.context.assets.open("rgb-gradient.png").use { input ->
            source.outputStream().use { input.copyTo(it) }
        }
        val model = ViewModelProvider(compose.activity)[MapleViewModel::class.java]
        compose.runOnIdle { model.openSingle(Uri.fromFile(source)) }
        compose.waitUntil(30_000) {
            model.state.value.selected != null && !model.state.value.loading
        }
        compose.runOnIdle { model.back() }
        compose.waitUntil(10_000) { model.state.value.mode == PhotoMode.Browse }
        compose.waitUntil(30_000) {
            compose.onAllNodesWithContentDescription(source.name).fetchSemanticsNodes().isNotEmpty()
        }
        compose.captureWalkthrough("01-library")
        compose.onNodeWithContentDescription(source.name).performClick()
        compose.waitUntil(30_000) {
            model.state.value.mode == PhotoMode.Preview && !model.state.value.loading
        }
        compose.onNodeWithContentDescription("Edit").assertIsDisplayed()
        compose.onNodeWithTag("folder-navigation").assertDoesNotExist()
        val window = compose.onRoot().fetchSemanticsNode().boundsInRoot
        val edit = compose.onNodeWithContentDescription("Edit").fetchSemanticsNode().boundsInRoot
        for (rating in 1..5) {
            val button =
                compose
                    .onNodeWithContentDescription("Rate $rating stars")
                    .fetchSemanticsNode()
                    .boundsInRoot
            assertTrue(
                "Rating button must remain inside the window",
                window.contains(button.topLeft) && button.right <= window.right,
            )
            assertFalse("Edit and rating actions must not overlap", button.overlaps(edit))
        }
        compose.runOnIdle { model.attribute("xmp:Rating", "3.0") }
        compose.onNodeWithContentDescription("Rate 3 stars").assertIsSelected()
        compose.onNodeWithContentDescription("Rate 4 stars").assertIsNotSelected()
        compose.onNodeWithContentDescription("Rate 3 stars").performClick()
        compose.onNodeWithContentDescription("Rate 3 stars").assertIsNotSelected()
        compose.captureWalkthrough("02-preview")
        compose.onNodeWithContentDescription("Edit").performClick()
        compose.waitUntil(60_000) {
            model.state.value.mode == PhotoMode.Edit &&
                model.state.value.values.isNotEmpty() &&
                !model.state.value.rendering
        }
        assertNull(model.state.value.error)
        compose.onNodeWithContentDescription("Photo canvas").assertIsDisplayed()
        compose.onNodeWithTag("folder-navigation").assertDoesNotExist()
        val tablet = context.resources.configuration.smallestScreenWidthDp >= 600
        if (!tablet) {
            compose.onNodeWithContentDescription("More photo actions").performClick()
            compose.onNodeWithText("Show histogram").performClick()
        }
        compose.waitUntil(30_000) {
            compose
                .onNodeWithTag("editor-scopes-chip")
                .fetchSemanticsNode()
                .config[SemanticsProperties.StateDescription] == "Ready"
        }
        compose.captureWalkthrough("03-edit")
        if (tablet) {
            val header = compose.onNodeWithTag("photo-header").fetchSemanticsNode().boundsInRoot
            val panel = compose.onNodeWithTag("adjustments-panel").fetchSemanticsNode().boundsInRoot
            assertTrue("The panel must clear the header", panel.top >= header.bottom)
            compose.onNodeWithContentDescription("Hide adjustments").performClick()
            compose.onNodeWithTag("adjustments-panel").assertDoesNotExist()
            compose.onNodeWithTag("editor-rail-light").performClick()
            compose.onNodeWithTag("adjustments-panel").assertIsDisplayed()
            compose.onNodeWithTag("editor-rail-color").performClick()
            compose.onNodeWithContentDescription("Temp adjustment").assertIsDisplayed()
            compose.onNodeWithContentDescription("Tint adjustment").assertIsDisplayed()
        } else {
            compose.onNodeWithTag("editor-rail-color").performClick()
            compose.onNodeWithTag("editor-tool-temperature").assertIsSelected()
            compose.onNodeWithTag("editor-tool-tint").assertIsDisplayed()
        }
        compose.captureWalkthrough("03-edit-color")
        compose.onNodeWithTag("sub-tool-bw").performClick()
        compose.onNodeWithContentDescription("Gray Mixer Red adjustment").assertDoesNotExist()
        compose.onNodeWithTag("editor-rail-detail").performClick()
        compose.onNodeWithTag("sub-tool-defringe").performClick()
        compose.onNodeWithContentDescription("Defringe Green Hue Hi adjustment").performScrollTo().assertIsDisplayed()
        compose.onNodeWithTag("editor-rail-crop").performClick()
        compose.onNodeWithTag("editor-crop-toolbar").assertIsDisplayed()
        compose.captureWalkthrough("03-edit-crop")
        compose.onNodeWithTag("editor-rail-light").performClick()
        compose.waitForIdle()
        compose.waitUntil(30_000) { !model.state.value.rendering }
        val sliderLabel =
            if (tablet) "Exposure adjustment" else "Exposure"
        compose
            .onNode(
                hasContentDescription(sliderLabel) and
                    SemanticsMatcher.keyIsDefined(SemanticsProperties.ProgressBarRangeInfo)
            )
            .performSemanticsAction(SemanticsActions.SetProgress) {
                it(.25f)
            }
        assertEquals(.25f, model.state.value.values.getValue("exposure"))
        if (tablet) {
            compose.onNodeWithContentDescription("Reset Light").performClick()
            assertEquals(0f, model.state.value.values.getValue("exposure"))
            compose.onNodeWithContentDescription("Undo").performClick()
            assertEquals(.25f, model.state.value.values.getValue("exposure"))
        }
        compose.onNodeWithContentDescription("Undo").performClick()
        assertEquals(0f, model.state.value.values.getValue("exposure"))
        compose.onNodeWithContentDescription("Open ${source.name}").performClick()
        compose.waitUntil(30_000) { model.state.value.mode == PhotoMode.Preview }
        compose.onNodeWithContentDescription("Edit").assertIsDisplayed()
        compose.onNodeWithContentDescription("Back to photos").performClick()
        compose.waitUntil(30_000) { model.state.value.mode == PhotoMode.Browse }
        compose.onNodeWithTag("browse-more").performClick()
        compose.onNodeWithTag("browse-settings").performScrollTo().performClick()
        compose.onNodeWithText("Sources").assertIsDisplayed()
        compose.captureWalkthrough("04-settings")
        compose.onNode(hasText("General") and hasClickAction()).performClick()
        compose.onNodeWithText("Show filmstrip").assertIsDisplayed()
        compose.onNodeWithContentDescription("Back to Settings").performClick()
        compose.onNodeWithText("Sources").performClick()
        compose
            .onNode(hasText("Add folder…") and hasAnyAncestor(hasTestTag("settings-sheet")))
            .assertIsDisplayed()
        compose.captureWalkthrough("05-settings-sources")
        compose.onNodeWithContentDescription("Close Settings").performClick()
        compose.onNodeWithTag("settings-sheet").assertDoesNotExist()
        assertFalse(model.state.value.dirty)
    }
}
