package app.justmaple.aperture.ui

import android.net.Uri
import android.content.Context
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.*
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.grid.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.scale
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.withContext
import app.justmaple.aperture.*
import app.justmaple.aperture.R
import app.justmaple.aperture.data.Folder
import app.justmaple.aperture.data.Photo
import app.justmaple.aperture.data.wantedTileUris

@OptIn(ExperimentalFoundationApi::class)
@Composable
internal fun BrowseGrid(
    model: MapleViewModel,
    state: MapleState,
    photos: List<Photo>,
    folders: List<Folder>,
    folderPicker: () -> Unit,
    bottomInset: Dp = 0.dp,
) {
    val context = LocalContext.current.applicationContext
    val gridPreferences = remember(context) { context.getSharedPreferences("browse-grid", Context.MODE_PRIVATE) }
    var columns by rememberSaveable { mutableIntStateOf(gridPreferences.getInt("columns", 3).coerceIn(1, MOST_GRID_COLUMNS)) }
    LaunchedEffect(columns) { gridPreferences.edit().putInt("columns", columns).apply() }
    var filter by rememberSaveable { mutableStateOf(BrowseFilter.All) }
    var sort by rememberSaveable { mutableStateOf(BrowseSort.Name) }
    val gridState = rememberFolderGridState(state.folder?.uri)
    val directories = folders
    val culling = rememberBrowseCulling(model.browseCulling, photos, state.selected, state.document, state.documentLoaded)
    val visible = remember(photos, culling, filter, sort) {
        applyBrowseCulling(photos, culling, filter, sort)
    }
    val pinchColumns = Modifier.gridPinch(gridState, columns) { columns = it }
    val photoOrder = remember(visible) { visible.map { it.uri.toString() } }
    val photoIndex = remember(photoOrder) { photoOrder.withIndex().associate { it.value to it.index } }
    LaunchedEffect(gridState, photoOrder) {
        snapshotFlow {
            gridState.layoutInfo.visibleItemsInfo.mapNotNull { (it.key as? String)?.removePrefix("photo:") }
        }
            .distinctUntilChanged()
            .collect { onScreen -> model.library.tiles.want(wantedTileUris(onScreen, photoOrder, photoIndex)) }
    }
    DisposableEffect(model.library.tiles) {
        onDispose { model.library.tiles.want(emptyList()) }
    }
    LaunchedEffect(gridState) {
        snapshotFlow { gridState.isScrollInProgress }
            .collect { scrolling -> UiActivity.tag = if (scrolling) "grid-scroll" else "browse" }
    }
    val selection by model.browseSelection.state.collectAsState()
    val batch by model.batchSettings.state.collectAsState()
    val pastedRevisions = remember(batch.jobId, batch.completed) {
        buildMap<String, String> {
            val jobId = batch.jobId
            if (jobId != null) {
                for (entry in batch.entries) {
                    if (entry.status == app.justmaple.aperture.data.BatchPasteStatus.Applied)
                        put(entry.photo.uri.toString(), jobId)
                }
            }
        }
    }
    val cullingReady = photos.all { it.uri.toString() in culling }
    LaunchedEffect(state.folder?.uri, visible, cullingReady) {
        model.browseSelection.reconcile(state.folder?.uri?.toString(), if (cullingReady) visible else photos)
    }
    if (state.loading) {
        Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
            CircularProgressIndicator(color = MapleColors.primary)
        }
        return
    }
    Column(Modifier.fillMaxSize()) {
        Row(
            Modifier.fillMaxWidth().padding(horizontal = 16.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            if (state.folderTrail.size > 1)
                MuiIconButton("Parent folder", Icons.Outlined.ArrowBack) {
                    model.browse(state.folderTrail[state.folderTrail.lastIndex - 1])
                }
            val count =
                listOfNotNull(
                        "${directories.size} ${if (directories.size == 1) "folder" else "folders"}"
                            .takeIf { directories.isNotEmpty() },
                        "${visible.size} ${if (visible.size == 1) "photo" else "photos"}",
                    )
                    .joinToString(" · ")
            Text(
                count,
                Modifier.weight(1f),
                color = MapleColors.muted,
                fontFamily = FolderFont,
                fontSize = 14.sp,
            )
            if (!selection.active && visible.isNotEmpty()) {
                TextButton(onClick = { model.browseSelection.selectAll(emptyList()) },
                    modifier = Modifier.testTag("browse-selection-enter")) { Text("Select") }
            }
            MuiIconButton("Larger thumbnails", Icons.Outlined.Add, enabled = columns > 1) {
                columns--
            }
            MuiIconButton("Smaller thumbnails", Icons.Outlined.Remove, enabled = columns < 7) {
                columns++
            }
        }
        BrowseFilterBar(filter, { filter = it }, sort, { sort = it })
        BrowseSelectionControls(model, state, visible)
        if (photos.isEmpty() && directories.isEmpty()) {
            if (state.sourcesPending) return@Column
            MuiEmptyState(
                if (state.folder == null) "Your library, in Maple" else "No photos here",
                "Open a folder of photos to browse, rate, and develop.",
                "Open folder",
                folderPicker,
            )
            return@Column
        }
        if (RustGridSetting.state(context).value) {
            RustPhotoGrid(model, directories, visible, columns, { columns = it }, bottomInset, state.selected, pastedRevisions,
                Modifier.weight(1f).fillMaxWidth())
            return@Column
        }
        BoxWithConstraints(Modifier.weight(1f)) {
            // Fixed 180×64 Maple folder tiles wrap independently of photo sizing.
            val folderColumns = ((maxWidth - 4.dp) / 184.dp).toInt().coerceAtLeast(1)
            val rows = directories.chunked(folderColumns)
            LazyVerticalGrid(
                GridCells.Fixed(columns),
                Modifier.fillMaxSize().testTag("browse-grid").then(pinchColumns),
                state = gridState,
                contentPadding = PaddingValues(start = 4.dp, top = 4.dp, end = 4.dp, bottom = 4.dp + bottomInset),
                horizontalArrangement = Arrangement.spacedBy(3.dp),
                verticalArrangement = Arrangement.spacedBy(3.dp),
            ) {
                itemsIndexed(
                    rows,
                    key = { _, row -> "folders:${row.first().uri}" },
                    span = { _, _ -> GridItemSpan(maxLineSpan) },
                ) { index, row ->
                    Row(
                        Modifier.fillMaxWidth()
                            .padding(bottom = if (index == rows.lastIndex) 12.dp else 1.dp),
                        horizontalArrangement = Arrangement.spacedBy(4.dp),
                    ) {
                        row.forEach { folder -> FolderTile(folder) { model.browse(folder) } }
                    }
                }
                items(visible, key = { "photo:${it.uri}" }) { photo ->
                    val marks = culling[photo.uri.toString()] ?: PhotoCulling()
                    val checked = photo.uri.toString() in selection.ids
                    val editorRevision = state.document.original.takeIf { photo == state.selected }
                    val batchRevision = pastedRevisions[photo.uri.toString()]
                    val thumbnailRevision = remember(editorRevision, batchRevision) {
                        if (batchRevision == null) editorRevision else "$batchRevision:${editorRevision.orEmpty()}"
                    }
                    Box(
                        Modifier.aspectRatio(1f)
                            .combinedClickable(
                                onClick = {
                                    if (selection.active) model.browseSelection.toggle(photo)
                                    else model.openFromBrowse(photo, visible)
                                },
                                onLongClickLabel = "Select ${photo.name}",
                                onLongClick = { model.browseSelection.toggle(photo) },
                            )
                            .testTag("browse-photo-${photo.name}")
                            .semantics {
                                contentDescription = photo.name
                                if (selection.active) {
                                    selected = checked
                                    role = Role.Checkbox
                                    toggleableState = if (checked) androidx.compose.ui.state.ToggleableState.On else androidx.compose.ui.state.ToggleableState.Off
                                }
                            }
                    ) {
                        PhotoThumbnail(
                            photo,
                            model.library,
                            Modifier.fillMaxSize(),
                            revision = thumbnailRevision,
                            pick = marks.pick,
                            rating = marks.rating,
                        )
                        if (selection.active) {
                            if (checked) Box(Modifier.fillMaxSize().border(3.dp, MapleColors.primary))
                            Checkbox(checked, onCheckedChange = null,
                                modifier = Modifier.align(Alignment.TopEnd))
                        }
                    }
                }
            }
        }
    }
}

@Composable
internal fun rememberFolderGridState(folder: Uri?): LazyGridState =
    rememberSaveable(folder, saver = LazyGridState.Saver) { LazyGridState() }

@Composable
private fun FolderTile(folder: Folder, onClick: () -> Unit) {
    val interaction = remember { MutableInteractionSource() }
    val pressed by interaction.collectIsPressedAsState()
    val scale by animateFloatAsState(if (pressed) .97f else 1f, tween(120))
    Row(
        Modifier.width(180.dp)
            .height(64.dp)
            .scale(scale)
            .clip(RoundedCornerShape(4.dp))
            .background(if (pressed) MapleColors.raised else MapleColors.surface)
            .clickable(
                interactionSource = interaction,
                indication = null,
                role = Role.Button,
                onClick = onClick,
            )
            .semantics { contentDescription = "Folder ${folder.name}" }
            .testTag("folder-tile:${folder.uri}")
            .padding(horizontal = 14.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Icon(
            painterResource(R.drawable.nav_folder),
            null,
            Modifier.size(24.dp),
            tint = MapleColors.primary,
        )
        Text(
            folder.name,
            fontFamily = FolderFont,
            fontSize = 14.sp,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}
