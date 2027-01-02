package app.justmaple.aperture

import android.graphics.Bitmap
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.createComposeRule
import app.justmaple.aperture.data.CountingTree
import app.justmaple.aperture.data.Folder
import app.justmaple.aperture.data.NATIVE_BRIDGE
import app.justmaple.aperture.data.PanoramaChoices
import app.justmaple.aperture.data.PanoramaPreview
import app.justmaple.aperture.data.PanoramaStitcher
import app.justmaple.aperture.data.PanoramaStrategy
import app.justmaple.aperture.data.Photo
import app.justmaple.aperture.data.PhotoLibrary
import app.justmaple.aperture.data.panoramaNames
import app.justmaple.aperture.ui.BrowseGrid
import app.justmaple.aperture.ui.MaskTestRenderer
import app.justmaple.aperture.ui.PanoramaDialog
import app.justmaple.aperture.ui.ShadowNativeGrid
import java.io.File
import java.util.concurrent.CountDownLatch
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.cancel
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.test.UnconfinedTestDispatcher
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.setMain
import org.junit.After
import org.junit.Assert.*
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config

@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(RobolectricTestRunner::class)
@Config(instrumentedPackages = [NATIVE_BRIDGE], shadows = [ShadowNativeGrid::class])
class PanoramaMergeTest {
    @get:Rule val compose = createComposeRule()
    @get:Rule val temporary = TemporaryFolder()
    private val context = RuntimeEnvironment.getApplication()
    private lateinit var library: PhotoLibrary
    private lateinit var photos: List<Photo>
    private lateinit var scope: CoroutineScope
    private val copies = File(context.cacheDir, "panorama")

    @Before
    fun setUp() {
        Dispatchers.setMain(UnconfinedTestDispatcher())
        scope = CoroutineScope(Dispatchers.Main)
        CountingTree.resetFlags()
        CountingTree.directory = temporary.root
        Robolectric.setupContentProvider(CountingTree::class.java, CountingTree.AUTHORITY)
        for (name in listOf("b.DNG", "a.dng", "c.jpg")) File(temporary.root, name).writeText(name)
        library = PhotoLibrary(context)
        photos = runBlocking { library.list(CountingTree.folder) }.photos
    }

    @After
    fun tearDown() {
        scope.cancel()
        Dispatchers.resetMain()
    }

    private class FakeStitcher(val frames: List<File>) : PanoramaStitcher {
        val contents = frames.map { it.readText() }
        @Volatile private var stopped = CountDownLatch(1)
        var waits = false
        var closed = false
        var merged: PanoramaChoices? = null

        override fun preview(choices: PanoramaChoices): PanoramaPreview {
            check(!choices.dropWeak) { "These photos don't overlap" }
            return PanoramaPreview(Bitmap.createBitmap(400, 400, Bitmap.Config.ARGB_8888), 9000, 4500)
        }

        override fun merge(choices: PanoramaChoices, destination: File) {
            merged = choices
            if (waits) {
                stopped.await()
                error("Cancelled")
            }
            destination.writeText("panorama")
        }

        override fun progress() = 2 to 0.5f

        override fun cancel(stop: Boolean) {
            if (stop) stopped.countDown() else stopped = CountDownLatch(1)
        }

        override fun close() {
            closed = true
        }
    }

    private lateinit var fake: FakeStitcher
    private val saved = mutableListOf<String>()

    private fun merge(waits: Boolean = false) =
        PanoramaMerge(context, library, scope, { saved += it.name }) { files ->
            FakeStitcher(files).also { it.waits = waits; fake = it }
        }

    private fun settled(panorama: PanoramaMerge) =
        compose.waitUntil(10_000) { panorama.state.value.let { it != null && it.job == null } }

    @Test
    fun theRawPhotosMergeInNameOrderAndTheResultReplacesNothing() {
        File(temporary.root, "A-PANO.PNG").writeText("theirs")
        val panorama = merge()
        panorama.begin(photos)
        assertEquals(listOf("a.dng", "b.DNG"), panorama.state.value?.frames?.map { it.name })
        panorama.choose(PanoramaChoices(strategy = PanoramaStrategy.Tile))
        panorama.merge()
        settled(panorama)

        assertNull(panorama.state.value?.problem)
        assertEquals("a-pano-2.png", panorama.state.value?.saved)
        assertEquals("panorama", File(temporary.root, "a-pano-2.png").readText())
        assertEquals("theirs", File(temporary.root, "A-PANO.PNG").readText())
        assertEquals(listOf("a.dng", "b.DNG"), fake.contents)
        assertEquals(listOf("dng", "dng"), fake.frames.map { it.extension })
        assertEquals(PanoramaStrategy.Tile, fake.merged?.strategy)
        assertEquals(listOf("a.dng"), saved)

        panorama.close()
        compose.waitUntil(10_000) { fake.closed && copies.list().orEmpty().isEmpty() }
        assertNull(panorama.state.value)
    }

    @Test
    fun aFolderThatCannotTellFileSizesKeepsThePanorama() {
        CountingTree.reportsSize = false
        val panorama = merge()
        panorama.begin(photos)
        panorama.merge()
        settled(panorama)
        assertNull(panorama.state.value?.problem)
        assertEquals("panorama", File(temporary.root, "a-pano.png").readText())
    }

