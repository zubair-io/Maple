package app.justmaple.aperture.ui

import android.media.ExifInterface
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.unit.dp
import app.justmaple.aperture.*
import app.justmaple.aperture.data.*
import java.io.File
import java.util.Locale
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
@Config(sdk = [36], qualifiers = "en-rGB-w1280dp-h800dp-land-mdpi", instrumentedPackages = [NATIVE_BRIDGE])
class PreviewBarTest {
    @get:Rule val compose = createComposeRule()
    @get:Rule val files = TemporaryFolder()

    @Before
    fun setUp() {
        Dispatchers.setMain(UnconfinedTestDispatcher())
        listOf("a.jpg", "b.jpg", "c.jpg").forEach { File(files.root, it).writeBytes(TINY_JPEG) }
        ExifInterface(File(files.root, "a.jpg").path).apply {
            setAttribute(ExifInterface.TAG_MODEL, "X-T5")
            setAttribute(ExifInterface.TAG_FOCAL_LENGTH, "23/1")
            setAttribute(ExifInterface.TAG_F_NUMBER, "8.0")
            setAttribute(ExifInterface.TAG_EXPOSURE_TIME, "0.002")
            setAttribute(ExifInterface.TAG_ISO_SPEED_RATINGS, "160")
            setAttribute(ExifInterface.TAG_DATETIME_ORIGINAL, "2026:03:07 10:15:00")
            saveAttributes()
        }
        CountingTree.resetFlags()
        CountingTree.directory = files.root
        Robolectric.setupContentProvider(CountingTree::class.java, CountingTree.AUTHORITY)
    }

    @After fun tearDown() = Dispatchers.resetMain()

    @Test
    fun theWindowPicksTheSameLayoutAsApple() {
        assertEquals(PreviewBarLayout.Phone, PreviewBarLayout.of(411.dp, 891.dp))
        assertEquals(PreviewBarLayout.Short, PreviewBarLayout.of(891.dp, 411.dp))
        assertEquals(PreviewBarLayout.Tablet, PreviewBarLayout.of(800.dp, 1280.dp))
        assertEquals(PreviewBarLayout.Roomy, PreviewBarLayout.of(1280.dp, 800.dp))
    }

    @Test
    fun theCameraLineLeavesOutWhatThePhotoLacks() {
        val exif = parseExifAttributes(mapOf("FNumber" to "5.6", "ExposureTime" to "2"))
        assertEquals("f/5.6 · 2 s", previewCameraLine(exif, Locale.UK))
        assertEquals("", previewCameraLine(PhotoExifMetadata(), Locale.UK))
    }

    @Test
    fun aWideWindowPutsTheNameStripStarsAndEditInOneRow() {
        show(PreviewBarLayout.Roomy, 1280, 800)
        val name = bounds("preview-filename")
        val strip = bounds("photo-filmstrip")
        val star = compose.onNodeWithContentDescription("Rate 1 stars").fetchSemanticsNode().boundsInRoot
        val edit = compose.onNodeWithContentDescription("Edit").fetchSemanticsNode().boundsInRoot
        assertTrue(name.right <= strip.left && strip.right <= star.left && star.right <= edit.left)
        assertTrue(strip.top < name.bottom && star.top < strip.bottom)
    }

    @Test
    fun aWideWindowKeepsMoreInTheBarAndAPhoneBesideClose() {
        assertEquals(listOf(false, true, true, true),
            listOf(PreviewBarLayout.Phone, PreviewBarLayout.Short, PreviewBarLayout.Tablet, PreviewBarLayout.Roomy).map { it.holdsMore })
        val model = showSurface()
        val more = compose.onNodeWithContentDescription("More photo actions").fetchSemanticsNode().boundsInRoot
        val edit = compose.onNodeWithContentDescription("Edit").fetchSemanticsNode().boundsInRoot
        val star = compose.onNodeWithContentDescription("Rate 5 stars").fetchSemanticsNode().boundsInRoot
        assertTrue(star.right <= more.left && more.right <= edit.left)
        assertTrue(more.top < edit.bottom && more.bottom > edit.top)
        compose.onNodeWithTag("photo-header").onChildren().assertCountEquals(1)
        compose.onNodeWithTag("canvas-zoom-indicator").assertDoesNotExist()
        assertEquals(PhotoMode.Preview, model.state.value.mode)
    }

