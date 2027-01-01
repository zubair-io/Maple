package app.justmaple.aperture

import android.provider.DocumentsContract
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.createComposeRule
import app.justmaple.aperture.data.CountingTree
import app.justmaple.aperture.data.Folder
import app.justmaple.aperture.data.NATIVE_BRIDGE
import app.justmaple.aperture.data.Photo
import app.justmaple.aperture.data.PhotoLibrary
import app.justmaple.aperture.data.XmpDocument
import app.justmaple.aperture.ui.BrowseGrid
import app.justmaple.aperture.ui.ExportOptions
import app.justmaple.aperture.ui.MaskTestRenderer
import app.justmaple.aperture.ui.ShadowNativeGrid
import java.io.File
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.test.UnconfinedTestDispatcher
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.setMain
import kotlinx.coroutines.withContext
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
class SelectionActionsTest {
    @get:Rule val compose = createComposeRule()
    @get:Rule val temporary = TemporaryFolder()
    private lateinit var model: MapleViewModel
    private lateinit var photos: List<Photo>
    private val tree = DocumentsContract.buildTreeDocumentUri(CountingTree.AUTHORITY, "root")

    @Before
    fun setUp() {
        Dispatchers.setMain(UnconfinedTestDispatcher())
        CountingTree.resetFlags()
        CountingTree.directory = temporary.root
        Robolectric.setupContentProvider(CountingTree::class.java, CountingTree.AUTHORITY)
        for (name in listOf("a", "b", "c")) File(temporary.root, "$name.jpg").writeBytes(byteArrayOf(1))
        File(temporary.root, "a.xmp").writeText(
            XmpDocument().withAttribute("crs:Exposure2012", "0.5").withAttribute("papp:Flag", "pick").serialize())
        val library = PhotoLibrary(RuntimeEnvironment.getApplication())
        photos = runBlocking { library.list(CountingTree.folder) }.photos.sortedBy { it.name }
        model = MapleViewModel(RuntimeEnvironment.getApplication(), library, MaskTestRenderer())
    }

    @After fun tearDown() = Dispatchers.resetMain()

    private fun saved(photo: Photo) = runBlocking { model.library.loadSidecar(photo).document }

    @Test
    fun aRatingReachesEveryCheckedPhotoAndNothingElse() {
        val marks = model.browseSelection.marksWritten.value
        model.markSelection(photos.take(2), "xmp:Rating", "4")
        compose.waitUntil(10_000) { model.browseSelection.marksWritten.value > marks }

        assertEquals(listOf(4, 4, 0), photos.map { saved(it).rating })
        assertEquals("0.5", saved(photos[0]).attribute("crs:Exposure2012"))
        assertEquals("pick", saved(photos[0]).attribute("papp:Flag"))

        model.markSelection(photos.take(1), "papp:Flag", null)
        compose.waitUntil(10_000) { model.browseSelection.marksWritten.value > marks + 1 }
        assertNull(saved(photos[0]).attribute("papp:Flag"))
        assertEquals(4, saved(photos[0]).rating)
    }

    @Test
    fun anExportSkipsAFailedPhotoAndLeavesNoHalfFile() {
        val source = temporary.root
        val exposures = mutableListOf<String?>()
        val options = ExportOptions()

        model.exportSelection(photos, tree, options) { photo, document, destination ->
            exposures += document.attribute("crs:Exposure2012")
            check(photo.name != "b.jpg") { "decoder failed" }
            RuntimeEnvironment.getApplication().contentResolver.openOutputStream(destination)!!.use { it.write(7) }
        }
        compose.waitUntil(10_000) { model.browseSelection.export.value?.running == false }

        val export = checkNotNull(model.browseSelection.export.value)
        assertEquals(3, export.done)
        assertEquals(listOf("b.jpg: decoder failed"), export.failures)
        assertEquals("0.5", exposures.first())
        val names = source.list()!!.toSet()
        assertTrue(options.suggestedFileName("a.jpg") in names)
        assertFalse(options.suggestedFileName("b.jpg") in names)
        assertTrue(photos.all { File(source, it.name).readBytes().contentEquals(byteArrayOf(1)) })
    }

    @Test
    fun movedPhotosLeaveTheFolderWithTheirEditsAndTheRestSayWhy() {
        temporary.newFolder("Trip")
        File(temporary.root, "Trip/b.jpg").writeBytes(byteArrayOf(2))
        CountingTree.supportsMove = true
        val trip = DocumentsContract.buildTreeDocumentUri(CountingTree.AUTHORITY, "root/Trip")
        runBlocking { model.browse(Folder(CountingTree.folder, "Photos")).join() }

        model.moveSelection(photos.take(2), trip)
        compose.waitUntil(10_000) { model.state.value.error != null }

        assertEquals("Operation failed: 1 of 2 photos were not moved.\nb.jpg: That folder already has b.jpg", model.state.value.error)
        assertEquals(listOf("b.jpg", "c.jpg"), model.state.value.photos.map { it.name })
        assertEquals(setOf("a.jpg", "a.xmp", "b.jpg"), File(temporary.root, "Trip").list()!!.toSet())
        assertEquals(byteArrayOf(2).toList(), File(temporary.root, "Trip/b.jpg").readBytes().toList())
        assertFalse(File(temporary.root, "a.xmp").exists())
    }

