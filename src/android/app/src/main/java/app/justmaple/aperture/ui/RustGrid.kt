package app.justmaple.aperture.ui

import android.content.Context
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Rect
import android.view.SurfaceHolder
import android.view.SurfaceView
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.rememberScrollableState
import androidx.compose.foundation.gestures.scrollable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.MutableState
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Modifier
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.viewinterop.AndroidView
import app.justmaple.aperture.MapleViewModel
import app.justmaple.aperture.data.Folder
import app.justmaple.aperture.data.NativeBridge
import app.justmaple.aperture.data.Photo
import app.justmaple.aperture.data.ThumbnailTiles
import java.nio.ByteBuffer
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** Settings switch for the experimental Rust browse grid (#6599), off by default. */
internal object RustGridSetting {
    private const val KEY = "rustGrid"
    private var state: MutableState<Boolean>? = null

    private fun preferences(context: Context) =
        context.applicationContext.getSharedPreferences("browse-grid", Context.MODE_PRIVATE)

    fun state(context: Context): MutableState<Boolean> =
        state ?: mutableStateOf(preferences(context).getBoolean(KEY, false)).also { state = it }

    fun set(context: Context, enabled: Boolean) {
        preferences(context).edit().putBoolean(KEY, enabled).apply()
        state(context).value = enabled
    }
}

/** Browse's grid drawn by Rust (`maple-surfaces`) into a SurfaceView: subfolders first, then
 * photos. Compose owns scrolling and taps; Rust owns layout, which tiles to load and drawing. */
@Composable
internal fun RustPhotoGrid(
    model: MapleViewModel,
    folders: List<Folder>,
    photos: List<Photo>,
    columns: Int,
    bottomInset: Dp,
    opened: Photo?,
    pastedRevisions: Map<String, String>,
    modifier: Modifier = Modifier,
) {
    val density = LocalDensity.current.density
    val configuration = LocalConfiguration.current
    val context = LocalContext.current.applicationContext
    val host = remember(model.library.tiles) {
        RustGridHosts.host(context, model.library.tiles, configuration.screenWidthDp.toFloat(),
            configuration.screenHeightDp.toFloat())
    }
    DisposableEffect(host) { onDispose { host.park() } }
    LaunchedEffect(folders, photos) { host.setItems(folders, photos) }
    LaunchedEffect(columns) { host.setColumns(columns) }
    LaunchedEffect(bottomInset) { host.setBottomInset(bottomInset.value) }
    LaunchedEffect(opened, pastedRevisions) { host.setEdits(opened, pastedRevisions) }
    LaunchedEffect(host) {
        while (true) {
            withFrameNanos {}
            host.frame(this)
        }
    }
    val elastic = remember(host, density) { ElasticOverscroll { pull -> host.pull(-pull / density) } }
    val scrolling = rememberScrollableState { delta -> host.scrollBy(-delta / density) * -density }
    Box(modifier.onSizeChanged { host.resize(it.width / density, it.height / density, density) }) {
        AndroidView(
            factory = { context -> SurfaceView(context).apply { holder.addCallback(host) } },
            modifier = Modifier.fillMaxSize(),
        )
        Box(
            Modifier.fillMaxSize()
                .scrollable(scrolling, Orientation.Vertical, overscrollEffect = elastic)
                .pointerInput(folders, photos) {
                    detectTapGestures { offset ->
                        val id = host.click(offset.x / density, offset.y / density)
                        val folder = folders.getOrNull(id)
                        if (folder != null) model.browse(folder)
                        else photos.getOrNull(id - folders.size)?.let { model.openFromBrowse(it, photos) }
                    }
                }
                .testTag("browse-rust-grid")
                .semantics { contentDescription = "Photos" }
        )
    }
}

private const val PHOTO_GAP = 3f
private const val PHOTO_PADDING = 4f

// One grid for the app's life: a return to Browse redraws the tiles it kept instead of a black surface.
private object RustGridHosts {
    private var current: RustGridHost? = null

    fun host(context: Context, tiles: ThumbnailTiles, screenWidth: Float, screenHeight: Float): RustGridHost =
        current?.takeIf { it.tiles === tiles }
            ?: RustGridHost(context, tiles, screenWidth, screenHeight).also {
                current?.close()
                current = it
            }
}

private class RustGridHost(
    private val context: Context,
    val tiles: ThumbnailTiles,
    private val screenWidth: Float,
    private val screenHeight: Float,
) : SurfaceHolder.Callback {
    private var grid = 0L
    private var folders: List<Folder> = emptyList()
    private var photos: List<Photo> = emptyList()
    private var size = Triple(0f, 0f, 1f)
    private var columns = 3
    private var bottomInset = 0f
    private var scroll = 0f
    private var generation = 0
    private val loads = HashMap<Int, Job>()
    private var revisions: Map<String, String> = emptyMap()
    private var opened: Photo? = null
    private val stale = HashSet<Int>()

    fun setItems(nextFolders: List<Folder>, nextPhotos: List<Photo>) {
        if (nextFolders == folders && nextPhotos == photos) return
        folders = nextFolders
        photos = nextPhotos
        scroll = 0f
        reset()
    }

    /** The browse grid's fixed columns, gaps and padding. */
    fun setColumns(next: Int) {
        columns = next
        if (grid != 0L) NativeBridge.gridSetSpacing(grid, columns, PHOTO_GAP, PHOTO_PADDING, 0f)
    }

    /** Room under the floating tab bar, in dp, so the last row scrolls clear of it. */
    fun setBottomInset(next: Float) {
        bottomInset = next
        if (grid != 0L) NativeBridge.gridSetBottomInset(grid, bottomInset)
    }

    fun resize(width: Float, height: Float, density: Float) {
        size = Triple(width, height, density)
        if (grid != 0L) NativeBridge.gridResize(grid, width, height, density)
    }

    fun scrollBy(delta: Float): Float {
        if (grid == 0L) return 0f
        val before = scroll
        scroll = NativeBridge.gridSetScroll(grid, before + delta)
        return scroll - before
    }

    fun pull(travel: Float) {
        if (grid != 0L) NativeBridge.gridSetPull(grid, travel)
    }

    fun click(x: Float, y: Float): Int = if (grid == 0L) -1 else NativeBridge.gridClick(grid, x, y)

    fun frame(scope: CoroutineScope) {
        if (grid == 0L) return
        val handle = grid
        val cell = NativeBridge.gridCell(handle)
        val started = generation
        generateSequence { NativeBridge.gridNextRequest(handle).takeIf { it >= 0 } }.forEach { id ->
            val folder = folders.getOrNull(id)
            val photo = photos.getOrNull(id - folders.size)
            when {
                folder != null -> loads[id] = scope.launch { drawFolder(handle, started, id, folder, cell) }
                photo == null -> NativeBridge.gridFail(handle, id)
                else -> loads[id] = scope.launch { load(handle, started, id, photo, cell) }
            }
        }
        NativeBridge.gridRender(handle)
    }

    /**
     * The photo last opened (it may have been edited) and batch-paste revisions. Their tiles decode
     * again, past the cache, as the regular grid's do when it comes back.
     */
    fun setEdits(nextOpened: Photo?, nextRevisions: Map<String, String>) {
        val changed = nextRevisions.filter { (uri, revision) -> revisions[uri] != revision }.keys
        revisions = nextRevisions
        opened = nextOpened
        reload(changed)
    }

    private fun reload(uris: Set<String>) {
        if (uris.isEmpty() || grid == 0L) return
        photos.forEachIndexed { index, photo ->
            if (photo.uri.toString() in uris) {
                val id = folders.size + index
                loads.remove(id)?.cancel()
                stale += id
                NativeBridge.gridReload(grid, id)
            }
        }
    }

    private suspend fun drawFolder(handle: Long, started: Int, id: Int, folder: Folder, cell: Int) {
        val pixels = withContext(Dispatchers.Default) { folderTilePixels(context, folder.name, cell) }
        loads.remove(id)
        if (handle == grid && started == generation) NativeBridge.gridDeliver(handle, id, pixels)
    }

    private suspend fun load(handle: Long, started: Int, id: Int, photo: Photo, cell: Int) {
        val edited = id in stale
        val pixels = runCatching {
            withContext(Dispatchers.Default) {
                (tiles.cached(photo, null).takeIf { !edited } ?: tiles.load(photo, ThumbnailTiles.TILE_EDGE, null))
                    ?.let { centreSquare(it, cell) }
            }
        }.getOrNull()
        if (!currentCoroutineContext().isActive) return
        loads.remove(id)
        stale -= id
        if (handle != grid || started != generation) return
        if (pixels == null) NativeBridge.gridFail(handle, id) else NativeBridge.gridDeliver(handle, id, pixels)
    }

    private fun reset() {
        generation += 1
        loads.values.forEach { it.cancel() }
        loads.clear()
        if (grid == 0L) return
        NativeBridge.gridSetItems(grid, folders.size, photos.size)
        scroll = NativeBridge.gridSetScroll(grid, scroll)
    }

    override fun surfaceCreated(holder: SurfaceHolder) {
        val reattached = grid != 0L && runCatching { NativeBridge.gridAttach(grid, holder.surface) }.isSuccess
        if (!reattached) {
            close()
            grid = NativeBridge.gridOpen(GridRenderer.handle(), holder.surface, screenWidth, screenHeight)
        }
        val (width, height, density) = size
        if (width > 0f) NativeBridge.gridResize(grid, width, height, density)
        if (!reattached) {
            setColumns(columns)
            setBottomInset(bottomInset)
            reset()
        }
        if (reattached) reload(setOfNotNull(opened?.uri?.toString()))
        NativeBridge.gridRender(grid)
    }

    override fun surfaceChanged(holder: SurfaceHolder, format: Int, width: Int, height: Int) = Unit

    override fun surfaceDestroyed(holder: SurfaceHolder) = park()

    /** Off screen: loads stop and the surface goes, the tiles stay. */
    fun park() {
        pull(0f)
        generation += 1
        loads.values.forEach { it.cancel() }
        loads.clear()
        if (grid != 0L) NativeBridge.gridDetach(grid)
    }

    fun close() {
        park()
        if (grid != 0L) NativeBridge.gridClose(grid)
        grid = 0L
    }
}

// Kept for the app's life, like the editor's: making a GPU device on every return to Browse stalls the main thread.
private object GridRenderer {
    private var renderer = 0L

    fun handle(): Long {
        if (renderer == 0L) renderer = NativeBridge.createRenderer()
        return renderer
    }
}

private fun centreSquare(source: Bitmap, cell: Int): ByteBuffer {
    val software = if (source.config == Bitmap.Config.HARDWARE) source.copy(Bitmap.Config.ARGB_8888, false) else source
    val side = minOf(software.width, software.height)
    val left = (software.width - side) / 2
    val top = (software.height - side) / 2
    val tile = Bitmap.createBitmap(cell, cell, Bitmap.Config.ARGB_8888)
    Canvas(tile).drawBitmap(software, Rect(left, top, left + side, top + side), Rect(0, 0, cell, cell),
        Paint(Paint.FILTER_BITMAP_FLAG))
    val pixels = ByteBuffer.allocateDirect(cell * cell * 4)
    tile.copyPixelsToBuffer(pixels)
    tile.recycle()
    if (software !== source) software.recycle()
    pixels.rewind()
    return pixels
}
