package app.justmaple.aperture.ui

import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.createComposeRule
import app.justmaple.aperture.MapleState
import app.justmaple.aperture.data.CountingTree
import app.justmaple.aperture.data.Folder
import app.justmaple.aperture.data.PhotoLibrary
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment

@RunWith(RobolectricTestRunner::class)
class FolderTreeArrowTest {
    @get:Rule val compose = createComposeRule()
    @get:Rule val temporary = TemporaryFolder()

    @Test
    fun onlyAFolderWithFoldersInItHasAnArrow() {
        CountingTree.resetFlags()
        CountingTree.directory = temporary.root
        Robolectric.setupContentProvider(CountingTree::class.java, CountingTree.AUTHORITY)
        temporary.newFolder("Lisbon", "Drone")
        temporary.newFolder("Film tests")
        val sources = MapleState(sources = listOf(Folder(CountingTree.folder, "Photos")))
        compose.setContent {
            val scope = rememberCoroutineScope()
            val tree = remember { FolderTree(PhotoLibrary(RuntimeEnvironment.getApplication()), scope) }
            FolderSources(sources, tree, {}, {}, {}, null)
        }
        fun arrows(name: String) = compose.onAllNodesWithContentDescription("Expand folder $name").fetchSemanticsNodes().size

        compose.waitUntil(5_000) { arrows("Photos") == 1 }
        compose.onNodeWithContentDescription("Expand folder Photos").performClick()
        compose.waitUntil(5_000) { arrows("Lisbon") == 1 }
        compose.waitForIdle()
        compose.onNodeWithText("Film tests").assertExists()
        compose.onNodeWithContentDescription("Expand folder Film tests").assertDoesNotExist()
        compose.onNodeWithContentDescription("Expand folder Lisbon").performClick()
        compose.waitUntil(5_000) { compose.onAllNodesWithText("Drone").fetchSemanticsNodes().isNotEmpty() }
    }
}
