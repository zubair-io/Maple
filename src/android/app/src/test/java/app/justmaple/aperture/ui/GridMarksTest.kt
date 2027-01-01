package app.justmaple.aperture.ui

import android.net.Uri
import app.justmaple.aperture.data.NATIVE_BRIDGE
import app.justmaple.aperture.data.Photo
import app.justmaple.aperture.data.XmpDocument
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [36], instrumentedPackages = [NATIVE_BRIDGE], shadows = [ShadowNativeGrid::class])
class GridMarksTest {
    private val jpeg = Photo(Uri.parse("file:///photos/a.jpg"), "a.jpg", 1, 1, null)
    private val pair = Photo(Uri.parse("file:///photos/a.dng"), "a.dng", 1, 1, null, companion = jpeg)

    private fun corners(look: Int) = (0..3).map { look ushr (it * 6) and 0x3f }

    @Test
    fun theAmberDotMeansEditedNotPicked() {
        assertEquals(GridMarks.PLAIN, GridMarks.look(jpeg, PhotoCulling(pick = 1), null))
        assertEquals(listOf(0, 0, 0, GridMarks.EDITED), corners(GridMarks.look(jpeg, PhotoCulling(edited = true), null)))
        assertEquals(listOf("a.jpg"), describe(jpeg, PhotoCulling(pick = 1)))
        assertEquals(listOf("a.jpg", "Edited"), describe(jpeg, PhotoCulling(edited = true)))
    }

    @Test
    fun aPhotoIsEditedOnceSomethingIsWrittenForIt() {
        assertFalse(cullingOf(XmpDocument()).edited)
        assertTrue(cullingOf(XmpDocument().withAttribute("crs:Exposure2012", "0.5")).edited)
    }

    @Test
    fun aCheckedPairedRejectedPhotoShowsAllOfIt() {
        val look = GridMarks.look(pair, PhotoCulling(pick = -1, rating = 3), checked = true)

        assertEquals(listOf(GridMarks.CHECKED, GridMarks.PAIR, GridMarks.culling(-1, 3), 0), corners(look))
        assertEquals("outlined", 1, look ushr 24 and 1)
        assertEquals("opaque", 100, look ushr 25)
        assertEquals(listOf("a.dng", "RAW+JPEG", "Rejected", "3 stars"), describe(pair, PhotoCulling(-1, 3)))
        assertEquals(0, GridMarks.look(pair, PhotoCulling(), checked = false) ushr 24 and 1)
    }

    @Test
    fun everyRatingHasItsOwnMark() {
        val marks = listOf(0, -1).flatMap { pick -> (0..5).map { GridMarks.culling(pick, it) } }

        assertEquals(marks.size, marks.toSet().size)
        assertEquals(0, GridMarks.culling(1, 0))
        assertEquals(GridMarks.LAST, marks.max())
    }

    @Test
    fun everyMarkFitsItsSlotWithLargeTextOnASharpScreen() {
        ShadowNativeGrid.reset()
        GridMarks.upload(1L, RuntimeEnvironment.getApplication(), density = 4f, fontScale = 2f)

        val used = (listOf(0, -1).flatMap { pick -> (0..5).map { GridMarks.culling(pick, it) } } - 0).toSet() +
            setOf(GridMarks.CHECKED, GridMarks.UNCHECKED, GridMarks.EDITED, GridMarks.PAIR)
        assertEquals(used, ShadowNativeGrid.marks.keys)
        for ((number, size) in ShadowNativeGrid.marks)
            assertTrue("Mark $number is $size", size.first in 1..384 && size.second in 1..128)
    }
}
