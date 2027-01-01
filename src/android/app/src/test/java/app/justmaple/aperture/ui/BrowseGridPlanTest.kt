package app.justmaple.aperture.ui

import android.net.Uri
import app.justmaple.aperture.data.Photo
import app.justmaple.aperture.data.PhotoFacts
import java.time.LocalDate
import java.time.LocalDateTime
import java.util.Locale
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment

@RunWith(RobolectricTestRunner::class)
class BrowseGridPlanTest {
    private val photos = (1..5).map { Photo(Uri.parse("file:///photos/$it.dng"), "$it.dng", 1_000_000, 1, null) }
    private fun facts(vararg days: Int?) =
        photos.zip(days.toList()).associate { (photo, day) ->
            photo.uri.toString() to PhotoFacts(day?.let { LocalDateTime.of(2026, 3, it, 12, 0) }, "X-T5".takeIf { day == 7 }, 1.5f)
        }
    private fun sections(facts: Map<String, PhotoFacts>, arrangement: BrowseArrangement = BrowseArrangement(),
        culling: Map<String, PhotoCulling> = emptyMap(), today: LocalDate = LocalDate.of(2026, 12, 31)) =
        browseSections(photos, facts, culling, arrangement, Locale.US, today)

    @Test
    fun fullLinesFillTheWidthAndTheLastKeepsItsHeight() {
        val aspects = listOf(1.5f, 1.5f, .67f, 1.5f, 3f, 1f, 1.5f)
        val lines = justifiedLines(aspects, 1000f, 250f, 2f)

        assertEquals(aspects.indices.toList(), lines.flatMap { it.start until it.start + it.count })
        for (line in lines.dropLast(1)) {
            val wide = aspects.subList(line.start, line.start + line.count).sum() * line.height + 2f * (line.count - 1)
            assertEquals(1000f, wide, .5f)
        }
        assertTrue(lines.last().height <= 250f)
    }

    @Test
    fun aPhotoWiderThanTheScreenGetsALineOfItsOwn() =
        assertEquals(listOf(JustifiedLine(0, 1, 100f)), justifiedLines(listOf(4f), 400f, 250f, 2f))

    @Test
    fun daysNameTheirMonthCountAndPicks() {
        val marks = mapOf(photos[0].uri.toString() to PhotoCulling(1, 0))
        val days = sections(facts(8, 7, 7, 8, null), culling = marks)

        assertEquals(listOf("sat 7", "sun 8", "No date"), days.map { it.name })
        assertEquals(listOf("March · 2", "March · 2 · 1 pick", "1"), days.map { it.detail })
        assertEquals("Saturday, March 7, 2 photos", days[0].spoken)
    }

    @Test
    fun anEarlierYearIsNamed() =
        assertTrue(sections(facts(7, 7, 7, 7, 7), today = LocalDate.of(2027, 1, 1)).single().detail.startsWith("March 2026"))

    @Test
    fun newestFirstTurnsTheDaysAroundButNameSortDoesNot() {
        val known = facts(7, 8, 9, 7, 8)
        val newest = BrowseArrangement().sortedBy(BrowseSort.Captured)

        assertEquals(listOf("mon 9", "sun 8", "sat 7"), sections(known, newest).map { it.name })
        assertEquals(listOf("sat 7", "sun 8", "mon 9"), sections(known, BrowseArrangement(sort = BrowseSort.Name)).map { it.name })
    }

    @Test
    fun photosNotReadYetAreNotCalledUndated() {
        val some = facts(7, null, 7, 7, 7) - photos[4].uri.toString()

        assertEquals(listOf("sat 7", "No date", "Still reading"), sections(some).map { it.name })
    }

    @Test
    fun camerasAndNoGrouping() {
        val known = facts(7, 8, 7, 8, 8)

        assertEquals(listOf("X-T5", "Unknown camera"), sections(known, BrowseArrangement(BrowseGrouping.Camera)).map { it.name })
        assertEquals(photos, sections(known, BrowseArrangement(BrowseGrouping.Nothing)).single().photos)
    }

    private fun metrics(gutter: Float, target: Float) = BrowseMetrics(700f, 20f, gutter, target, 2f, above = 62f, beside = 84f)

    private fun BrowseGridPlan.rect(id: Int) = rects.slice(id * 4 until id * 4 + 4)

