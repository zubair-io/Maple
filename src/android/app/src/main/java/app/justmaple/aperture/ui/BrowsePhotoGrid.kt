package app.justmaple.aperture.ui

import android.view.SurfaceView
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.ScrollableState
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.gestures.rememberScrollableState
import androidx.compose.foundation.gestures.scrollable
import androidx.compose.foundation.layout.*
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.listSaver
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.*
import androidx.compose.ui.state.ToggleableState
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import app.justmaple.aperture.MapleState
import app.justmaple.aperture.MapleViewModel
import app.justmaple.aperture.data.Folder
import app.justmaple.aperture.data.Photo
import app.justmaple.aperture.data.PhotoFacts
import kotlin.math.roundToInt

/**
 * The folder screen's grid: its folders, then its photos under their headings. The Rust grid draws them
 * all into a surface; what touch and a screen reader find lies over it, unseen, and scrolls with it. [sections] is
 * null until the folder's photos have been looked at.
 */
@Composable
internal fun PhotoGrid(
    model: MapleViewModel,
    state: MapleState,
    folders: List<Folder>,
    counts: Map<String, Int>,
    sections: List<BrowseSection>?,
    facts: Map<String, PhotoFacts>,
    culling: Map<String, PhotoCulling>,
    selection: BrowseSelectionState,
    pastedRevisions: Map<String, String>,
    columns: Int,
    zoom: Float,
    onZoom: (Float) -> Unit,
    layout: BrowseLayout,
) = BoxWithConstraints(Modifier.fillMaxSize()) {
    val density = LocalDensity.current
    val host = rememberGridHost(model)
    val folder = state.folder?.uri
    var folded by rememberSaveable(folder, stateSaver = FoldedSaver) { mutableStateOf(emptySet<String>()) }
    var position by rememberSaveable(folder, stateSaver = PositionSaver) { mutableStateOf<GridPosition?>(null) }
    val width = layout.width - layout.margin * 2
    val gutter = if (sections.orEmpty().any { it.name.isNotEmpty() }) layout.gutter else 0.dp
    val target = ((width - gutter) / columns).let { if (columns > 1) minOf(it, maxHeight * .8f) else it }
    val metrics = with(density) {
        BrowseMetrics(width.value, layout.margin.value, gutter.value, target.value, layout.gap.value,
            above = HEADING_ABOVE.toDp().value + 28f, beside = HEADING_BESIDE.toDp().value + 4f)
    }
    val plan = remember(sections, folded, facts, metrics) {
        sections?.let { planBrowseGrid(it, folded, metrics) { photo ->
            (facts[photo.uri.toString()]?.aspect ?: 1f).coerceIn(.2f, 8f)
        } }
    }
    val looks = remember(plan, culling, selection) {
        IntArray(plan?.photos.orEmpty().size) { id ->
            val photo = checkNotNull(plan).photos[id]
            val uri = photo.uri.toString()
            GridMarks.look(photo, culling[uri] ?: PhotoCulling(), (uri in selection.ids).takeIf { selection.active })
        }
    }
    val revisions = remember(pastedRevisions, state.savedEdits, state.document.original, state.selected?.uri) {
        val opened = state.selected?.uri?.toString()
        val edits = state.savedEdits + listOfNotNull(opened?.let { uri -> state.document.original?.let { uri to it } })
        edits + pastedRevisions.mapValues { (uri, pasted) -> listOfNotNull(pasted, edits[uri]).joinToString(":") }
    }
    val across = folderColumns(width)
    val room = if (layout.wide) 180f else ((width.value - 8f * (across - 1)) / across).coerceAtMost(180f)
    val step = if (layout.wide) 188f else (width.value + 8f) / across
    val tiles = remember(folders, counts, across, room, step, layout.margin) {
        folders.mapIndexed { index, folder ->
            val face = GridLabelFace.FolderTile(folder.name, photoCount(folder, counts))
            GridLabel(face, layout.margin.value + index % across * step, index / across * FOLDER_ROW, room, FOLDER_TILE)
        }
    }
    val head = (folders.size + across - 1) / across * FOLDER_ROW
    val labels = remember(tiles, plan, head, layout.roomy) {
        tiles + plan?.headings.orEmpty().map { heading ->
            val face = GridLabelFace.Heading(
                heading.section.name, heading.section.detail, heading.beside, slim = !layout.roomy, heading.folded)
            GridLabel(face, layout.margin.value, head + heading.y, heading.width.coerceAtMost(HEADING_WIDTH), heading.height)
        }
    }
    val keyboard = WindowInsets.ime.asPaddingValues().calculateBottomPadding()
    val content = GridContent(
        folder?.toString(), plan, looks, GridSize(maxWidth.value, maxHeight.value, density.density, density.fontScale),
        columns, layout.gap.value, zoom, head, labels,
        bottomInset = (keyboard + if (selection.active) 96.dp else 24.dp).value, revisions, position,
    )
    SideEffect {
        host.onZoom = onZoom
        host.onPosition = { position = it }
        host.show(content)
    }
    LaunchedEffect(host) { host.run(this) { withFrameNanos { it } } }

    val tall = maxHeight.value
    val toggle: (Photo) -> Unit = { model.browseSelection.toggle(it) }
    val open: (Photo) -> Unit = { photo ->
        if (selection.active) toggle(photo) else model.openFromBrowse(photo, host.photos)
    }
    AndroidView({ SurfaceView(it).apply { holder.addCallback(host) } }, Modifier.fillMaxSize())
    Spacer(Modifier.fillMaxSize().drawBehind { host.standIn?.let { drawImage(it) } })
    GridTouch(host, open, toggle) {
        FolderTiles(folders, counts, tiles, host, tall, model::browse)
        Headings(plan?.headings.orEmpty(), host, head, tall, layout) { id ->
            folded = if (id in folded) folded - id else folded + id
        }
        for (node in host.nodes) key(node.photo.key) {
            val uri = node.photo.uri.toString()
            PhotoNode(node, host.isStill, culling[uri] ?: PhotoCulling(), (uri in selection.ids).takeIf { selection.active },
                { open(node.photo) }, { toggle(node.photo) })
        }
    }
    host.failure?.let { Text("Maple can't show photos here. $it", Modifier.align(Alignment.Center), MapleColors.muted) }
}