    @Test
    fun aStoppedMergeSavesNothingAndCanStartAgain() {
        val panorama = merge(waits = true)
        panorama.begin(photos)
        panorama.merge()
        compose.waitUntil(10_000) { panorama.state.value?.progress == "Matching frames" }
        panorama.stop()
        settled(panorama)
        assertNull(panorama.state.value?.problem)
        assertEquals(setOf("a.dng", "b.DNG", "c.jpg"), temporary.root.list()!!.toSet())

        fake.waits = false
        panorama.merge()
        settled(panorama)
        assertEquals("a-pano.png", panorama.state.value?.saved)
    }

    @Test
    fun closingTheAppStopsTheMergeAndRemovesTheCopies() {
        val panorama = merge(waits = true)
        panorama.begin(photos)
        panorama.merge()
        compose.waitUntil(10_000) { panorama.state.value?.progress == "Matching frames" }
        scope.cancel()
        panorama.close()
        compose.waitUntil(10_000) { fake.closed && copies.list().orEmpty().isEmpty() }
        assertEquals(setOf("a.dng", "b.DNG", "c.jpg"), temporary.root.list()!!.toSet())
    }

    @Test
    fun onePhotoOrPicturesWithoutARawDoNotMerge() {
        assertTrue(panoramaFrames(photos.filter { it.name != "b.DNG" }).isEmpty())
        assertEquals(2, panoramaFrames(photos).size)
        assertEquals(listOf("IMG_1-pano.png", "IMG_1-pano-2.png", "IMG_1-pano-3.png"), panoramaNames("IMG_1.dng").take(3).toList())
    }

    @Test
    fun theSheetPreviewsSaysWhatWentWrongAndMerges() {
        val panorama = merge()
        compose.setContent { PanoramaDialog(panorama) }
        compose.runOnIdle { panorama.begin(photos) }
        compose.onNodeWithTag("panorama-preview-build").performScrollTo().performClick()
        compose.waitUntil(10_000) { panorama.state.value?.preview != null && panorama.state.value?.job == null }
        compose.onNodeWithTag("panorama-preview").assertExists()
        compose.onNodeWithText("about 9000 × 4500 pixels", substring = true).assertExists()

        compose.onNodeWithText("Leave out").performScrollTo().performClick()
        compose.onNodeWithText("The options changed", substring = true).assertExists()
        compose.onNodeWithTag("panorama-preview-build").performScrollTo().performClick()
        compose.waitUntil(10_000) { panorama.state.value?.problem != null }
        compose.onNodeWithTag("panorama-problem").assertTextEquals("These photos don't overlap")

        compose.onNodeWithTag("panorama-merge").performClick()
        compose.waitUntil(10_000) { panorama.state.value?.saved != null }
        compose.onNodeWithTag("panorama-saved").assertTextContains("a-pano.png", substring = true)
        compose.onNodeWithTag("panorama-done").performClick()
        compose.onNodeWithTag("panorama-dialog").assertDoesNotExist()
    }

    @Test
    @Config(qualifiers = "w360dp-h640dp")
    fun progressStaysInSightUnderAPreviewOnAPhone() {
        val panorama = merge(waits = true)
        compose.setContent { PanoramaDialog(panorama) }
        compose.runOnIdle { panorama.begin(photos) }
        compose.onNodeWithTag("panorama-preview-build").performScrollTo().performClick()
        compose.waitUntil(10_000) { panorama.state.value?.preview != null && panorama.state.value?.job == null }
        compose.onNodeWithTag("panorama-merge").performClick()
        compose.waitUntil(10_000) { panorama.state.value?.progress == "Matching frames" }
        compose.onNodeWithTag("panorama-progress").assertIsDisplayed()
        compose.onNodeWithTag("panorama-stop").performClick()
        settled(panorama)
    }

    private fun barWith(chosen: List<Photo>): MapleViewModel {
        val model = MapleViewModel(context, library, MaskTestRenderer())
        val state = MapleState(folder = Folder(CountingTree.folder, "Trip"), photos = photos)
        compose.setContent { BrowseGrid(model, state, photos, emptyList(), {}) }
        compose.onNodeWithTag("browse-selection-enter").performClick()
        compose.onNodeWithTag("selection-panorama").assertIsNotEnabled()
        compose.runOnIdle { model.browseSelection.selectAll(chosen) }
        return model
    }

    private fun bounds(tag: String) = compose.onNodeWithTag(tag).fetchSemanticsNode().boundsInRoot

    @Test
    @Config(qualifiers = "w1280dp-h800dp-land")
    fun aTabletHasMergePanoramaInWordsRightAfterMoveTo() {
        val model = barWith(photos)
        compose.onNodeWithText("Merge Panorama").assertIsEnabled()
        assertEquals(bounds("selection-move").right, bounds("selection-panorama").left, 1f)
        compose.onNodeWithTag("selection-panorama").performClick()
        compose.onNodeWithTag("panorama-dialog").assertExists()
        assertEquals(2, model.panorama.state.value?.frames?.size)
    }

    @Test
    @Config(qualifiers = "w360dp-h780dp")
    fun aPhoneFitsMoveToAndMergePanoramaInTheBar() {
        barWith(photos)
        compose.onNodeWithTag("selection-panorama").assertIsEnabled().assertContentDescriptionEquals("Merge Panorama")
        assertEquals(bounds("selection-move").right, bounds("selection-panorama").left, 1f)
        val bar = bounds("browse-selection-bar")
        val done = bounds("browse-selection-cancel")
        assertTrue("Done $done in $bar", done.right <= bar.right && done.width >= 56)
        compose.onNodeWithText("3 selected").assertExists()
    }

    @Test
    fun onePictureLeavesMergePanoramaOff() {
        barWith(photos.take(1))
        compose.onNodeWithTag("selection-panorama").assertIsNotEnabled()
    }
}
