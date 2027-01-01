package app.justmaple.aperture.data

import org.junit.Assert.assertEquals
import org.junit.Test

class WantedPhotosTest {
    @Test
    fun onScreenThenAPageAheadThenAPageBehindNearestFirst() =
        assertEquals(listOf(4, 5, 6, 7, 3, 2), wantedPhotos(4..5, 10))

    @Test
    fun clampsAtBothEnds() {
        assertEquals(listOf(0, 1, 2, 3), wantedPhotos(0..1, 10))
        assertEquals(listOf(9, 8), wantedPhotos(9..9, 10))
    }

    @Test
    fun anEmptyScreenWantsNothing() = assertEquals(emptyList<Int>(), wantedPhotos(IntRange.EMPTY, 10))

    @Test
    fun aScreenOfTinyPhotosDoesNotHoldThemAll() {
        val wanted = wantedPhotos(1_000..1_399, 5_000)
        assertEquals((1_000..1_179).toList(), wanted)
    }
}
