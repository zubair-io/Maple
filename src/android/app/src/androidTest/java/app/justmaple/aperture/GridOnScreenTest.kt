package app.justmaple.aperture

import android.app.UiAutomation
import android.graphics.PointF
import kotlin.math.abs
import org.junit.Assert.*
import org.junit.Test

/** The photo grid in the running app, judged by what is on the screen. */
class GridOnScreenTest {
    @Test fun aPhoneShowsEveryPhotoOnTheWayBackFromOne() = comeBackFromPhotos(phone = true)

    @Test fun aTabletShowsEveryPhotoOnTheWayBackFromOne() = comeBackFromPhotos(phone = false)

    @Test fun aPhoneKeepsItsPlaceWhenItTurns() = turnAtEveryZoom(phone = true)

    @Test fun aTabletKeepsItsPlaceWhenItTurns() = turnAtEveryZoom(phone = false)

    private fun comeBackFromPhotos(phone: Boolean) = GridScreen.onFolder(phone, PHOTOS) {
        captureScreen("09-grid")
        scrollTo(SCROLLED)
        val print = 48 until gridTop()
        val middles = middles()
        assertTrue("Several photos are on screen", middles.size >= 3)
        for (round in 0 until RETURNS) {
            val before = picture()
            press(middles.values.elementAt(round % middles.size))
            waitUntil("the photo opens") {
                onApp { _, model -> model.state.value.run { mode == PhotoMode.Preview && !loading } }
            }
            Thread.sleep(700)
            when (round) {
                1 -> onApp { _, model -> model.attribute("xmp:Rating", "4.0") }
                2 -> onApp { _, model -> model.openAdjacent(1) }
            }
            if (round in 1..2) Thread.sleep(700)
            onApp { activity, _ -> activity.onBackPressedDispatcher.onBackPressed() }
            val frames = List(FRAMES) { picture() }.dropWhile { before.sharedPrint(it, print) < .8f }
            assertTrue("The grid comes back in return $round", frames.isNotEmpty())
            frames.forEachIndexed { index, frame ->
                val lost = middles.filterValues { !before.isNear(frame, it.x.toInt(), it.y.toInt(), TOLERANCE) }.keys
                if (lost.isNotEmpty()) captureScreen("return-$round-after-$index")
                assertEquals("Photos missing in frame $index of return $round", emptySet<String>(), lost)
            }
            frames.forEach { it.recycle() }
            before.recycle()
            waitForPhotos()
        }
        selectByTapping(middles)
        press(middles.values.first(), HOLD)
        press(middles.values.elementAt(1))
        waitUntil("two photos are selected") { onApp { _, model -> model.browseSelection.state.value.ids.size == 2 } }
        captureScreen("10-grid-selecting")
    }

    private fun GridScreen.selectByTapping(photos: Map<String, PointF>) {
        fun checked() = onApp { _, model -> model.browseSelection.state.value.ids.size }
        pressButton("Select")
        waitUntil("selecting starts") { onApp { _, model -> model.browseSelection.state.value.active } }
        photos.values.forEachIndexed { index, photo ->
            press(photo)
            waitUntil("tap $index checks its photo") { checked() == index + 1 }
        }
        press(photos.values.first())
        waitUntil("a second tap unchecks it") { checked() == photos.size - 1 }
        assertEquals("No tap opened a photo", PhotoMode.Browse, onApp { _, model -> model.state.value.mode })
        pressButton("Stop selecting")
        waitUntil("selecting stops") { onApp { _, model -> !model.browseSelection.state.value.active } }
    }

    private fun turnAtEveryZoom(phone: Boolean) = GridScreen.onFolder(phone, PHOTOS) {
        scrollTo(SCROLLED)
        turnAndBack("as the folder opens")
        captureScreen("11-grid-turned-back")
        val (width, height) = gridSize()
        var widest = widestPhoto()
        for (step in 1..MOST_SPREADS) {
            spread(PointF(width / 2f, gridTop() + height / 2f), width * .1f, width * .3f)
            Thread.sleep(1_200)
            waitForPhotos()
            val next = widestPhoto()
            turnAndBack("after $step pinches")
            if (next <= widest && step > 1) break
            widest = next
        }
        captureScreen("12-grid-largest")
    }

    private fun GridScreen.turnAndBack(level: String) {
        val start = photos()
        turn(UiAutomation.ROTATION_FREEZE_90)
        assertTrue("$level: ${start.keys}, turned: ${photos().keys}", start.keys.first() in photos())
        turn(UiAutomation.ROTATION_FREEZE_0)
        val back = photos()
        assertEquals("$level: turned back", start.keys, back.keys)
        val moved = start.maxOf { (name, place) -> back.getValue(name).let { maxOf(abs(it.x - place.x), abs(it.y - place.y)) } }
        assertTrue("$level: turned back, the photos lie $moved pixels off", moved <= 2f)
    }

    private companion object {
        const val PHOTOS = 54
        const val SCROLLED = 14
        const val RETURNS = 6
        const val FRAMES = 14
        const val TOLERANCE = 36
        const val HOLD = 900L
        const val MOST_SPREADS = 6
    }
}
