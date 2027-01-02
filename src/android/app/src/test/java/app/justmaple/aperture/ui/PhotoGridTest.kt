package app.justmaple.aperture.ui

import android.graphics.Bitmap
import android.graphics.SurfaceTexture
import android.net.Uri
import android.view.Surface
import android.view.SurfaceHolder
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshots.Snapshot
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.StateRestorationTester
import androidx.compose.ui.test.junit4.createComposeRule
import app.justmaple.aperture.MapleState
import app.justmaple.aperture.MapleViewModel
import app.justmaple.aperture.data.CountingTree
import app.justmaple.aperture.data.Folder
import app.justmaple.aperture.data.NATIVE_BRIDGE
import app.justmaple.aperture.data.Photo
import app.justmaple.aperture.data.PhotoLibrary
import app.justmaple.aperture.data.XmpDocument
import java.lang.reflect.Proxy
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.StandardTestDispatcher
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
import org.robolectric.annotation.GraphicsMode

@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [36], qualifiers = "w360dp-h640dp-mdpi", instrumentedPackages = [NATIVE_BRIDGE], shadows = [ShadowNativeGrid::class])
class PhotoGridTest {
    @get:Rule val compose = createComposeRule(StandardTestDispatcher())
    @get:Rule val temporary = TemporaryFolder()
    private lateinit var model: MapleViewModel
    private var state by mutableStateOf(MapleState())
    private var mounted by mutableStateOf(true)

    private fun photos(folder: String, count: Int) =
        (0 until count).map { "%03d.dng".format(it) }
            .map { Photo(Uri.parse("file:///none/$folder/$it"), it, 1, 1, null) }

    private fun folder(name: String, count: Int, folders: List<Folder> = emptyList()) =
        MapleState(folder = Folder(Uri.parse("file:///none/$name"), name), photos = photos(name, count), folders = folders)

    private fun newModel() = MapleViewModel(
        RuntimeEnvironment.getApplication(), PhotoLibrary(RuntimeEnvironment.getApplication()), MaskTestRenderer())

    @Before
    fun setUp() {
        Dispatchers.setMain(UnconfinedTestDispatcher())
        model = newModel()
    }

    @After fun tearDown() = Dispatchers.resetMain()

    private fun show(first: MapleState) {
        state = first
        compose.setContent { if (mounted) BrowseGrid(model, state, state.photos, state.folders, {}) }
        awaitPhoto("000.dng")
    }

    private fun awaitPhoto(name: String) =
        compose.waitUntil(10_000) { compose.onAllNodesWithTag("browse-photo-$name").fetchSemanticsNodes().isNotEmpty() }

    private fun awaitCount(photos: Int) =
        compose.waitUntil(10_000) { compose.runOnIdle { ShadowNativeGrid.rects.size == photos * 4 } }

    private fun scrollTo(photo: Int) {
        compose.onNodeWithTag("browse-grid").performSemanticsAction(SemanticsActions.ScrollToIndex) { it(photo) }
        compose.waitForIdle()
    }

    @Test
    fun anotherFolderStartsAtTheTopWhileTheSameOneKeepsItsPlace() {
        show(folder("Portfolio", 200))
        scrollTo(90)
        val place = ShadowNativeGrid.scroll
        assertTrue(place > 0f)

        compose.runOnIdle { state = folder("Portfolio", 300) }
        awaitCount(300)
        assertEquals(place, ShadowNativeGrid.scroll, .5f)

        compose.runOnIdle { mounted = false }
        compose.runOnIdle { mounted = true }
        compose.waitForIdle()
        assertEquals("back from a photo", place, ShadowNativeGrid.scroll, .5f)

        compose.runOnIdle { state = folder("Iceland", 200) }
        awaitCount(200)
        assertEquals(0f, ShadowNativeGrid.scroll, 0f)
    }

    @Test
    fun aRestartComesBackToTheSamePlaceBeforeThePhotosHaveBeenLookedAt() {
        val process = StateRestorationTester(compose)
        state = folder("Portfolio", 200)
        process.setContent { BrowseGrid(model, state, state.photos, state.folders, {}) }
        awaitPhoto("000.dng")
        scrollTo(90)
        val place = ShadowNativeGrid.scroll
        assertTrue(place > 0f)

        model = newModel()
        process.emulateSavedInstanceStateRestore()
        awaitPhoto("090.dng")
        assertEquals(place, ShadowNativeGrid.scroll, .5f)
    }

