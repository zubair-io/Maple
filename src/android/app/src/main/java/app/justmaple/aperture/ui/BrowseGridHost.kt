package app.justmaple.aperture.ui

import android.animation.ValueAnimator
import android.content.Context
import android.graphics.Bitmap
import android.view.SurfaceHolder
import android.view.accessibility.AccessibilityManager
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import app.justmaple.aperture.data.NativeBridge
import app.justmaple.aperture.data.Photo
import app.justmaple.aperture.data.ThumbnailTiles
import app.justmaple.aperture.data.wantedPhotos
import java.nio.ByteBuffer
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.isActive
import kotlinx.coroutines.withContext

internal data class GridSize(val width: Float, val height: Float, val density: Float, val fontScale: Float)

/** Where the reader was: [photo], or the folder's top if none was on screen, stood [offset] dp below the screen's top. */
internal data class GridPosition(val photo: String?, val offset: Float)

/** Everything the grid shows. [plan] is null until the folder's photos have been looked at. */
internal class GridContent(
    val folder: String?,
    val plan: BrowseGridPlan?,
    val looks: IntArray,
    val size: GridSize,
    val columns: Int,
    val gap: Float,
    val zoom: Float,
    /** Room above the photos for the folders. */
    val head: Float,
    /** The folders and the headings, from the top down. */
    val labels: List<GridLabel>,
    val bottomInset: Float,
    /** What was last saved for a photo; one that changes here is decoded again. */
    val revisions: Map<String, String>,
    val start: GridPosition?,
)

/** A photo on screen as the reader's touch, keyboard and screen reader find it, in dp from the content's top. */
internal data class GridNode(
    val photo: Photo, val x: Float, val y: Float, val width: Float, val height: Float, val failed: Boolean,
)

/** One grid for the app's life: a return to the folder redraws the pictures it kept. */
internal object BrowseGridHosts {
    var current: BrowseGridHost? = null
        private set

    fun host(context: Context, tiles: ThumbnailTiles, screenWidth: Float, screenHeight: Float): BrowseGridHost =
        current?.takeIf { it.tiles === tiles }
            ?: BrowseGridHost(context, tiles, screenWidth, screenHeight).also {
                current?.close()
                current = it
            }
}

