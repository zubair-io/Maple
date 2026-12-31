package app.justmaple.aperture.data

import java.io.File
import kotlinx.coroutines.runBlocking
import org.junit.Assert.*
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment

@RunWith(RobolectricTestRunner::class)
class PhotoMoveTest {
    @get:Rule val temporary = TemporaryFolder()
    private val library = PhotoLibrary(RuntimeEnvironment.getApplication())
    private val edits = XmpDocument().withAttribute("crs:Exposure2012", "0.5").serialize()

    @Before
    fun setUp() {
        CountingTree.resetFlags()
        CountingTree.supportsMove = true
        CountingTree.directory = temporary.root
        Robolectric.setupContentProvider(CountingTree::class.java, CountingTree.AUTHORITY)
        temporary.newFolder("Trip")
        library.stackRawJpeg = true
    }

    private fun put(path: String, text: String = path) = File(temporary.root, path).apply { parentFile!!.mkdirs(); writeText(text) }

    private fun listing() = runBlocking { library.list(CountingTree.folder) }

    private fun move(name: String, selected: List<Photo> = emptyList()) = runBlocking {
        val here = listing()
        library.move(here.photos.single { it.name == name }, selected, here.folders.single { it.name == "Trip" }.uri)
    }

    private fun files() =
        temporary.root.walk().filter { it.isFile }.associate { it.relativeTo(temporary.root).path to it.readText() }

    private fun assertRefused(message: String, action: () -> Unit) {
        val before = files()
        val failure = assertThrows(Exception::class.java) { action() }
        assertTrue("${failure.message}", failure.message!!.contains(message))
        assertEquals(before, files())
    }

    @Test
    fun aPairMovesWithItsEditsAndItsOldPreviewsGo() {
        put("a.cr3"); put("a.jpg"); put("a.xmp", edits); put("b.jpg")
        put(".maple/thumbs/a.cr3.avif"); put(".maple/thumbs/b.jpg.avif")
        put("Trip/.maple/previews/a.cr3.avif", "left by an earlier a.cr3")

        assertEquals(2, move("a.cr3").size)

        assertEquals(
            mapOf(
                "b.jpg" to "b.jpg", ".maple/thumbs/b.jpg.avif" to ".maple/thumbs/b.jpg.avif",
                "Trip/a.cr3" to "a.cr3", "Trip/a.jpg" to "a.jpg", "Trip/a.xmp" to edits,
            ),
            files(),
        )
    }

    @Test
    fun nothingInTheOtherFolderIsReplacedOrGivenAnotherPhotosEdits() {
        put("a.jpg"); put("b.jpg"); put("c.jpg"); put("c.xmp", edits)
        put("Trip/A.JPG"); put("Trip/b.xmp", edits); put("Trip/c.png")
        assertRefused("already has A.JPG") { move("a.jpg") }
        assertRefused("b.xmp") { move("b.jpg") }
        assertRefused("c.png") { move("c.jpg") }
    }

    @Test
    fun aMoveThatFailsHalfwayPutsEverythingBack() {
        put("a.cr3"); put("a.jpg"); put("a.xmp", edits)
        CountingTree.failMovesOf = "a.jpg"
        assertRefused("a.jpg could not be moved") { move("a.cr3") }
        CountingTree.failMovesOf = null
        CountingTree.supportsMove = false
        assertRefused("can't move files") { move("a.cr3") }
    }

    @Test
    fun photosThatShareTheirEditsMoveTogetherOrNotAtAll() {
        library.stackRawJpeg = false
        put("a.cr3"); put("a.jpg"); put("a.xmp", edits)
        assertRefused("a.jpg has the same edits") { move("a.cr3") }
        assertEquals(2, move("a.cr3", listing().photos).size)
        assertEquals(setOf("Trip/a.cr3", "Trip/a.jpg", "Trip/a.xmp"), files().keys)
    }
}