    @Test
    fun aRestartComesBackToTheSamePlaceAmongFoldersWithoutPhotos() {
        val process = StateRestorationTester(compose)
        val folders = (0 until 60).map { Folder(Uri.parse("file:///none/Portfolio/$it"), "$it") }
        state = folder("Portfolio", 0, folders)
        process.setContent { BrowseGrid(model, state, state.photos, state.folders, {}) }
        compose.waitUntil(10_000) { compose.runOnIdle { ShadowNativeGrid.labels.size == 60 } }
        compose.runOnIdle { BrowseGridHosts.current?.scrollBy(500f) }
        compose.waitForIdle()
        assertEquals(500f, ShadowNativeGrid.scroll, 0f)

        model = newModel()
        process.emulateSavedInstanceStateRestore()
        compose.waitUntil(10_000) { compose.runOnIdle { ShadowNativeGrid.scroll == 500f } }
    }

    private fun comeBack() {
        val holder = Proxy.newProxyInstance(javaClass.classLoader, arrayOf(SurfaceHolder::class.java)) { _, _, _ ->
            Surface(SurfaceTexture(0))
        } as SurfaceHolder
        compose.runOnIdle {
            BrowseGridHosts.host(RuntimeEnvironment.getApplication(), model.library.tiles, 360f, 640f).surfaceCreated(holder)
        }
    }

    @Test
    fun photosAreLookedAtAgainWhenTheGridComesBack() {
        show(folder("Portfolio", 3))
        compose.waitForIdle()
        ShadowNativeGrid.asked.clear()

        comeBack()
        compose.waitUntil(10_000) { compose.runOnIdle { ShadowNativeGrid.asked.toSet() == setOf(0, 1, 2) } }
    }

    @Test
    fun aPictureOfTheGridCoversTheNewSurfaceUntilItHasDrawn() {
        show(folder("Portfolio", 40))
        comeBack()
        compose.waitUntil(5_000) { BrowseGridHosts.current?.standIn == null }

        compose.runOnIdle { mounted = false }
        compose.runOnIdle { ShadowNativeGrid.pictures = 0 }
        compose.mainClock.autoAdvance = false
        compose.runOnUiThread {
            mounted = true
            Snapshot.sendApplyNotifications()
        }
        compose.mainClock.advanceTimeBy(32)
        comeBack()
        assertEquals(1, ShadowNativeGrid.pictures)
        assertNotNull("the surface's frame isn't on screen yet", BrowseGridHosts.current?.standIn)
        compose.mainClock.advanceTimeBy(200)
        assertNull(BrowseGridHosts.current?.standIn)
    }

    @Test
    fun aZoomedGridComesBackToTheSamePhotoWhenTheGraphicsDriverWentAway() {
        RuntimeEnvironment.getApplication().getSharedPreferences("browse-grid", 0).edit().putFloat("zoom", 9f).commit()
        show(folder("Portfolio", 200))
        scrollTo(90)
        val place = ShadowNativeGrid.scroll
        assertTrue(place > 0f)

        ShadowNativeGrid.isLost = true
        comeBack()
        compose.waitForIdle()
        assertFalse(ShadowNativeGrid.isLost)
        assertEquals(place, ShadowNativeGrid.scroll, .5f)
    }

    @Test
    fun headingsAreGoneAsSoonAsAZoomMovesThePhotos() {
        show(folder("Portfolio", 40))
        fun headings() = compose.onAllNodes(isHeading() and hasContentDescription("No date, 40 photos")).fetchSemanticsNodes().size
        compose.waitUntil(10_000) { headings() == 1 }

        compose.mainClock.autoAdvance = false
        compose.runOnUiThread {
            ShadowNativeGrid.isPlaced = false
            BrowseGridHosts.current?.scrollBy(1f)
        }
        compose.mainClock.advanceTimeBy(32)
        assertEquals(0, headings())

        compose.mainClock.autoAdvance = true
        compose.runOnUiThread {
            ShadowNativeGrid.isPlaced = true
            BrowseGridHosts.current?.scrollBy(-1f)
        }
        compose.waitForIdle()
        assertEquals(1, headings())
    }

