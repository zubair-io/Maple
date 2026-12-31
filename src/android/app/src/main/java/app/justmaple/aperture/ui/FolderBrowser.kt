package app.justmaple.aperture.ui

import android.content.Context
import android.net.Uri
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyGridState
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.listSaver
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import app.justmaple.aperture.*
import app.justmaple.aperture.data.BatchPasteStatus
import app.justmaple.aperture.data.Folder
import app.justmaple.aperture.data.Photo
import app.justmaple.aperture.data.PhotoFacts
import app.justmaple.aperture.data.wantedTileUris
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.launch

/** The folder screen: its head, then its folders and its photos, grouped and at their own shapes. */
@Composable
internal fun BrowseGrid(
    model: MapleViewModel,
    state: MapleState,
    photos: List<Photo>,
    folders: List<Folder>,
    folderPicker: () -> Unit,
    onSettings: () -> Unit = {},
) {
    val context = LocalContext.current.applicationContext
    val gridPreferences = remember(context) { context.getSharedPreferences("browse-grid", Context.MODE_PRIVATE) }
    var columns by rememberSaveable { mutableIntStateOf(gridPreferences.getInt("columns", 3).coerceIn(1, MOST_GRID_COLUMNS)) }
    LaunchedEffect(columns) { gridPreferences.edit().putInt("columns", columns).apply() }
    var query by rememberSaveable(state.folder?.uri, stateSaver = QuerySaver) { mutableStateOf(BrowseQuery()) }
    val arrangements = remember(context) { BrowseArrangements(context) }
    var arrangement by remember(state.folder?.uri) { mutableStateOf(arrangements.of(state.folder?.uri)) }
    val marksWritten by model.browseSelection.marksWritten.collectAsState()
    val culling = rememberBrowseCulling(
        model.browseCulling, photos, state.selected, state.document, state.documentLoaded, marksWritten)
    val facts by rememberPhotoFacts(model, photos)
    val visible = remember(photos, culling, facts, query, arrangement) {
        val named = if (query.text.isBlank()) photos else photos.filter { it.name.contains(query.text.trim(), ignoreCase = true) }
        applyBrowseCulling(named, culling, query.filter, arrangement.sort, facts.orEmpty(), arrangement.descending)
    }
    val locale = LocalConfiguration.current.locales[0]
    val sections = remember(visible, culling, facts, arrangement, locale) {
        facts?.let { browseSections(visible, it, culling, arrangement, locale) }.orEmpty()
    }
    val counts = rememberFolderCounts(model.library, folders)
    val selection by model.browseSelection.state.collectAsState()
    val writing by model.browseSelection.writing.collectAsState()
    val batch by model.batchSettings.state.collectAsState()
    val cullingReady = photos.all { it.uri.toString() in culling }
    LaunchedEffect(state.folder?.uri, visible, cullingReady) {
        model.browseSelection.reconcile(state.folder?.uri?.toString(), if (cullingReady) visible else photos)
    }
    val selected = visible.filter { it.uri.toString() in selection.ids }
    val review = remember(model) { PasteReview(model) }
    val scope = rememberCoroutineScope()
    val move = rememberMoveSelection(model, selected, state.folder?.uri)
    BackHandler(selection.active) { model.browseSelection.cancel() }

    BoxWithConstraints(Modifier.fillMaxSize()) {
        val layout = BrowseLayout(maxWidth, short = maxHeight < 480.dp)
        Column(Modifier.fillMaxSize()) {
            BrowseHead(
                state.folder?.name ?: "Photos",
                if (state.loading || state.folder == null && photos.isEmpty()) ""
                else browseSummary(context, photos, visible, facts.orEmpty(), folders.size,
                    counts.values.sum().takeIf { counts.size == folders.size }),
                layout,
                query,
                { query = it },
                filters = photos.isNotEmpty(),
                selecting = selection.active,
                onSelecting = { if (selection.active) model.browseSelection.cancel() else model.browseSelection.selectAll(emptyList()) }
                    .takeIf { selection.active || photos.isNotEmpty() },
            ) { close ->
                if (selection.active)
                    SelectionMenuRows(
                        model, visible, selected.isNotEmpty(),
                        busy = writing,
                        canPaste = selected.isNotEmpty() && !writing && state.copiedSettings != null && !review.preparing &&
                            !batch.running && batch.pending == 0 && batch.failed == 0,
                        onPaste = { scope.launch { review.prepare(selected) } },
                        onMove = move,
                        close,
                    )
                BrowseMenuRow("Add a folder…", "browse-add-folder") { close(); folderPicker() }
                BrowseMenuDivider()
                if (photos.isNotEmpty()) {
                    BrowseArrangementRows(arrangement, { arrangement = it; arrangements.keep(state.folder?.uri, it) },
                        columns, { columns = it })
                    BrowseMenuDivider()
                }
                BrowseMenuRow("Settings", "browse-settings") { close(); onSettings() }
            }
            Box(Modifier.weight(1f).fillMaxWidth()) {
                when {
                    state.loading ->
                        CircularProgressIndicator(Modifier.align(Alignment.Center), color = MapleColors.primary)
                    photos.isEmpty() && folders.isEmpty() ->
                        if (!state.sourcesPending) BrowseEmptyState(state.folder, folderPicker)
                    RustGridSetting.state(context).value ->
                        RustPhotoGrid(model, folders, visible, columns, { columns = it }, if (selection.active) 88.dp else 0.dp, state.selected,
                            rememberPastedRevisions(batch), Modifier.fillMaxSize())
                    else ->
                        PhotoGrid(model, state, folders, counts, sections, facts.orEmpty(), culling, selection,
                            rememberPastedRevisions(batch), columns, { columns = it }, layout)
                }
                Column(Modifier.align(Alignment.BottomCenter).padding(horizontal = 12.dp, vertical = 12.dp),
                    horizontalAlignment = Alignment.CenterHorizontally) {
                    BatchPasteProgress(model)
                    SelectionExportProgress(model)
                    if (selection.active) SelectionBar(model, selected, layout.wide, busy = batch.running || writing, onMove = move)
                }
            }
        }
    }
    PasteReviewDialog(review, state.copiedSettings, model)
}

