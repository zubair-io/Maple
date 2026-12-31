package app.justmaple.aperture.ui

import android.net.Uri
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.createComposeRule
import app.justmaple.aperture.data.Folder
import org.junit.Assert.*
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

@RunWith(RobolectricTestRunner::class)
class BrowsePathLineTest {
    @get:Rule val compose = createComposeRule()

    @Test
    fun theCameraOpensSourcesAndEachFolderAboveIsALink() {
        val trail = listOf("Photos", "Lisbon", "Drone").map { Folder(Uri.parse("file:///$it"), it) }
        val opened = mutableListOf<String>()
        compose.setContent { BrowsePathLine(trail, { opened += "sources" }, { opened += it.name }) }

        compose.onNodeWithContentDescription("Sources").performClick()
        compose.onNodeWithContentDescription("Open Photos").performClick()
        compose.onNodeWithContentDescription("Open Lisbon").performClick()
        compose.onNodeWithText("Drone").assertExists().assertHasNoClickAction()

        assertEquals(listOf("sources", "Photos", "Lisbon"), opened)
    }
}
