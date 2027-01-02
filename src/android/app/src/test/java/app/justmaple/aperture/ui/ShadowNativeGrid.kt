package app.justmaple.aperture.ui

import android.graphics.Bitmap
import android.view.Surface
import app.justmaple.aperture.data.NativeBridge
import java.nio.ByteBuffer
import org.robolectric.annotation.Implementation
import org.robolectric.annotation.Implements
import org.robolectric.annotation.Resetter

/**
 * The Rust grid as far as the folder screen needs it: photos lie on their rects, twice as far down when zoomed, and
 * scroll; nothing is drawn.
 */
@Implements(NativeBridge::class)
class ShadowNativeGrid {
    @Implementation fun createRenderer() = 1L

    @Implementation fun gridOpen(renderer: Long, screenWidth: Float, screenHeight: Float): Long {
        reset()
        return 1L
    }

    @Implementation fun gridAttach(grid: Long, surface: Surface) {
        check(!isLost) { "The graphics driver went away." }
    }

    @Implementation fun gridResize(grid: Long, width: Float, height: Float, density: Float) {
        Companion.height = height
        clamp()
    }

    @Implementation fun gridArrange(grid: Long, next: FloatArray, height: Float, previous: IntArray?): Boolean {
        val shown = first()
        val offset = shown?.let { top(it) - scroll }
        rects = next
        tall = height
        arrivals += previous?.toList()
        if (previous != null) requested = previous.indices.filter { previous[it] >= 0 && previous[it] in requested }.toSet()
        val kept = if (previous == null) shown else previous.indexOfFirst { shown != null && it == shown }.takeIf { it >= 0 }
        if (previous != null && previous.all { it < 0 }) scroll = 0f
        else if (kept != null && offset != null && scroll > 0f) scroll = top(kept) - offset
        clamp()
        return true
    }

    @Implementation fun gridSetHead(grid: Long, next: Float) { head = next }
    @Implementation fun gridSetBottomInset(grid: Long, next: Float) { inset = next }
    @Implementation fun gridContentHeight(grid: Long) = content()
    @Implementation fun gridScroll(grid: Long) = scroll
    @Implementation fun gridVisualScroll(grid: Long) = scroll
    @Implementation fun gridIsPlaced(grid: Long) = isPlaced
    @Implementation fun gridZoom(grid: Long) = zoom
    @Implementation fun gridSetZoom(grid: Long, next: Float) { zoom = next }

    @Implementation fun gridSetScroll(grid: Long, next: Float): Float {
        scroll = next
        clamp()
        return scroll
    }

    @Implementation fun gridHit(grid: Long, x: Float, y: Float): Int =
        photos().firstOrNull { id ->
            x in rects[id * 4]..rects[id * 4] + rects[id * 4 + 2] && y + scroll in top(id)..top(id) + rects[id * 4 + 3]
        } ?: -1

    @Implementation fun gridRect(grid: Long, id: Int, rect: FloatArray): Boolean {
        if (id !in photos()) return false
        rects.copyInto(rect, 0, id * 4, id * 4 + 4)
        rect[3] = photoHeight ?: rect[3]
        rect[1] = top(id)
        return true
    }

    @Implementation fun gridShown(grid: Long): Long {
        val first = first() ?: return 0L
        val last = photos().last { top(it) < scroll + height }
        return first.toLong() shl 32 or (last + 1L)
    }

    @Implementation fun gridSetLooks(grid: Long, ids: IntArray, next: IntArray) {
        ids.zip(next.toList()).forEach { (id, look) -> looks[id] = look }
    }

    @Implementation fun gridSetMark(grid: Long, number: Int, width: Int, height: Int, pixels: ByteBuffer): Boolean {
        marks[number] = width to height
        return true
    }

    @Implementation fun gridSetLabels(grid: Long, keys: LongArray, rects: FloatArray): Boolean {
        labels = keys.toList()
        labelTops = keys.indices.map { rects[it * 4 + 1] }
        return true
    }

