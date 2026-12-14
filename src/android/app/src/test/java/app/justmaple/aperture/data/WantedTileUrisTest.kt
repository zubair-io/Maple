package app.justmaple.aperture.data

import org.junit.Assert.assertEquals
import org.junit.Test

class WantedTileUrisTest {
    private val ordered = (0 until 10).map { "p$it" }
    private val index = ordered.withIndex().associate { it.value to it.index }

    @Test
    fun onScreenThenAPageAheadThenAPageBehindNearestFirst() {
        assertEquals(
            listOf("p4", "p5", "p6", "p7", "p3", "p2"),
            wantedTileUris(listOf("p5", "p4"), ordered, index),
        )
    }

    @Test
    fun clampsAtBothEnds() {
        assertEquals(listOf("p0", "p1", "p2", "p3"), wantedTileUris(listOf("p0", "p1"), ordered, index))
        assertEquals(listOf("p9", "p8"), wantedTileUris(listOf("p9"), ordered, index))
    }

    @Test
    fun ignoresKeysThatAreNotPhotos() {
        assertEquals(emptyList<String>(), wantedTileUris(listOf("folders:x"), ordered, index))
    }
}
