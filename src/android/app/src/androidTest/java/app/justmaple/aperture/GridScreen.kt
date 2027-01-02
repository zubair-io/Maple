package app.justmaple.aperture

import android.app.UiAutomation
import android.content.Context
import android.graphics.Bitmap
import android.graphics.Color
import android.graphics.PointF
import android.graphics.Rect
import android.os.ParcelFileDescriptor
import android.os.SystemClock
import android.view.InputDevice
import android.view.MotionEvent
import android.view.SurfaceView
import android.view.View
import android.view.ViewGroup
import android.view.accessibility.AccessibilityNodeInfo
import androidx.lifecycle.ViewModelProvider
import androidx.test.core.app.ActivityScenario
import androidx.test.platform.app.InstrumentationRegistry
import app.justmaple.aperture.ui.BrowseGridHosts
import app.justmaple.aperture.ui.GridNode
import kotlin.math.abs

/** The running app as a person meets it: real touches, real frames, and what the screen shows. */
internal class GridScreen(private val scenario: ActivityScenario<MainActivity>) {
    private val instrumentation = InstrumentationRegistry.getInstrumentation()
    private val automation = instrumentation.uiAutomation

    fun <T> onApp(read: (MainActivity, MapleViewModel) -> T): T {
        var result: Result<T>? = null
        scenario.onActivity { activity ->
            result = runCatching { read(activity, ViewModelProvider(activity)[MapleViewModel::class.java]) }
        }
        return checkNotNull(result).getOrThrow()
    }

    fun waitUntil(what: String, limit: Long = 60_000, done: () -> Boolean) {
        val end = SystemClock.uptimeMillis() + limit
        while (!done()) {
            check(SystemClock.uptimeMillis() < end) { "Timed out: $what" }
            Thread.sleep(50)
        }
    }

    fun waitForPhotos() = waitUntil("every photo on screen has its picture") {
        onApp { _, model ->
            // The grid outlives its screen, so until the folder's own photos are in it, it is still the last folder's.
            BrowseGridHosts.current?.takeIf { it.photos.toSet() == model.state.value.photos.toSet() }
                ?.run { isStill && missing == 0 && nodes.isNotEmpty() && standIn == null } == true
        }
    }

    fun scrollTo(photo: Int) {
        onApp { _, _ -> checkNotNull(BrowseGridHosts.current).scrollToPhoto(photo) }
        Thread.sleep(500)
        waitForPhotos()
    }

    /** The photos on screen and where each has its middle, in pixels of the whole screen. */
    fun photos(): Map<String, PointF> = onApp { activity, _ ->
        val host = checkNotNull(BrowseGridHosts.current)
        val surface = surface(activity)
        val density = activity.resources.displayMetrics.density
        val origin = IntArray(2).also(surface::getLocationOnScreen)
        fun GridNode.top() = (y - host.scroll) * density
        host.nodes.filter { it.top() + it.height * density > 0 && it.top() < surface.height }.associate {
            it.photo.name to PointF(origin[0] + (it.x + it.width / 2) * density, origin[1] + it.top() + it.height * density / 2)
        }
    }

    /** Only the photos whose middle is on screen, clear of the grid's edges. */
    fun middles(): Map<String, PointF> {
        val (top, bottom) = onApp { activity, _ ->
            val surface = surface(activity)
            val origin = IntArray(2).also(surface::getLocationOnScreen)
            origin[1] + EDGE to origin[1] + surface.height - EDGE
        }
        return photos().filterValues { it.y > top && it.y < bottom }
    }

    fun widestPhoto(): Float = onApp { _, _ -> checkNotNull(BrowseGridHosts.current).nodes.maxOf { it.width } }

    fun gridSize(): Pair<Int, Int> = onApp { activity, _ -> surface(activity).run { width to height } }

    fun gridTop(): Int = onApp { activity, _ -> IntArray(2).also(surface(activity)::getLocationOnScreen)[1] }

    private fun surface(activity: MainActivity) = checkNotNull(find(activity.window.decorView)) { "No grid on screen" }

    private fun find(view: View): SurfaceView? = when (view) {
        is SurfaceView -> view
        is ViewGroup -> (0 until view.childCount).firstNotNullOfOrNull { find(view.getChildAt(it)) }
        else -> null
    }

    fun picture(): Bitmap = checkNotNull(automation.takeScreenshot()).let { shot ->
        shot.copy(Bitmap.Config.ARGB_8888, false).also { shot.recycle() }
    }

    fun press(at: PointF, millis: Long = 50) {
        val down = SystemClock.uptimeMillis()
        touch(MotionEvent.ACTION_DOWN, down, at)
        Thread.sleep(millis)
        touch(MotionEvent.ACTION_UP, down, at)
    }

    fun pressButton(name: String) {
        waitUntil("a button named $name") { button(name) != null }
        val place = Rect().also(checkNotNull(button(name))::getBoundsInScreen)
        press(PointF(place.exactCenterX(), place.exactCenterY()))
    }

    /** Compose answers no search by text, so this looks through the screen. */
    private fun button(name: String): AccessibilityNodeInfo? {
        fun find(node: AccessibilityNodeInfo): AccessibilityNodeInfo? =
            if (node.contentDescription?.toString() == name) node
            else (0 until node.childCount).firstNotNullOfOrNull { node.getChild(it)?.let(::find) }
        return automation.rootInActiveWindow?.let(::find)
    }