@Composable
private fun BrowseEmptyState(folder: Folder?, folderPicker: () -> Unit) =
    MuiEmptyState(
        if (folder == null) "Your library, in Maple" else "No photos here",
        "Open a folder of photos to browse, rate, and develop.",
        "Open folder",
        folderPicker,
    )

/** Null until the first photos have been looked at, so a folder doesn't open in one shape and jump to another. */
@Composable
private fun rememberPhotoFacts(model: MapleViewModel, photos: List<Photo>): State<Map<String, PhotoFacts>?> {
    val reader = model.library.facts
    val facts = remember(photos) { mutableStateOf(reader.known(photos).takeIf { it.isNotEmpty() || photos.isEmpty() }) }
    LaunchedEffect(photos) { reader.read(photos).collect { if (it != facts.value) facts.value = it } }
    return facts
}

@Composable
private fun rememberPastedRevisions(batch: app.justmaple.aperture.data.BatchPasteState): Map<String, String> =
    remember(batch.jobId, batch.completed) {
        val job = batch.jobId ?: return@remember emptyMap()
        batch.entries.filter { it.status == BatchPasteStatus.Applied }.associate { it.photo.uri.toString() to job }
    }

@Composable
private fun PhotoGrid(
    model: MapleViewModel,
    state: MapleState,
    folders: List<Folder>,
    counts: Map<String, Int>,
    sections: List<BrowseSection>,
    facts: Map<String, PhotoFacts>,
    culling: Map<String, PhotoCulling>,
    selection: BrowseSelectionState,
    pastedRevisions: Map<String, String>,
    columns: Int,
    onColumns: (Int) -> Unit,
    layout: BrowseLayout,
) = BoxWithConstraints(Modifier.fillMaxSize()) {
    val density = LocalDensity.current
    val gridState = rememberFolderGridState(state.folder?.uri)
    var folded by rememberSaveable(state.folder?.uri, stateSaver = FoldedSaver) { mutableStateOf(emptySet<String>()) }
    val width = layout.width - layout.margin * 2
    val tallest = maxHeight * .8f
    val rows = remember(folders, width) { folders.chunked(folderColumns(width)) }
    val cellsAt = { count: Int ->
        val gutter = if (sections.any { it.name.isNotEmpty() }) layout.gutter else 0.dp
        val target = (width - gutter) / count
        val metrics = BrowseMetrics(width.value, gutter.value, (if (count > 1) minOf(target, tallest) else target).value, layout.gap.value)
        browseCells(rows, sections, folded, metrics) { photo ->
            (facts[photo.uri.toString()]?.aspect ?: 1f).coerceIn(.2f, 8f)
        }
    }
    val cells = remember(rows, sections, folded, facts, columns, width, tallest, layout.gap) { cellsAt(columns) }
    val order = remember(sections) { sections.flatMap { it.photos } }
    WantTiles(model, gridState, order)
    val pinch =
        Modifier.gridPinch(gridState, columns, onColumns, layout.margin, 0.dp) { count, key ->
            val next = cellsAt(count)
            val index = next.indexOfFirst { it.key == key }
            (next.getOrNull(index) as? BrowseCell.Tile)?.let { PinchPlace(index, with(density) { it.height.dp.toPx() }) }
        }
    val keyboard = WindowInsets.ime.asPaddingValues().calculateBottomPadding()
    LazyVerticalGrid(
        GridCells.Fixed(LINE_CELLS),
        Modifier.fillMaxSize().testTag("browse-grid").then(pinch),
        state = gridState,
        contentPadding = PaddingValues(layout.margin, 0.dp, layout.margin, keyboard + if (selection.active) 96.dp else 24.dp),
        verticalArrangement = Arrangement.spacedBy(layout.gap),
    ) {
        items(cells, { it.key }, { GridItemSpan(it.span) }, { it::class }) { cell ->
            when (cell) {
                is BrowseCell.Folders ->
                    Row(Modifier.padding(bottom = 8.dp - layout.gap), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        val across = folderColumns(width)
                        repeat(across) { index ->
                            val folder = cell.row.getOrNull(index)
                            val room = if (layout.wide) Modifier.width(180.dp) else Modifier.weight(1f)
                            if (folder == null) Spacer(room)
                            else FolderTile(folder, counts[folder.uri.toString()], room) { model.browse(folder) }
                        }
                    }
                is BrowseCell.Space -> Spacer(Modifier.height((cell.height.dp - layout.gap).coerceAtLeast(0.dp)))
                is BrowseCell.Heading -> {
                    val id = cell.section.id
                    BrowseSectionHeading(cell.section, layout.gutter > 0.dp, id in folded) {
                        folded = if (id in folded) folded - id else folded + id
                    }
                }
                is BrowseCell.Tile -> {
                    val photo = cell.photo
                    val uri = photo.uri.toString()
                    val edited = state.document.original.takeIf { photo.uri == state.selected?.uri }
                    val pasted = pastedRevisions[uri]
                    BrowsePhotoCell(
                        photo,
                        model.library,
                        culling[uri] ?: PhotoCulling(),
                        remember(edited, pasted) { if (pasted == null) edited else "$pasted:${edited.orEmpty()}" },
                        (uri in selection.ids).takeIf { selection.active },
                        onClick = {
                            if (selection.active) model.browseSelection.toggle(photo) else model.openFromBrowse(photo, order)
                        },
                        onLongClick = { model.browseSelection.toggle(photo) },
                        Modifier.padding(end = cell.gap.dp).height(cell.height.dp).fillMaxWidth(),
                    )
                }
            }
        }
    }
}