@Composable
private fun rememberGridHost(model: MapleViewModel): BrowseGridHost {
    val context = LocalContext.current.applicationContext
    val screen = LocalConfiguration.current
    val host = remember(model.library.tiles) {
        BrowseGridHosts.host(context, model.library.tiles, screen.screenWidthDp.toFloat(), screen.screenHeightDp.toFloat())
    }
    DisposableEffect(host) { onDispose { host.park() } }
    return host
}

/** One finger scrolls and taps, two zoom; [content] scrolls with the photos. */
@Composable
private fun GridTouch(
    host: BrowseGridHost, onOpen: (Photo) -> Unit, onSelect: (Photo) -> Unit, content: @Composable BoxScope.() -> Unit,
) {
    val density = LocalDensity.current.density
    val haptic = LocalHapticFeedback.current
    val elastic = remember(host, density) { ElasticOverscroll { pull -> host.pull(-pull / density) } }
    val scrolling = rememberScrollableState { delta -> host.scrollBy(-delta / density) * -density }
    TagScrolling(scrolling)
    val tapped by rememberUpdatedState(onOpen)
    val held by rememberUpdatedState(onSelect)
    Box(
        Modifier.fillMaxSize()
            .clipToBounds()
            .gridPinch(host, density)
            .scrollable(scrolling, Orientation.Vertical, overscrollEffect = elastic)
            .pointerInput(host, density) {
                detectTapGestures(
                    onLongPress = { at ->
                        host.photoAt(at.x / density, at.y / density)?.let {
                            haptic.performHapticFeedback(HapticFeedbackType.LongPress)
                            held(it)
                        }
                    },
                    onTap = { at -> host.photoAt(at.x / density, at.y / density)?.let(tapped) },
                )
            }
            .testTag("browse-grid")
            .semantics {
                contentDescription = "Photos"
                verticalScrollAxisRange = ScrollAxisRange({ host.scroll }, { host.furthest })
                scrollToIndex(action = host::scrollToPhoto)
            },
    ) {
        Box(Modifier.fillMaxSize().offset { IntOffset(0, -(host.scroll * density).roundToInt()) }, content = content)
    }
}

@Composable
private fun TagScrolling(scrolling: ScrollableState) =
    LaunchedEffect(scrolling) {
        snapshotFlow { scrolling.isScrollInProgress }.collect { UiActivity.tag = if (it) "grid-scroll" else "browse" }
    }