    @Test
    @GraphicsMode(GraphicsMode.Mode.NATIVE)
    fun theGridDrawsTheFoldersAndHeadingsAndAgainOnlyWhenTheyChange() {
        val trip = Folder(Uri.parse("file:///none/Portfolio/Trip"), "Trip")
        show(folder("Portfolio", 40, listOf(trip)))
        compose.waitUntil(10_000) { compose.runOnIdle { ShadowNativeGrid.labels.size == 2 && ShadowNativeGrid.labelPictures.size >= 2 } }
        val (tile, heading) = ShadowNativeGrid.labels
        val drawn = ShadowNativeGrid.labelPictures.toMap()
        assertEquals(64, drawn.getValue(tile).height)
        assertEquals(MapleColors.tile.toArgb(), drawn.getValue(tile).getPixel(90, 2))
        assertTrue("the heading has words", drawn.getValue(heading).let { it.getPixel(0, 0) == 0 && hasInk(it) })

        scrollTo(20)
        compose.runOnIdle { BrowseGridHosts.current?.scrollBy(-10_000f) }
        compose.waitForIdle()
        assertEquals(drawn, ShadowNativeGrid.labelPictures)

        compose.onNode(isHeading() and hasContentDescription("No date, 40 photos")).performClick()
        compose.waitUntil(10_000) { compose.runOnIdle { ShadowNativeGrid.labels.last().let { it != heading && it in ShadowNativeGrid.labelPictures } } }
        assertEquals(tile, ShadowNativeGrid.labels.first())
    }

    @Test
    fun aFoldersTileIsDrawnAgainOnceItsPhotosAreCounted() {
        CountingTree.resetFlags()
        CountingTree.directory = temporary.root
        Robolectric.setupContentProvider(CountingTree::class.java, CountingTree.AUTHORITY)
        listOf("1.dng", "2.dng").forEach(temporary::newFile)
        val gate = CountingTree.Gate(CountingTree.ROOT)
        CountingTree.listingGate = gate
        show(folder("Portfolio", 3, listOf(Folder(CountingTree.folder, "Trip"))))
        compose.waitForIdle()
        val uncounted = ShadowNativeGrid.labels.first()

        gate.release.countDown()
        compose.waitUntil(10_000) {
            compose.runOnIdle { ShadowNativeGrid.labels.first().let { it != uncounted && it in ShadowNativeGrid.labelPictures } }
        }
        compose.onNodeWithTag("folder-tile:${CountingTree.folder}").assertContentDescriptionEquals("Folder Trip", "2 photos")
    }

    private fun hasInk(picture: Bitmap) =
        (0 until picture.width).any { x -> (0 until picture.height).any { y -> picture.getPixel(x, y) != 0 } }

    @Test
    fun photosPastTheScreenHaveNoNodesAndScrollingBringsThem() {
        show(folder("Portfolio", 200))
        compose.onNodeWithTag("browse-photo-150.dng").assertDoesNotExist()
        scrollTo(150)
        compose.onNodeWithTag("browse-photo-150.dng").assertIsDisplayed()
        compose.onNodeWithTag("browse-photo-000.dng").assertDoesNotExist()
    }

    @Test
    fun aDragScrollsThePhotosAndTheFoldersWithThem() {
        show(folder("Portfolio", 200, listOf(Folder(Uri.parse("file:///none/Portfolio/Trip"), "Trip"))))
        val tile = compose.onNodeWithTag("folder-tile:file:///none/Portfolio/Trip")
        val before = tile.fetchSemanticsNode().positionInRoot.y
        compose.onNodeWithTag("browse-grid").performTouchInput { down(center); moveBy(androidx.compose.ui.geometry.Offset(0f, -60f)) }
        compose.waitForIdle()

        val scrolled = ShadowNativeGrid.scroll
        assertTrue(scrolled > 0f)
        assertEquals(before - scrolled, tile.fetchSemanticsNode().positionInRoot.y, 1f)
        val first = compose.onNodeWithTag("browse-photo-000.dng").fetchSemanticsNode().positionInRoot.y
        assertTrue("photos lie below the folders", first > tile.fetchSemanticsNode().positionInRoot.y)
    }

    @Test
    fun aTapOpensALongPressChecksAndTheGridDrawsTheCheck() {
        show(folder("Portfolio", 3))
        compose.onNodeWithTag("browse-photo-001.dng").performTouchInput { longClick() }
        compose.waitForIdle()
        assertEquals(setOf("file:///none/Portfolio/001.dng"), model.browseSelection.state.value.ids)
        compose.onNodeWithTag("browse-photo-001.dng").assertIsSelected().assertIsOn()
        compose.onNodeWithTag("browse-photo-000.dng").assertIsNotSelected().assertIsOff()
        assertEquals(listOf(GridMarks.UNCHECKED, GridMarks.CHECKED), listOf(0, 1).map { ShadowNativeGrid.looks.getValue(it) and 0x3f })

        compose.onNodeWithTag("browse-photo-000.dng").performClick()
        compose.waitForIdle()
        assertEquals(2, model.browseSelection.state.value.ids.size)
        compose.onNodeWithTag("browse-photo-000.dng").performClick()
        compose.onNodeWithTag("browse-photo-001.dng").performClick()
        compose.runOnIdle { model.browseSelection.cancel() }
        compose.waitForIdle()
        assertEquals(GridMarks.PLAIN, ShadowNativeGrid.looks.getValue(1))
    }