/** Runs the Rust grid (`maple-surfaces`), which places nothing but the photos and draws them into a surface. */
internal class BrowseGridHost(
    private val context: Context,
    val tiles: ThumbnailTiles,
    private val screenWidth: Float,
    private val screenHeight: Float,
) : SurfaceHolder.Callback, PinchTarget {
    private var grid = 0L
    private var content: GridContent? = null
    private var plan = BrowseGridPlan.EMPTY
    private var looks = IntArray(0)
    private val revisions = HashMap<String, String>()
    private val loads = GridLoads()
    private val labels = BrowseGridLabels(context)
    private val wholes = BrowseGridWholes(tiles, ::wake)
    private val failed = HashSet<String>()
    private var zoomed = BASE_ZOOM
    private var zooming = false
    private var lastFrame = 0L
    private var wanted = IntRange.EMPTY
    private var quietFrames = 0
    private val wakes = Channel<Unit>(Channel.CONFLATED)

    /** Told of the reader's new level once the grid rests there. */
    var onZoom: (Float) -> Unit = {}
    /** Told where the reader is once the grid rests. */
    var onPosition: (GridPosition?) -> Unit = {}

    /** How far down the content is drawn, in dp. */
    var scroll by mutableFloatStateOf(0f)
        private set
    /** Whether the photos are on the plan's lines, with its headings between them. */
    var placed by mutableStateOf(true)
        private set
    var nodes by mutableStateOf(emptyList<GridNode>())
        private set

    /** Whether the photos stand still; views over them lag behind while they scroll. */
    var isStill by mutableStateOf(true)
        private set

    /** What the surface is about to show, to lie over it until its first frame is on screen. */
    var standIn by mutableStateOf<ImageBitmap?>(null)
        private set
    private var isAttached = false
    private var isDrawn = false
    private var framesOnScreen = 0

    /** Why this device can't draw photos, if it can't. */
    var failure by mutableStateOf<String?>(null)
        private set
    private var position: GridPosition? = null
    /** Where the reader comes back to, until the plan that has the photo is here. */
    private var returning: GridPosition? = null

    val photos get() = plan.photos
    val offset get() = if (grid == 0L) 0f else NativeBridge.gridScroll(grid)
    val furthest get() =
        if (grid == 0L) 0f else (NativeBridge.gridContentHeight(grid) - (content?.size?.height ?: 0f)).coerceAtLeast(0f)
    /** Photos on screen that are still without their picture. */
    val missing get() = if (grid == 0L) 0 else NativeBridge.gridMissing(grid)

    fun show(next: GridContent) {
        val before = content
        if (grid == 0L && !open()) return
        content = next
        if (next.size != before?.size) {
            NativeBridge.gridResize(grid, next.size.width, next.size.height, next.size.density)
            if (next.size.density != before?.size?.density || next.size.fontScale != before.size.fontScale)
                GridMarks.upload(grid, context, next.size.density, next.size.fontScale)
        }
        if (next.columns != before?.columns || next.gap != before.gap)
            NativeBridge.gridSetSpacing(grid, next.columns, next.gap, 0f, 0f)
        if (next.head != before?.head) NativeBridge.gridSetHead(grid, next.head)
        if (next.bottomInset != before?.bottomInset) NativeBridge.gridSetBottomInset(grid, next.bottomInset)
        val isSameFolder = before != null && before.folder == next.folder
        val planned = next.plan ?: if (isSameFolder) plan else BrowseGridPlan.EMPTY
        val isReplanned = planned !== plan || !isSameFolder
        if (!isSameFolder) returning = next.start ?: position.takeIf { plan === BrowseGridPlan.EMPTY }
        if (isReplanned) place(planned, isSameFolder)
        labels.show(grid, next.labels, next.size)
        if (next.zoom != zoomed) {
            zoomed = next.zoom
            NativeBridge.gridSetZoom(grid, zoomed)
        }
        if (next.plan != null) {
            returning?.let(::returnTo)
            returning = null
        }
        if (next.plan != null) draw(next.looks)
        revise(next.revisions)
        publish()
        if (isReplanned || next.size != before?.size || next.head != before.head) settle()
        if (!isAttached && standIn == null && (next.plan != null || plan !== BrowseGridPlan.EMPTY)) standIn = picture()
        wake()
    }

    private fun picture(): ImageBitmap? {
        labels.draw(grid)
        val size = NativeBridge.gridSize(grid)
        val (width, height) = (size ushr 32).toInt() to size.toInt()
        if (width <= 1 || height <= 1) return null
        val pixels = ByteBuffer.allocateDirect(width * height * 4)
        try {
            NativeBridge.gridDrawInto(grid, pixels)
        } catch (_: IllegalStateException) {
            return null
        }
        return Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888)
            .apply { copyPixelsFromBuffer(pixels) }.asImageBitmap()
    }

    private fun open(): Boolean {
        if (failure != null) return false
        try {
            grid = NativeBridge.gridOpen(GridRenderer.handle(), screenWidth, screenHeight)
        } catch (error: IllegalStateException) {
            failure = error.message ?: "The graphics processor can't be used."
        }
        if (grid == 0L) return false
        NativeBridge.gridSetFrameInset(grid, FRAME_INSET)
        return true
    }

    private fun place(next: BrowseGridPlan, isSameFolder: Boolean) {
        val before = plan
        plan = next
        wanted = IntRange.EMPTY
        if (isSameFolder && before.photos == next.photos) {
            NativeBridge.gridArrange(grid, next.rects, next.height, null)
            return
        }
        val old = if (isSameFolder) before.photos.withIndex().associate { it.value.key to it.index } else emptyMap()
        val previous = IntArray(next.photos.size) { old[next.photos[it].key] ?: -1 }
        val renumbered = previous.withIndex().filter { it.value >= 0 }.associate { it.value to it.index }
        loads.renumber(renumbered)
        wholes.renumber(renumbered)
        NativeBridge.gridArrange(grid, next.rects, next.height, previous)
        looks = IntArray(previous.size) { looks.getOrElse(previous[it]) { GridMarks.PLAIN } }
    }

    private fun returnTo(position: GridPosition) {
        val id = plan.photos.indexOfFirst { it.uri.toString() == position.photo }
        val top = if (position.photo == null) 0f else rect(id)?.get(1) ?: return
        NativeBridge.gridSetScroll(grid, top - position.offset)
    }

    private fun draw(next: IntArray) {
        val changed = next.indices.filter { looks.getOrNull(it) != next[it] }
        if (changed.isEmpty()) return
        NativeBridge.gridSetLooks(grid, changed.toIntArray(), IntArray(changed.size) { next[changed[it]] })
        looks = next
    }

    private fun revise(next: Map<String, String>) {
        val changed = next.filter { (uri, revision) -> revisions.put(uri, revision) != revision }.keys
        if (changed.isEmpty()) return
        plan.photos.forEachIndexed { id, photo ->
            if (photo.uri.toString() in changed) {
                loads.stop(id)
                wholes.stop(id)
                NativeBridge.gridReload(grid, id)
            }
        }
    }

    override fun pinchBegin(x: Float, y: Float): Boolean {
        if (grid == 0L) return false
        pull(0f)
        NativeBridge.gridSetCalm(grid, !ValueAnimator.areAnimatorsEnabled())
        val began = NativeBridge.gridPinchBegin(grid, x, y)
        if (began) nodes = emptyList()
        wake()
        return began
    }

    override fun pinchMove(x: Float, y: Float, scale: Float, seconds: Double) {
        if (grid == 0L) return
        NativeBridge.gridPinchMove(grid, x, y, scale, seconds)
        wake()
    }

    override fun pinchEnd(seconds: Double) {
        if (grid == 0L) return
        NativeBridge.gridPinchEnd(grid, seconds)
        wake()
    }

    fun scrollBy(delta: Float): Float {
        if (grid == 0L) return 0f
        val before = NativeBridge.gridScroll(grid)
        val after = NativeBridge.gridSetScroll(grid, before + delta)
        isStill = false
        publish()
        wake()
        return after - before
    }

    fun scrollToPhoto(id: Int): Boolean {
        val top = rect(id)?.get(1) ?: return false
        scrollBy(top - offset)
        return true
    }

    fun pull(travel: Float) {
        if (grid == 0L) return
        NativeBridge.gridSetPull(grid, travel)
        isStill = false
        publish()
        wake()
    }

    fun photoAt(x: Float, y: Float): Photo? =
        if (grid == 0L) null else plan.photos.getOrNull(NativeBridge.gridHit(grid, x, y))

    private fun rect(id: Int): FloatArray? = FloatArray(4).takeIf { id >= 0 && NativeBridge.gridRect(grid, id, it) }

    /** Runs the grid while anything in it changes, and sleeps otherwise. */
    suspend fun run(scope: CoroutineScope, nextFrame: suspend () -> Long) {
        while (true) {
            frame(scope, nextFrame())
            if (quietFrames >= QUIET_FRAMES) {
                settle()
                wakes.receive()
                quietFrames = 0
            }
        }
    }

    private fun wake() {
        quietFrames = 0
        wakes.trySend(Unit)
    }

    private fun frame(scope: CoroutineScope, now: Long) {
        quietFrames += 1
        if (grid == 0L) return
        advance(now)
        want()
        generateSequence { NativeBridge.gridNextDropped(grid).takeIf { it >= 0 } }.forEach(loads::stop)
        generateSequence { NativeBridge.gridNextRequest(grid).takeIf { it >= 0 } }.forEach { id ->
            val photo = plan.photos.getOrNull(id)
            if (photo == null) NativeBridge.gridFail(grid, id)
            else loads.start(scope, id) { load(it, photo) }
        }
        wholes.update(grid, scope, plan.photos::getOrNull) { revisions[it.uri.toString()] }
        val isDrawingLabels = labels.draw(grid)
        if (wholes.isWaiting || isDrawingLabels) quietFrames = 0
        if (NativeBridge.gridRender(grid)) isDrawn = true
        if (standIn != null && isDrawn) {
            quietFrames = 0
            framesOnScreen += 1
            if (framesOnScreen > STAND_IN_FRAMES) standIn = null
        }
        publish()
    }

    /** Moves a zoom on and reports its level once it rests. */
    private fun advance(now: Long) {
        val moving = NativeBridge.gridAdvance(grid, (now - lastFrame) / 1e9f)
        lastFrame = now
        if (moving) quietFrames = 0
        val rested = zooming && !moving
        zooming = moving
        val next = NativeBridge.gridZoom(grid)
        if (!rested || next == zoomed) return
        zoomed = next
        onZoom(next)
    }

    /** What the loads start with next, and what the memory of decoded photos holds on to. */
    private fun want() {
        val next = shown()
        if (next == wanted) return
        wanted = next
        tiles.want(wantedPhotos(next, plan.photos.size).map { plan.photos[it].uri.toString() })
    }

    private fun shown(): IntRange {
        val range = NativeBridge.gridShown(grid)
        return (range ushr 32).toInt() until range.toInt()
    }

    private suspend fun load(load: GridLoad, photo: Photo) {
        val uri = photo.uri.toString()
        val revision = revisions[uri]
        val caller = currentCoroutineContext().minusKey(Job)
        tiles.cached(photo, revision)?.let { held ->
            deliver(load, withContext(Dispatchers.Default) { runCatching { tilePixels(held) }.getOrNull() }, sharp = false)
        }
        val fresh = withContext(Dispatchers.Default) {
            runCatching {
                tiles.load(photo, ThumbnailTiles.TILE_EDGE, revision) { early ->
                    val ready = tilePixels(early)
                    withContext(caller) { deliver(load, ready, sharp = false) }
                }?.let(::tilePixels)
            }.getOrNull()
        }
        if (!currentCoroutineContext().isActive) return
        if (fresh != null) failed -= uri
        else {
            failed += uri
            NativeBridge.gridFail(grid, load.id)
        }
        deliver(load, fresh, sharp = true)
        wake()
    }

    private fun deliver(load: GridLoad, pixels: GridPixels?, sharp: Boolean) {
        if (pixels == null) return
        NativeBridge.gridDeliver(grid, load.id, pixels.width, pixels.height, pixels.rgba, sharp)
        wake()
    }

    private fun publish() {
        scroll = NativeBridge.gridVisualScroll(grid)
        placed = NativeBridge.gridIsPlaced(grid)
    }

    /** At rest, the photos on screen get what touch, keyboard and screen readers need, and the place is kept. */
    private fun settle() {
        if (grid == 0L) return
        isStill = true
        val shown = shown()
        val around = (shown.first - NODE_MARGIN).coerceAtLeast(0)..(shown.last + NODE_MARGIN).coerceAtMost(plan.photos.lastIndex)
        nodes = if (shown.isEmpty() || shown.count() > MOST_NODES && !isReadAloud()) emptyList()
            else around.mapNotNull { id ->
                val photo = plan.photos[id]
                rect(id)?.let { GridNode(photo, it[0], it[1], it[2], it[3], photo.uri.toString() in failed) }
            }
        if (returning != null) return
        val top = NativeBridge.gridScroll(grid)
        val first = if (top > 0f) shown.firstOrNull { id -> rect(id)?.let { it[1] + it[3] > top } == true } else null
        position = first?.let { GridPosition(plan.photos[it].uri.toString(), checkNotNull(rect(it))[1] - top) }
            ?: GridPosition(null, -top).takeIf { top > 0f }
        onPosition(position)
    }

    private fun isReadAloud() =
        (context.getSystemService(Context.ACCESSIBILITY_SERVICE) as AccessibilityManager).isEnabled

    override fun surfaceCreated(holder: SurfaceHolder) {
        if (grid == 0L) return
        try {
            NativeBridge.gridAttach(grid, holder.surface)
        } catch (_: IllegalStateException) {
            // The graphics driver may have gone away while Maple was in the background.
            val shown = content
            close()
            GridRenderer.renew()
            shown?.let(::show)
            if (grid == 0L) return
            NativeBridge.gridAttach(grid, holder.surface)
        }
        // Another app or computer may have edited the photos while the grid was away.
        NativeBridge.gridRecheck(grid)
        labels.draw(grid)
        isDrawn = NativeBridge.gridRender(grid)
        isAttached = true
        framesOnScreen = 0
        wake()
    }

    override fun surfaceChanged(holder: SurfaceHolder, format: Int, width: Int, height: Int) = wake()

    override fun surfaceDestroyed(holder: SurfaceHolder) = park()

    /** Off screen: loads stop and the surface goes, the pictures stay. */
    fun park() {
        loads.stopAll()
        wholes.stopAll()
        tiles.want(emptyList())
        wanted = IntRange.EMPTY
        isAttached = false
        isDrawn = false
        standIn = null
        if (grid == 0L) return
        NativeBridge.gridSetPull(grid, 0f)
        NativeBridge.gridDetach(grid)
    }

    fun close() {
        park()
        if (grid != 0L) NativeBridge.gridClose(grid)
        grid = 0L
        content = null
        plan = BrowseGridPlan.EMPTY
        looks = IntArray(0)
        labels.forget()
        zoomed = BASE_ZOOM
    }

    companion object {
        /** The level at which the photos lie on the plan's lines. */
        const val BASE_ZOOM = -1f
        private const val FRAME_INSET = 5f
        private const val QUIET_FRAMES = 6
        /** The compositor shows a finished frame a refresh or two later. */
        private const val STAND_IN_FRAMES = 3
        private const val NODE_MARGIN = 8
        private const val MOST_NODES = 120
    }
}

// Kept for the app's life, like the editor's: making a GPU device on every return to Browse stalls the main thread.
private object GridRenderer {
    private var renderer = 0L

    fun handle(): Long {
        if (renderer == 0L) renderer = NativeBridge.createRenderer()
        return renderer
    }

    fun renew() {
        if (renderer != 0L) NativeBridge.closeRenderer(renderer)
        renderer = 0L
    }
}