/** Which of [count] things stacked down the grid are on screen or near it. */
@Composable
private fun rememberNear(host: BrowseGridHost, height: Float, key: Any, count: Int, top: (Int) -> Float, tall: Float): IntRange {
    val near by remember(host, height, key) {
        derivedStateOf {
            val from = host.scroll - height / 2
            val to = host.scroll + height * 1.5f
            val first = (0..<count).firstOrNull { top(it) + tall >= from } ?: count
            val last = (first..<count).lastOrNull { top(it) <= to } ?: (first - 1)
            first..last
        }
    }
    return near
}

private fun photoCount(folder: Folder, counts: Map<String, Int>) =
    counts[folder.uri.toString()]?.let { plural(it, "photo") }.orEmpty()

@Composable
private fun FolderTiles(
    folders: List<Folder>, counts: Map<String, Int>, tiles: List<GridLabel>, host: BrowseGridHost, height: Float,
    onFolder: (Folder) -> Unit,
) {
    for (index in rememberNear(host, height, tiles, tiles.size, { tiles[it].y }, FOLDER_TILE)) {
        val (folder, tile) = folders[index] to tiles[index]
        key(folder.uri) {
            val place = Modifier.offset(tile.x.dp, tile.y.dp).size(tile.width.dp, tile.height.dp)
            FolderTile(folder, photoCount(folder, counts), place) { onFolder(folder) }
        }
    }
}

/** The headings stand between the plan's lines, so they can't be pressed while a zoom has the photos elsewhere. */
@Composable
private fun Headings(
    headings: List<GridHeading>, host: BrowseGridHost, head: Float, height: Float, layout: BrowseLayout,
    onFold: (String) -> Unit,
) {
    if (!host.placed) return
    val tallest = headings.maxOfOrNull { it.height } ?: 0f
    for (index in rememberNear(host, height, headings to head, headings.size, { head + headings[it].y }, tallest)) {
        val heading = headings[index]
        key(heading.section.id) {
            val place = Modifier.offset(layout.margin, (head + heading.y).dp).size(heading.width.dp, heading.height.dp)
            BrowseSectionHeading(heading.section, heading.folded, place) { onFold(heading.section.id) }
        }
    }
}

/** One photo as touch, keyboard and screen reader find it, over its picture. [checked] is null unless selecting. */
@Composable
private fun PhotoNode(
    node: GridNode, isStill: Boolean, marks: PhotoCulling, checked: Boolean?, onClick: () -> Unit, onLongClick: () -> Unit,
) {
    val photo = node.photo
    Box(
        Modifier.offset(node.x.dp, node.y.dp)
            .wrapContentSize(Alignment.TopStart, unbounded = true)
            .size(node.width.dp, node.height.dp)
            .combinedClickable(onClick = onClick, onLongClickLabel = "Select ${photo.name}", onLongClick = onLongClick)
            .testTag("browse-photo-${photo.name}")
            .semantics {
                set(SemanticsProperties.ContentDescription, describe(photo, marks))
                if (checked != null) {
                    selected = checked
                    role = Role.Checkbox
                    toggleableState = if (checked) ToggleableState.On else ToggleableState.Off
                }
            },
        contentAlignment = Alignment.Center,
    ) {
        if (node.failed && isStill) Text(photo.extension.uppercase(), color = MapleColors.muted, fontSize = 10.sp)
    }
}

internal fun describe(photo: Photo, marks: PhotoCulling): List<String> = listOfNotNull(
    photo.name,
    "RAW+JPEG".takeIf { photo.companion != null },
    "Rejected".takeIf { marks.pick == -1 },
    plural(marks.rating, "star").takeIf { marks.rating > 0 },
    "Edited".takeIf { marks.edited },
)

/** 180 dp folder tiles, but always at least two across. */
private fun folderColumns(width: Dp) = ((width + 8.dp) / 188.dp).toInt().coerceAtLeast(2)

/** A row of folder tiles and the room under it, in dp. */
private const val FOLDER_ROW = 72f
private const val FOLDER_TILE = 64f
/** The most of a heading's line that its words take. */
private const val HEADING_WIDTH = 480f
private val HEADING_ABOVE = 34.sp
private val HEADING_BESIDE = (44 + 2 * 18).sp

private val FoldedSaver = listSaver<Set<String>, String>({ it.toList() }, { it.toSet() })

private val PositionSaver = listSaver<GridPosition?, Any?>(
    { it?.let { at -> listOf(at.photo, at.offset) }.orEmpty() },
    { saved -> if (saved.isEmpty()) null else GridPosition(saved[0] as String?, saved[1] as Float) },
)