    /** Two fingers move apart around [center], from [from] to [to] pixels away from it. */
    fun spread(center: PointF, from: Float, to: Float) {
        val down = SystemClock.uptimeMillis()
        fun fingers(away: Float) = arrayOf(PointF(center.x - away, center.y), PointF(center.x + away, center.y))
        val second = MotionEvent.ACTION_POINTER_DOWN or (1 shl MotionEvent.ACTION_POINTER_INDEX_SHIFT)
        touch(MotionEvent.ACTION_DOWN, down, fingers(from)[0])
        touch(second, down, *fingers(from))
        for (step in 1..SPREAD_STEPS) {
            Thread.sleep(16)
            touch(MotionEvent.ACTION_MOVE, down, *fingers(from + (to - from) * step / SPREAD_STEPS))
        }
        touch(MotionEvent.ACTION_POINTER_UP or (1 shl MotionEvent.ACTION_POINTER_INDEX_SHIFT), down, *fingers(to))
        touch(MotionEvent.ACTION_UP, down, fingers(to)[0])
    }

    private fun touch(action: Int, down: Long, vararg fingers: PointF) {
        val properties = Array(fingers.size) { finger ->
            MotionEvent.PointerProperties().apply { id = finger; toolType = MotionEvent.TOOL_TYPE_FINGER }
        }
        val places = Array(fingers.size) { finger ->
            MotionEvent.PointerCoords().apply { x = fingers[finger].x; y = fingers[finger].y; pressure = 1f; size = 1f }
        }
        val event = MotionEvent.obtain(down, SystemClock.uptimeMillis(), action, fingers.size, properties, places,
            0, 0, 1f, 1f, 0, 0, InputDevice.SOURCE_TOUCHSCREEN, 0)
        check(automation.injectInputEvent(event, true)) { "The touch did not reach the app" }
        event.recycle()
    }

    fun turn(rotation: Int) {
        val (width, height) = gridSize()
        check(automation.setRotation(rotation))
        waitUntil("the screen turns") {
            runCatching { gridSize() }.getOrNull()?.let { (w, h) -> (w > h) != (width > height) } == true
        }
        Thread.sleep(1_000)
        waitForPhotos()
    }

    companion object {
        private const val EDGE = 24
        private const val SPREAD_STEPS = 12

        /** The app opens at the zoom it was left at, so every test starts and ends at the first one. */
        private fun forgetZoom() {
            val context = InstrumentationRegistry.getInstrumentation().targetContext
            check(context.getSharedPreferences("browse-grid", Context.MODE_PRIVATE).edit().clear().commit())
        }

        fun shell(command: String) {
            val output = InstrumentationRegistry.getInstrumentation().uiAutomation.executeShellCommand(command)
            ParcelFileDescriptor.AutoCloseInputStream(output).use { it.readBytes() }
        }

        /** Runs [use] in the app on a folder of [count] photos, on this tablet or on a phone's screen. */
        fun onFolder(phone: Boolean, count: Int, use: GridScreen.() -> Unit) {
            val automation = InstrumentationRegistry.getInstrumentation().uiAutomation
            forgetZoom()
            // Without a touch yet, Android gives a photo the keyboard's focus and scrolls to it.
            InstrumentationRegistry.getInstrumentation().setInTouchMode(true)
            try {
                if (phone) {
                    shell("wm size 824x1784")
                    shell("wm density 320")
                    Thread.sleep(2_000)
                }
                GridFolder(count).use { photos ->
                    ActivityScenario.launch(MainActivity::class.java).use { scenario ->
                        val screen = GridScreen(scenario)
                        screen.onApp { _, model -> model.browse(photos.folder) }
                        screen.waitUntil("the folder opens") {
                            screen.onApp { _, model -> !model.state.value.loading && model.state.value.photos.size == count }
                        }
                        screen.waitForPhotos()
                        screen.use()
                    }
                }
            } finally {
                forgetZoom()
                automation.setRotation(UiAutomation.ROTATION_FREEZE_0)
                if (phone) {
                    shell("wm size reset")
                    shell("wm density reset")
                    Thread.sleep(2_000)
                }
            }
        }
    }
}

internal fun Bitmap.isNear(other: Bitmap, x: Int, y: Int, tolerance: Int): Boolean {
    val (one, two) = getPixel(x, y) to other.getPixel(x, y)
    return listOf<(Int) -> Int>(Color::red, Color::green, Color::blue).all { abs(it(one) - it(two)) <= tolerance }
}

/** How much of the light print in [rows] of either picture is light in both. */
internal fun Bitmap.sharedPrint(other: Bitmap, rows: IntRange): Float {
    fun Bitmap.print() = IntArray(width * rows.count()).also { getPixels(it, 0, width, 0, rows.first, width, rows.count()) }
        .map { Color.luminance(it) > .3f }
    val pairs = print().zip(other.print())
    check(pairs.any { it.first }) { "Nothing is printed above the grid" }
    return pairs.count { it.first && it.second } / pairs.count { it.first || it.second }.toFloat()
}