    @Test
    fun aPhoneStacksTheStripTheNameAndTheActions() {
        show(PreviewBarLayout.Phone, 400, 800)
        val name = bounds("preview-filename")
        val star = compose.onNodeWithContentDescription("Rate 1 stars").fetchSemanticsNode().boundsInRoot
        assertTrue(bounds("photo-filmstrip").bottom <= name.top && name.bottom <= star.top)
    }

    @Test
    fun theCameraLineIsReadFromThePhoto() {
        show(PreviewBarLayout.Phone, 400, 800)
        compose.waitUntil(5_000) { compose.onAllNodesWithTag("preview-camera-line").fetchSemanticsNodes().isNotEmpty() }
        compose.onNodeWithTag("preview-camera-line")
            .assertTextEquals("X-T5 · 23 mm · f/8 · 1/500 · ISO 160 · Saturday 7 March")
    }

    @Test
    fun tappingTheCurrentRatingClearsIt() {
        val model = show(PreviewBarLayout.Phone, 400, 800)
        compose.waitUntil(5_000) { model.state.value.canChangeMetadata }
        compose.onNodeWithContentDescription("Rate 3 stars").performClick()
        compose.onNodeWithContentDescription("Rate 2 stars").assertIsSelected()
        compose.onNodeWithContentDescription("Rate 4 stars").assertIsNotSelected()
        assertEquals(3, model.state.value.document.rating)
        compose.onNodeWithContentDescription("Rate 3 stars").performClick()
        assertEquals(0, model.state.value.document.rating)
    }

    @Test
    fun aFrameInTheStripOpensItsPhoto() {
        val model = show(PreviewBarLayout.Phone, 400, 800)
        compose.onNodeWithTag("photo-filmstrip").onChildren()[1].performClick()
        compose.waitUntil(5_000) { model.state.value.selected?.name == "b.jpg" }
        compose.onNodeWithTag("preview-filename").assertTextEquals("b.jpg")
    }

    private fun bounds(tag: String): Rect = compose.onNodeWithTag(tag).fetchSemanticsNode().boundsInRoot

    private fun showSurface() = show { model, state ->
        PhotoSurface(model, state, tablet = true, showInspector = true, {}, {})
    }

    private fun show(layout: PreviewBarLayout, width: Int, height: Int) = show { model, state ->
        Box(Modifier.size(width.dp, height.dp), Alignment.BottomStart) { PreviewBar(model, state, layout) }
    }

    private fun show(content: @Composable (MapleViewModel, MapleState) -> Unit): MapleViewModel {
        val app = RuntimeEnvironment.getApplication()
        val root = Folder(CountingTree.folder, "Photos")
        val model = MapleViewModel(app, PhotoLibrary(app), MaskTestRenderer(true), null) { listOf(root) }
        compose.setContent {
            val state by model.state.collectAsState()
            MapleTheme { content(model, state) }
        }
        compose.waitUntil(5_000) { model.state.value.photos.size == 3 }
        val photos = model.state.value.photos.sortedBy { it.name }
        compose.runOnIdle { model.openFromBrowse(photos.first(), photos) }
        compose.waitForIdle()
        return model
    }

    private companion object {
        val TINY_JPEG: ByteArray =
            java.util.Base64.getDecoder().decode(
                "/9j/4AAQSkZJRgABAQAAAQABAAD/2wBDABsSFBcUERsXFhceHBsgKEIrKCUlKFE6PTBCYFVlZF9VXVtqeJmBanGQc1" +
                    "tdhbWGkJ6jq62rZ4C8ybqmx5moq6T/wAALCAAIAAgBAREA/8QAFAABAAAAAAAAAAAAAAAAAAAAAP/EABQQAQAAAAAA" +
                    "AAAAAAAAAAAAAAD/2gAIAQEAAD8AP//Z"
            )
    }
}