    @Implementation fun gridNextLabel(grid: Long, onScreen: Boolean): Int =
        labels.indices.firstOrNull { at -> labels[at] !in labelPictures && labelTops[at] < scroll + height * if (onScreen) 1f else 1.5f } ?: -1

    @Implementation fun gridSetLabel(grid: Long, id: Int, width: Int, height: Int, pixels: ByteBuffer): Boolean {
        val picture = Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888)
        pixels.rewind()
        picture.copyPixelsFromBuffer(pixels)
        labelPictures[labels[id]] = picture
        return true
    }

    @Implementation fun gridNextRequest(grid: Long): Int {
        val id = photos().firstOrNull { it !in requested && top(it) < scroll + height } ?: return -1
        requested = requested + id
        asked += id
        return id
    }

    @Implementation fun gridNextDropped(grid: Long) = -1
    @Implementation fun gridNextWholeRequest(grid: Long): Int = wholeRequests.removeFirstOrNull() ?: -1
    @Implementation fun gridNextWholeDropped(grid: Long) = -1
    @Implementation fun gridWholeSide(grid: Long) = 2048
    @Implementation fun gridWaitWhole(grid: Long, id: Int) = Unit
    @Implementation fun gridSetAspect(grid: Long, id: Int, aspect: Float) { aspects[id] = aspect }

    @Implementation fun gridDeliverWhole(
        grid: Long, id: Int, width: Int, height: Int, pixels: ByteBuffer, sharp: Boolean): Boolean {
        wholes[id] = width to height
        return true
    }

    @Implementation fun gridReload(grid: Long, id: Int) {
        reloaded += id
        requested = requested - id
    }

    @Implementation fun gridRecheck(grid: Long) { requested = emptySet() }

    @Implementation fun gridRender(grid: Long) = true
    @Implementation fun gridSize(grid: Long) = 3L shl 32 or 2L

    @Implementation fun gridDrawInto(grid: Long, pixels: ByteBuffer) {
        check(pixels.capacity() == 3 * 2 * 4)
        pictures += 1
    }

    companion object {
        /** How often the grid was drawn into memory. */
        var pictures = 0
        /** Attaching fails until the grid is opened anew. */
        var isLost = false
        var isPlaced = true
        var rects = FloatArray(0)
        var scroll = 0f
        var zoom = -1f
        /** How tall a photo is once it is wider than the plan has it. */
        var photoHeight: Float? = null
        private var head = 0f
        private var inset = 0f
        private var tall = 0f
        private var height = 0f
        private var requested = emptySet<Int>()
        var labels = emptyList<Long>()
        private var labelTops = emptyList<Float>()
        val labelPictures = HashMap<Long, Bitmap>()
        val arrivals = mutableListOf<List<Int>?>()
        val looks = HashMap<Int, Int>()
        val marks = HashMap<Int, Pair<Int, Int>>()
        val reloaded = mutableListOf<Int>()
        val asked = mutableListOf<Int>()
        val wholeRequests = ArrayDeque<Int>()
        val wholes = HashMap<Int, Pair<Int, Int>>()
        val aspects = HashMap<Int, Float>()

        private fun photos() = 0 until rects.size / 4
        private fun stretch() = if (zoom < 0f) 1f else 2f
        private fun top(id: Int) = head + rects[id * 4 + 1] * stretch()
        private fun content() = head + tall * stretch() + inset
        private fun first() = photos().firstOrNull { top(it) + rects[it * 4 + 3] > scroll }
        private fun clamp() { scroll = scroll.coerceIn(0f, (content() - height).coerceAtLeast(0f)) }

        @JvmStatic
        @Resetter
        fun reset() {
            isLost = false
            pictures = 0
            isPlaced = true
            rects = FloatArray(0)
            scroll = 0f
            zoom = -1f
            photoHeight = null
            head = 0f
            inset = 0f
            tall = 0f
            height = 0f
            requested = emptySet()
            listOf(arrivals, reloaded, asked, wholeRequests).forEach { it.clear() }
            labels = emptyList()
            labelTops = emptyList()
            listOf(looks, marks, labelPictures, wholes, aspects).forEach { it.clear() }
        }
    }
}
