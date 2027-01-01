package app.justmaple.aperture.ui

import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.unit.dp
import app.justmaple.aperture.*
import app.justmaple.aperture.data.*
import java.io.File
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.UnconfinedTestDispatcher
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.setMain
import org.junit.*
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config

@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [36], qualifiers = "w1280dp-h800dp-land-mdpi", instrumentedPackages = [NATIVE_BRIDGE])
class PhotoPathLineTest {
    @get:Rule val compose = createComposeRule()
    @get:Rule val files = TemporaryFolder()

    private lateinit var model: MapleViewModel

    @Before
    fun setUp() {
        Dispatchers.setMain(UnconfinedTestDispatcher())
        File(files.newFolder("Lisbon"), "a.jpg").writeBytes(ByteArray(8))
        CountingTree.resetFlags()
        CountingTree.directory = files.root
        Robolectric.setupContentProvider(CountingTree::class.java, CountingTree.AUTHORITY)
    }

    @After fun tearDown() = Dispatchers.resetMain()

    @Test
    fun previewShowsThePathAndNoClose() {
        open()
        assertEquals(listOf("Photos", "Lisbon", "a.jpg"), path(1280))
        compose.onNodeWithTag("photo-path-line").assertIsDisplayed()
        compose.onNodeWithContentDescription("Close").assertDoesNotExist()
        compose.onNodeWithContentDescription("Open Lisbon").performClick()
        compose.waitUntil(5_000) { model.state.value.mode == PhotoMode.Browse }
        assertEquals("Lisbon", model.state.value.folder?.name)
    }

    @Test
    fun aFolderHigherUpOpensThatFolder() {
        open()
        compose.onNodeWithContentDescription("Open Photos").performClick()
        compose.waitUntil(5_000) { model.state.value.mode == PhotoMode.Browse && model.state.value.folder?.name == "Photos" }
    }

    @Test
    fun theEditorsPhotoNameGoesBackToPreviewAndTheCameraToTheFolder() {
        open()
        edit()
        assertEquals(listOf("Photos", "Lisbon", "a.jpg", "Editor"), path(1280))
        compose.onNodeWithContentDescription("Close").assertDoesNotExist()
        compose.onNodeWithContentDescription("Open a.jpg").performClick()
        compose.waitUntil(5_000) { model.state.value.mode == PhotoMode.Preview }
        edit()
        compose.onNodeWithContentDescription("Back to photos").performClick()
        compose.waitUntil(5_000) { model.state.value.mode == PhotoMode.Browse }
        assertEquals("Lisbon", model.state.value.folder?.name)
    }

    @Test
    fun aNarrowWindowStartsAtThePhotosOwnFolder() {
        open()
        assertEquals(listOf("Lisbon", "a.jpg"), path(759))
        assertEquals(listOf("Photos", "Lisbon", "a.jpg"), path(760))
    }

    @Test fun thePhotoStaysPutOnADesktopSizedWindow() = thePhotoStaysPut()

    @Test @Config(qualifiers = "w411dp-h891dp-port-mdpi") fun thePhotoStaysPutOnAPhone() = thePhotoStaysPut()

    @Test @Config(qualifiers = "w891dp-h411dp-land-mdpi") fun thePhotoStaysPutOnAPhoneOnItsSide() = thePhotoStaysPut()

    @Test @Config(qualifiers = "w800dp-h1280dp-port-mdpi") fun thePhotoStaysPutOnAnUprightTablet() = thePhotoStaysPut()

    private fun thePhotoStaysPut() {
        open()
        val window = compose.onRoot().fetchSemanticsNode().boundsInRoot
        val line = bounds("photo-path-line")
        assertEquals(window, bounds("photo-viewport"))
        assertEquals(window.bottom, line.bottom)
        assertTrue(bounds("preview-filename").bottom <= line.top)
        edit()
        assertEquals(window, bounds("photo-viewport"))
        assertEquals(line.top, bounds("photo-path-line").top)
        val rail = bounds("editor-rail-light")
        assertTrue(rail.bottom <= line.top || rail.left >= bounds("photo-path-line").right)
    }

    private fun path(width: Int) = photoPath(model, model.state.value, width.dp).map { it.name }

    private fun bounds(tag: String): Rect = compose.onNodeWithTag(tag).fetchSemanticsNode().boundsInRoot

    private fun open() {
        val app = RuntimeEnvironment.getApplication()
        val root = Folder(CountingTree.folder, "Photos")
        model = MapleViewModel(app, PhotoLibrary(app), MaskTestRenderer(true), null) { listOf(root) }
        compose.setContent {
            val state by model.state.collectAsState()
            MapleTheme { if (state.selected != null) PhotoSurface(model, state, tablet = true, showInspector = true, {}, {}) }
        }
        compose.waitUntil(5_000) { model.state.value.folders.isNotEmpty() }
        compose.runOnIdle { model.browse(model.state.value.folders.single(), listOf(root)) }
        compose.waitUntil(5_000) { model.state.value.photos.size == 1 }
        compose.runOnIdle { model.openFromBrowse(model.state.value.photos.single(), model.state.value.photos) }
        compose.waitUntil(5_000) { model.state.value.mode == PhotoMode.Preview && !model.state.value.loading }
    }

    private fun edit() {
        compose.runOnIdle { model.edit() }
        compose.waitUntil(5_000) { model.state.value.mode == PhotoMode.Edit && model.state.value.values.isNotEmpty() }
    }
}
