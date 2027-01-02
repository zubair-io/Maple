package app.justmaple.aperture.ui

import android.content.Context
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.*
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.listSaver
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import app.justmaple.aperture.*
import app.justmaple.aperture.data.BatchPasteStatus
import app.justmaple.aperture.data.Folder
import app.justmaple.aperture.data.Photo
import app.justmaple.aperture.data.PhotoFacts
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
    var columns by rememberSaveable {
        mutableIntStateOf(gridPreferences.getInt("columns", 3).coerceIn(GRID_COLUMN_TIERS.first(), GRID_COLUMN_TIERS.last()))
    }
    var zoom by rememberSaveable { mutableFloatStateOf(gridPreferences.getFloat("zoom", BrowseGridHost.BASE_ZOOM)) }
    LaunchedEffect(columns, zoom) { gridPreferences.edit().putInt("columns", columns).putFloat("zoom", zoom).apply() }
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
        facts?.let { browseSections(visible, it, culling, arrangement, locale) }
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
                        model, visible, selected,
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
                        columns, { columns = it; zoom = BrowseGridHost.BASE_ZOOM })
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
                    else ->
                        PhotoGrid(model, state, folders, counts, sections, facts.orEmpty(), culling, selection,
                            rememberPastedRevisions(batch), columns, zoom, { zoom = it }, layout)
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
    PanoramaDialog(model.panorama)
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

private val QuerySaver =
    listSaver<BrowseQuery, String>({ listOf(it.text, it.filter.name) }, { BrowseQuery(it[0], BrowseFilter.valueOf(it[1])) })