    @Test
    fun afterTheSelectButtonATapChecksAPhotoAndOpensNone() {
        show(folder("Portfolio", 3))
        compose.onNodeWithTag("browse-selection-enter").performClick()
        for (name in listOf("000", "001", "002")) compose.onNodeWithTag("browse-photo-$name.dng").performClick()
        compose.waitForIdle()

        assertEquals(3, model.browseSelection.state.value.ids.size)
        assertEquals(List(3) { GridMarks.CHECKED }, (0..2).map { ShadowNativeGrid.looks.getValue(it) and 0x3f })
        assertNull("a tap while selecting opens nothing", model.state.value.selected)
        compose.onNodeWithTag("browse-photo-001.dng").performClick()
        compose.waitForIdle()
        assertEquals(setOf("000", "002").map { "file:///none/Portfolio/$it.dng" }.toSet(), model.browseSelection.state.value.ids)
        compose.runOnIdle { model.browseSelection.cancel() }
    }

    @Test
    fun aPhotoTallerThanTheGridIsFoundAllTheWayDown() {
        show(folder("Portfolio", 1))
        compose.runOnIdle {
            ShadowNativeGrid.photoHeight = 3_000f
            state = state.copy(photos = photos("Portfolio", 2))
        }
        awaitCount(2)
        compose.waitForIdle()
        val photo = compose.onNodeWithTag("browse-photo-000.dng").fetchSemanticsNode()
        assertEquals(3_000f * photo.layoutInfo.density.density, photo.size.height.toFloat(), 1f)
        assertEquals(compose.runOnIdle { ShadowNativeGrid.rects[1] } * photo.layoutInfo.density.density, photo.positionInRoot.y
            - compose.onNodeWithTag("browse-grid").fetchSemanticsNode().positionInRoot.y, 1f)
    }

    @Test
    fun aPhotoThatCannotBeReadShowsItsKind() {
        show(folder("Portfolio", 1))
        compose.waitUntil(10_000) { compose.onAllNodesWithText("DNG", useUnmergedTree = true).fetchSemanticsNodes().isNotEmpty() }
    }

    @Test
    fun aPhotoIsDecodedAgainOnceItsEditIsSaved() {
        show(folder("Portfolio", 3))
        ShadowNativeGrid.reloaded.clear()
        val edited = XmpDocument(XmpDocument().withAttribute("crs:Exposure2012", "1").serialize())
        compose.runOnIdle { state = state.copy(selected = state.photos[2], document = edited, documentLoaded = true) }
        compose.waitForIdle()
        assertEquals(listOf(2), ShadowNativeGrid.reloaded)
    }

    @Test
    fun everyPhotoEditedOnOneVisitToTheEditorIsDecodedAgain() {
        show(folder("Portfolio", 3))
        compose.runOnIdle { mounted = false }
        compose.waitForIdle()
        ShadowNativeGrid.reloaded.clear()

        val (first, _, last) = state.photos
        val edits = listOf(first, last).associate { it.uri.toString() to "<saved ${it.name}>" }
        state = state.copy(selected = last, savedEdits = edits)
        compose.runOnIdle { mounted = true }
        compose.waitForIdle()
        assertEquals(setOf(0, 2), ShadowNativeGrid.reloaded.toSet())
    }

    @Test
    fun aLevelTheReaderPinchedToIsKept() {
        show(folder("Portfolio", 3))
        val preferences = RuntimeEnvironment.getApplication().getSharedPreferences("browse-grid", 0)
        assertEquals(-1f, preferences.getFloat("zoom", 0f), 0f)
        compose.runOnIdle { mounted = false; preferences.edit().putFloat("zoom", 9f).commit() }
        compose.runOnIdle { mounted = true }
        compose.waitForIdle()
        assertEquals(9f, ShadowNativeGrid.zoom, 0f)
    }
}
