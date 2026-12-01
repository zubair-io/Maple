package app.justmaple.aperture.data

import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

@RunWith(RobolectricTestRunner::class)
class CacheTrimTest {
    @get:Rule val temporary = TemporaryFolder()

    private fun entry(folder: File, index: Int, bytes: Int, age: Long): File =
        File(folder, "entry-$index.jpg").apply {
            writeBytes(ByteArray(bytes))
            setLastModified(1_700_000_000_000L - age * 1000)
        }

    @Test
    fun aCacheWithinItsBudgetLosesNothing() {
        val folder = temporary.newFolder()
        val entries = (0 until 200).map { entry(folder, it, 1024, it.toLong()) }

        trimCache(folder, 10L * 1024 * 1024, emptySet())

        assertTrue(entries.all { it.isFile })
    }

    @Test
    fun overTheBudgetTheOldestEntriesGoAndKeptOnesStay() {
        val folder = temporary.newFolder()
        val entries = (0 until 20).map { entry(folder, it, 1000, it.toLong()) }
        val newest = entries.first()
        val oldest = entries.last()

        trimCache(folder, 5L * 1000, keep = setOf(oldest))

        val survivors = entries.filter { it.isFile }
        assertTrue(oldest.isFile)
        assertTrue(newest.isFile)
        assertEquals(4, survivors.size)
        assertFalse(entries[10].isFile)
    }

    @Test
    fun aFullCacheIsTrimmedToNinetyPercentInOnePass() {
        val folder = temporary.newFolder()
        val entries = (0 until 20).map { entry(folder, it, 1000, it.toLong()) }
        val limit = 1000L * 18 + 10

        trimCache(folder, limit, emptySet())

        val remaining = folder.listFiles().orEmpty().sumOf { it.length() }
        assertTrue(remaining <= limit * 9 / 10)
        assertEquals(entries.take(16), entries.filter { it.isFile })
    }

    @Test
    fun theInsertAfterATrimFitsAndTheNextTrimDeletesNothing() {
        val folder = temporary.newFolder()
        (0 until 20).forEach { entry(folder, it, 1000, it.toLong() + 1) }
        val limit = 1000L * 18 + 10
        trimCache(folder, limit, emptySet())
        val inserted = entry(folder, 99, 1000, age = 0)
        val before = folder.listFiles().orEmpty().map { it.name }.toSet()

        trimCache(folder, limit, setOf(inserted))

        assertEquals(before, folder.listFiles().orEmpty().map { it.name }.toSet())
        assertTrue(inserted.isFile)
    }

    @Test
    fun temporaryAndInFlightFilesAreNeverCountedOrDeleted() {
        val folder = temporary.newFolder()
        val partial = File(folder, "thumb-1.jpg").apply { writeBytes(ByteArray(5000)) }
        val staged = File(folder, "import-x.tmp").apply { writeBytes(ByteArray(5000)) }
        val entries = (0 until 5).map { entry(folder, it, 1000, it.toLong()) }

        trimCache(folder, 6_000, emptySet())
        assertTrue(partial.isFile && staged.isFile && entries.all { it.isFile })

        trimCache(folder, 0, emptySet())
        assertTrue(partial.isFile && staged.isFile)
        assertTrue(entries.none { it.isFile })
    }
}