/** Loads the tiles in view and just past it, and drops what has scrolled away. */
@Composable
private fun WantTiles(model: MapleViewModel, gridState: LazyGridState, order: List<Photo>) {
    val uris = remember(order) { order.map { it.uri.toString() } }
    val index = remember(uris) { uris.withIndex().associate { it.value to it.index } }
    LaunchedEffect(gridState, uris) {
        snapshotFlow {
            gridState.layoutInfo.visibleItemsInfo.mapNotNull { item ->
                (item.key as? String)?.takeIf { it.startsWith("photo:") }?.removePrefix("photo:")
            }
        }
            .distinctUntilChanged()
            .collect { onScreen -> model.library.tiles.want(wantedTileUris(onScreen, uris, index)) }
    }
    DisposableEffect(model.library.tiles) { onDispose { model.library.tiles.want(emptyList()) } }
    LaunchedEffect(gridState) {
        snapshotFlow { gridState.isScrollInProgress }
            .collect { scrolling -> UiActivity.tag = if (scrolling) "grid-scroll" else "browse" }
    }
}

/** 180 dp folder tiles, but always at least two across. */
private fun folderColumns(width: Dp) = ((width + 8.dp) / 188.dp).toInt().coerceAtLeast(2)

private val QuerySaver =
    listSaver<BrowseQuery, String>({ listOf(it.text, it.filter.name) }, { BrowseQuery(it[0], BrowseFilter.valueOf(it[1])) })

private val FoldedSaver = listSaver<Set<String>, String>({ it.toList() }, { it.toSet() })

@Composable
internal fun rememberFolderGridState(folder: Uri?): LazyGridState =
    rememberSaveable(folder, saver = LazyGridState.Saver) { LazyGridState() }