    @Test
    fun everyPhotoIsThereOnceInsideTheMarginsAndNothingOverlaps() {
        for (gutter in listOf(0f, 136f)) for (target in listOf(80f, 200f, 700f)) {
            val plan = planBrowseGrid(sections(facts(7, 7, 7, 8, 8)), emptySet(), metrics(gutter, target)) { 1.5f }

            assertEquals(photos, plan.photos)
            var bottom = 0f
            var right = 0f
            var line = -1f
            for (id in photos.indices) {
                val (x, y, width, height) = plan.rect(id)
                assertTrue("Photo $id starts left of its column", x >= 20f + gutter - .01f)
                assertTrue("Photo $id runs past the right edge", x + width <= 720.5f)
                assertEquals(1.5f, width / height, .01f)
                if (y == line) assertTrue("Photo $id covers the one before", x >= right + 1.9f)
                else assertTrue("Photo $id covers the line before", y >= bottom)
                line = y
                right = x + width
                bottom = y + height
            }
            assertEquals(maxOf(bottom, plan.headings.last().let { it.y + it.height }), plan.height, 2.1f)
        }
    }

    @Test
    fun aHeadingStandsAboveItsPhotosOnAPhoneAndBesideThemWithAGutter() {
        val days = sections(facts(7, 7, 7, 8, 8))
        val phone = planBrowseGrid(days, emptySet(), metrics(0f, 200f)) { 1.5f }
        val tablet = planBrowseGrid(days, emptySet(), metrics(136f, 200f)) { 1.5f }

        phone.headings.zip(listOf(0, 3)).forEach { (heading, first) ->
            assertFalse(heading.beside)
            assertEquals(heading.y + heading.height + 2f, phone.rect(first)[1], .01f)
        }
        tablet.headings.zip(listOf(0, 3)).forEach { (heading, first) ->
            assertTrue(heading.beside)
            assertEquals(heading.y, tablet.rect(first)[1], .01f)
        }
    }

    @Test
    fun aLineOfSmallPhotosLeavesRoomForTheHeadingBesideIt() {
        val plan = planBrowseGrid(sections(facts(7, 8, 8, 8, 8)), emptySet(), metrics(136f, 40f)) { 1.5f }

        assertTrue(plan.headings[1].y >= plan.headings[0].y + 84f)
    }

    @Test
    fun aFoldedDayKeepsOnlyItsHeading() {
        val days = sections(facts(7, 7, 7, 8, 8))
        for (gutter in listOf(0f, 136f)) {
            val plan = planBrowseGrid(days, setOf(days[0].id), metrics(gutter, 200f)) { 1f }

            assertEquals(photos.drop(3), plan.photos)
            assertEquals(listOf(true, false), plan.headings.map { it.folded })
            assertEquals(700f, plan.headings[0].width, 0f)
            assertTrue(plan.headings[1].y >= plan.headings[0].y + plan.headings[0].height)
        }
    }

    @Test
    fun noPhotosTakeNoRoom() = assertEquals(0f, planBrowseGrid(emptyList(), emptySet(), metrics(0f, 200f)) { 1f }.height, 0f)

    @Test
    fun theSummaryCountsWhatIsShown() {
        val context = RuntimeEnvironment.getApplication()
        val known = facts(7, 7, 7, 8, 8)
        fun summary(shown: List<Photo>, facts: Map<String, PhotoFacts> = known) = browseSummary(context, photos, shown, facts, 0, 0)

        assertTrue(summary(photos).startsWith("5 photos · 5.0 MB · Mar 7"))
        assertTrue(summary(photos.take(2)).startsWith("2 of 5 photos · 2.0 MB · Mar 7"))
        assertEquals("5 photos · 5.0 MB", summary(photos, facts(7, 7, 7, 8, null)))
        assertEquals("No match in 5 photos", summary(emptyList()))
        assertEquals("1 folder · 18 photos inside", browseSummary(context, emptyList(), emptyList(), known, 1, 18))
        assertEquals("2 folders", browseSummary(context, emptyList(), emptyList(), known, 2, null))
    }

    @Test
    fun eachFolderKeepsItsOwnArrangement() {
        val arrangements = BrowseArrangements(RuntimeEnvironment.getApplication())
        val chosen = BrowseArrangement(BrowseGrouping.Camera, BrowseSort.Rating, reversed = true)
        arrangements.keep(Uri.parse("file:///a"), chosen)

        assertEquals(chosen, arrangements.of(Uri.parse("file:///a")))
        assertEquals(BrowseArrangement(), arrangements.of(Uri.parse("file:///b")))
        assertTrue(BrowseArrangement(sort = BrowseSort.Rating).descending)
        assertFalse(chosen.descending)
    }
}
