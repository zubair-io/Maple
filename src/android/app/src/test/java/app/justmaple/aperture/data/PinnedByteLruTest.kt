package app.justmaple.aperture.data

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Test

class PinnedByteLruTest {
    private fun lru(maxBytes: Long) = PinnedByteLru<String, Int, String>(maxBytes, { it }, { it.substringBefore('#') })

    @Test
    fun evictsLeastRecentlyUsedByBytes() {
        val cache = lru(300)
        cache.put("a", 100)
        cache.put("b", 100)
        cache.put("c", 100)
        cache["a"]
        cache.put("d", 100)

        assertNull(cache["b"])
        assertNotNull(cache["a"])
        assertEquals(300, cache.bytes)
    }

    @Test
    fun pinnedEntriesAreNeverEvicted() {
        val cache = lru(200)
        cache.put("onscreen#512", 100)
        cache.setPinned(setOf("onscreen"))
        cache.put("b", 100)
        cache.put("c", 100)

        assertNotNull(cache["onscreen#512"])
        assertNull(cache["b"])
    }

    @Test
    fun staysOverBudgetRatherThanBlankTheScreenAndRecoversWhenPinsMove() {
        val cache = lru(150)
        cache.setPinned(setOf("a", "b"))
        cache.put("a", 100)
        cache.put("b", 100)
        assertEquals(200, cache.bytes)

        cache.setPinned(setOf("b"))

        assertNull(cache["a"])
        assertEquals(100, cache.bytes)
    }

    @Test
    fun trimKeepsOnlyPinnedEntries() {
        val cache = lru(1_000)
        cache.put("a", 10)
        cache.put("b", 10)
        cache.setPinned(setOf("b"))

        cache.trimUnpinned()

        assertNull(cache["a"])
        assertNotNull(cache["b"])
        assertEquals(10, cache.bytes)
    }

    @Test
    fun replacingAndRemovingKeepTheByteCountExact() {
        val cache = lru(1_000)
        cache.put("a#1", 10)
        cache.put("a#1", 40)
        cache.put("a#2", 5)
        cache.put("b", 7)
        assertEquals(52, cache.bytes)

        cache.removeWhere { it.startsWith("a#") }

        assertEquals(7, cache.bytes)
    }
}