    @Test
    @Config(qualifiers = "w1280dp-h800dp-land")
    fun aWideBarHasMoveToAndAPhoneHasItInMore() {
        val state = MapleState(folder = Folder(CountingTree.folder, "Trip"), photos = photos)
        compose.setContent { BrowseGrid(model, state, photos, emptyList(), {}) }
        compose.onNodeWithTag("browse-selection-enter").performClick()
        compose.onNodeWithTag("selection-move").assertIsNotEnabled()
        compose.runOnIdle { model.browseSelection.selectAll(photos) }
        compose.onNodeWithTag("selection-move").assertIsEnabled()
        compose.onNodeWithTag("browse-more").performClick()
        compose.onNodeWithTag("browse-move").assertIsEnabled()

        val summary = compose.onNodeWithTag("browse-summary").fetchSemanticsNode().boundsInRoot
        val field = compose.onNodeWithTag("browse-filter-field").fetchSemanticsNode().boundsInRoot
        assertTrue(summary.top >= field.bottom + 8)
    }

    @Test
    fun aPhotoCannotBeOpenedWhileTheCheckedOnesAreBeingSaved() {
        val finish = CompletableDeferred<Unit>()
        CoroutineScope(Dispatchers.Main).launch { model.browseSelection.whileWriting { finish.await() } }
        model.open(photos[0])
        compose.waitUntil(10_000) { model.state.value.error != null }
        assertNull(model.state.value.selected)

        finish.complete(Unit)
        model.open(photos[0])
        compose.waitUntil(10_000) { model.state.value.documentLoaded && !model.state.value.loading }
    }

    @Test
    fun aStoppedExportLeavesTheNextOneAlone() {
        val finish = CompletableDeferred<Unit>()
        val written = mutableListOf<String>()
        model.exportSelection(photos, tree, ExportOptions()) { photo, _, _ -> written += "first ${photo.name}"; finish.await() }
        compose.waitUntil(10_000) { written.isNotEmpty() }
        model.browseSelection.export.update { it?.copy(running = false) }

        model.exportSelection(photos.drop(1), tree, ExportOptions()) { photo, _, _ ->
            if (photo.name == "b.jpg") {
                finish.complete(Unit)
                withContext(Dispatchers.IO) { delay(300) }
            }
            written += "second ${photo.name}"
        }
        compose.waitUntil(10_000) { model.browseSelection.export.value?.running == false }

        assertEquals(2, model.browseSelection.export.value?.done)
        assertEquals(listOf("first a.jpg", "second b.jpg", "second c.jpg"), written)
    }

    @Test
    fun theBarRatesAndMoreHoldsTheRest() {
        val state = MapleState(folder = Folder(CountingTree.folder, "Trip"), photos = photos)
        compose.setContent { BrowseGrid(model, state, photos, emptyList(), {}) }
        compose.onNodeWithTag("browse-selection-bar").assertDoesNotExist()
        compose.onNodeWithTag("browse-selection-enter").performClick()
        compose.onNodeWithText("0 selected").assertExists()
        compose.onNodeWithContentDescription("Rate").assertIsNotEnabled()

        compose.onNodeWithTag("browse-more").performClick()
        compose.onNodeWithTag("browse-paste-settings").assertIsNotEnabled()
        compose.onNodeWithTag("browse-select-all").performClick()
        compose.onNodeWithText("3 selected").assertExists()
        compose.onNodeWithContentDescription("Rate").performClick()
        compose.onNodeWithTag("selection-rate-5").performClick()
        compose.waitUntil(10_000) { model.browseSelection.marksWritten.value > 0 }
        assertEquals(listOf(5, 5, 5), photos.map { saved(it).rating })

        compose.onNodeWithTag("browse-selection-cancel").performClick()
        compose.onNodeWithTag("browse-selection-bar").assertDoesNotExist()
    }

    @Test
    fun theFilterNarrowsByNameAndShowsItsChips() {
        val state = MapleState(folder = Folder(CountingTree.folder, "Trip"), photos = photos)
        compose.setContent { BrowseGrid(model, state, photos, emptyList(), {}) }
        compose.onNodeWithTag("browse-title").assertTextEquals("Trip")
        compose.onNodeWithTag("grid-filter-picks").assertDoesNotExist()
        compose.waitUntil(10_000) { compose.onAllNodesWithTag("browse-photo-a.jpg").fetchSemanticsNodes().isNotEmpty() }

        compose.onNodeWithTag("browse-filter-field").performTextInput("B")
        compose.onNodeWithTag("browse-photo-b.jpg").assertExists()
        compose.onNodeWithTag("browse-photo-a.jpg").assertDoesNotExist()
        compose.onNodeWithTag("browse-summary").assertTextContains("1 of 3 photos", substring = true)

        compose.onNodeWithTag("browse-filter-field").performTextClearance()
        compose.onNodeWithTag("grid-filter-picks").performClick()
        compose.waitUntil(10_000) { compose.onAllNodesWithTag("browse-photo-b.jpg").fetchSemanticsNodes().isEmpty() }
        compose.onNodeWithTag("browse-photo-a.jpg").assertExists()
    }
}
