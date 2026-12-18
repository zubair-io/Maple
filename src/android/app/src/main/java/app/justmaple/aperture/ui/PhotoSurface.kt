package app.justmaple.aperture.ui

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.ChevronLeft
import androidx.compose.material.icons.outlined.ChevronRight
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.justmaple.aperture.*
import app.justmaple.aperture.generated.AdjustmentFields
import kotlinx.coroutines.delay

/** Floating chrome shares one bounded canvas; reflow never recreates the editor model. */
@Composable
fun PhotoSurface(
    model: MapleViewModel,
    state: MapleState,
    tablet: Boolean,
    showInspector: Boolean,
    onInfo: () -> Unit,
    onExport: () -> Unit,
    posture: FoldablePosture = rememberFoldablePosture(),
    onExportSidecar: () -> Unit = {},
) {
    var group by rememberSaveable { mutableStateOf(EditorGroup.Light) }
    var subTool by rememberSaveable { mutableStateOf("basic") }
    var armed by rememberSaveable { mutableStateOf("exposure") }
    var more by rememberSaveable { mutableStateOf(false) }
    var adjustments by rememberSaveable { mutableStateOf(true) }
    var histogram by remember { mutableStateOf<Result<RgbHistogram>?>(null) }
    var hud by remember { mutableStateOf(false) }
    val zoomState = rememberCanvasZoomState()
    val editing = state.mode == PhotoMode.Edit
    val cropActive = editing && group == EditorGroup.Detail && subTool == "crop"
    val canvasTool = canvasToolFor(editing, group, subTool, raw = state.values["_raw"] == 1f)
    val field = if (cropActive) null else AdjustmentFields.byName[armed]?.takeIf(state::supportsField)
    val value = field?.let { state.values[it.name] ?: it.initial } ?: 0f
    if (state.selected == null) return
    LaunchedEffect(editing) { UiActivity.tag = if (editing) "editor" else "preview" }
    VisibleGroupKeys(group.takeIf { editing })
    val selectGroup: (EditorGroup) -> Unit = {
        group = it
        subTool = subToolsFor(it, raw = state.values["_raw"] == 1f).first().id
        armed = it.tools.first().field
    }
    val toggleAdjustments: () -> Unit = {
        if (!showInspector) {
            onInfo()
            adjustments = true
        } else adjustments = !adjustments
    }
    LaunchedEffect(field?.name, value) {
        hud = false
        if (field != null && !state.loading && state.values.isNotEmpty()) {
            hud = true
            delay(1_000)
            hud = false
        }
    }
    when (posture.kind) {
        PostureKind.BookVerticalSplit ->
            BookSplitPhotoSurface(
                model = model,
                state = state,
                posture = posture,
                zoomState = zoomState,
                group = group,
                subTool = subTool,
                onSubTool = { subTool = it },
                selectGroup = selectGroup,
                armedField = field,
                armedValue = value,
                hud = hud,
                histogram = histogram,
                onHistogram = { histogram = it },
                adjustments = adjustments,
                showInspector = showInspector,
                onToggleAdjustments = toggleAdjustments,
                onInfo = onInfo,
                onExport = onExport,
                onExportSidecar = onExportSidecar,
            )
        PostureKind.TabletopHorizontalSplit ->
            TabletopSplitPhotoSurface(
                model = model,
                state = state,
                posture = posture,
                zoomState = zoomState,
                group = group,
                subTool = subTool,
                onSubTool = { subTool = it },
                armed = armed,
                selectGroup = selectGroup,
                onSelectArmed = { armed = it },
                onMore = { more = true },
                armedField = field,
                armedValue = value,
                hud = hud,
                histogram = histogram,
                onHistogram = { histogram = it },
                adjustments = adjustments,
                showInspector = showInspector,
                onToggleAdjustments = toggleAdjustments,
                onInfo = onInfo,
                onExport = onExport,
                onExportSidecar = onExportSidecar,
            )
        PostureKind.Normal ->
            BoxWithConstraints(Modifier.fillMaxSize().background(MapleColors.canvas)) {
                // A phone turned sideways takes the tablet layout, with the editor panel at the side, when
                // the panel still leaves the photo a usable width.
                val wide = tablet || posture.isWideLayout
                val regular = (wide && maxWidth >= 600.dp) || (maxWidth > maxHeight && maxWidth >= SIDEWAYS_MIN_WIDTH)
                val dockMaxHeight = (maxHeight - 84.dp).coerceAtLeast(1.dp)
                val inspectorShown = editing && regular && showInspector && adjustments
                // A sideways phone's panel would cover half the photo, so the photo keeps clear of the chrome.
                val photoClearsChrome = inspectorShown && !wide
                // The sideways phone editor gives the filmstrip's room to the photo.
                val floatingFilmstrip = regular && state.showFilmstrip && !photoClearsChrome
                val badgeStart = if (floatingFilmstrip) 136.dp else 12.dp
                // The phone editor's controls are opaque, so the canvas ends where they begin and
                // the photo centres in what stays visible, as Preview's does above its bar.
                val canvasAboveControls = editing && !regular && maxHeight > maxWidth
                val badgeBottom =
                    when {
                        regular || canvasAboveControls -> 12.dp
                        state.showFilmstrip -> 132.dp
                        else -> 72.dp
                    }
                CanvasOverControls(canvasAboveControls) {
                    PhotoCanvas(
                        model = model,
                        state = state,
                        onHistogram = { histogram = it },
                        modifier =
                            if (photoClearsChrome)
                                Modifier.fillMaxSize().padding(
                                    start = 12.dp,
                                    top = 64.dp,
                                    end = INSPECTOR_REACH + 12.dp,
                                    bottom = 12.dp,
                                )
                            else Modifier.fillMaxSize(),
                        zoomState = zoomState,
                        badgeStartPadding = badgeStart,
                        badgeBottomPadding = badgeBottom,
                        showCropOverlay = cropActive,
                        canvasTool = canvasTool,
                    )
                    if (!regular)
                        Column(Modifier.fillMaxWidth()) {
                            if (state.showFilmstrip)
                                MapleGlass(
                                    Modifier.fillMaxWidth(),
                                    RoundedCornerShape(topStart = 16.dp, topEnd = 16.dp),
                                ) {
                                    HorizontalFilmstrip(model, state)
                                }
                            if (editing && adjustments)
                                MapleGlass(
                                    Modifier.fillMaxWidth(),
                                    RoundedCornerShape(topStart = 24.dp, topEnd = 24.dp),
                                ) {
                                    PhoneEditorControls(
                                        model,
                                        state,
                                        group,
                                        armed,
                                        selectGroup,
                                        { armed = it },
                                        { more = true },
                                        activeSubTool = subTool,
                                        onSubToolChange = { subTool = it },
                                    )
                                }
                        }
                }
                if (floatingFilmstrip)
                    FloatingFilmstrip(
                        model,
                        state,
                        Modifier.align(Alignment.CenterStart)
                            .padding(start = 12.dp)
                            .heightIn(max = (maxHeight - 96.dp).coerceAtLeast(1.dp)),
                    )
                if (inspectorShown) {
                    Row(
                        Modifier.align(Alignment.TopEnd)
                            .padding(top = 72.dp, bottom = 12.dp, end = 12.dp)
                            .fillMaxHeight(),
                        horizontalArrangement = Arrangement.spacedBy(12.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        MapleGlass(
                            Modifier.width(320.dp).fillMaxHeight().testTag("adjustments-panel"),
                            RoundedCornerShape(16.dp),
                        ) {
                            ControlsInspector(
                                model,
                                state,
                                group,
                                Modifier.fillMaxSize(),
                                activeSubTool = subTool,
                                onSubToolChange = { subTool = it },
                            )
                        }
                        ToolDock(group, selectGroup, Modifier.heightIn(max = dockMaxHeight), tight = photoClearsChrome)
                    }
                }
                if (!editing)
                    MapleGlass(
                        Modifier.align(Alignment.BottomCenter)
                            .padding(bottom = if (!regular && state.showFilmstrip) 76.dp else 16.dp)
                            .widthIn(max = 348.dp)
                            .fillMaxWidth(),
                        CircleShape,
                    ) {
                        PreviewActions(model, state)
                    }
                if (editing && field != null)
                    AnimatedVisibility(hud, Modifier.align(Alignment.Center)) {
                        MapleGlass(shape = CircleShape) {
                            Text(
                                "${group.label.uppercase()}  │  ${fieldLabel(field).uppercase()}  ${displayValue(field, value)}",
                                Modifier.padding(horizontal = 16.dp, vertical = 10.dp),
                                fontSize = 10.sp,
                                fontFamily = FontFamily.Monospace,
                            )
                        }
                    }
                FloatingPhotoHeader(
                    model = model,
                    state = state,
                    histogram = histogram,
                    adjustments = adjustments && showInspector,
                    onAdjustments = toggleAdjustments,
                    onInfo = onInfo,
                    onExport = onExport,
                    modifier = Modifier.align(Alignment.TopCenter).padding(top = 8.dp),
                    zoomState = zoomState,
                )
            }
    }
    if (more) {
        @OptIn(ExperimentalMaterial3Api::class)
        ModalBottomSheet(
            onDismissRequest = { more = false },
            containerColor = MapleColors.surface,
        ) {
            ControlsInspector(
                model,
                state,
                group,
                Modifier.fillMaxWidth().heightIn(max = 540.dp).height(460.dp),
                activeSubTool = subTool,
                onSubToolChange = { subTool = it },
            )
        }
    }
}

private val INSPECTOR_REACH = 12.dp + 64.dp + 12.dp + 320.dp
private val SIDEWAYS_MIN_WIDTH = INSPECTOR_REACH + 24.dp + 300.dp

@Composable
internal fun ToolDock(group: EditorGroup, onSelect: (EditorGroup) -> Unit, modifier: Modifier, tight: Boolean = false) {
    MapleGlass(modifier.width(64.dp).testTag("editor-tool-dock"), RoundedCornerShape(18.dp)) {
        Column(
            Modifier.verticalScroll(rememberScrollState()).padding(vertical = 8.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            for (next in EditorGroup.entries) Column(
                Modifier.fillMaxWidth()
                    .selectable(next == group, role = Role.Tab, onClick = { onSelect(next) })
                    .padding(vertical = if (tight) 2.dp else 6.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                Box(
                    Modifier.size(40.dp)
                        .clip(CircleShape)
                        .background(
                            if (next == group) MapleColors.primaryDim else MapleColors.canvas
                        )
                        .border(
                            .5.dp,
                            if (next == group) MapleColors.primary else MapleColors.border,
                            CircleShape,
                        ),
                    contentAlignment = Alignment.Center,
                ) {
                    Icon(
                        painterResource(toolGlyph(next.tools.first().field)),
                        next.label,
                        Modifier.size(20.dp),
                        tint = if (next == group) MapleColors.primary else MapleColors.text,
                    )
                }
                Text(
                    next.label,
                    fontSize = 10.sp,
                    color = if (next == group) MapleColors.primary else MapleColors.muted,
                )
            }
        }
    }
}

@Composable
private fun FloatingFilmstrip(model: MapleViewModel, state: MapleState, modifier: Modifier) {
    var collapsed by rememberSaveable { mutableStateOf(false) }
    Row(modifier.testTag("photo-filmstrip"), verticalAlignment = Alignment.CenterVertically) {
        if (!collapsed)
            MapleGlass(Modifier.width(110.dp), RoundedCornerShape(14.dp)) {
                LazyColumn(
                    Modifier.padding(8.dp).heightIn(max = 460.dp),
                    verticalArrangement = Arrangement.spacedBy(6.dp),
                ) {
                    items(state.navigationPhotos, key = { it.uri.toString() }) { photo ->
                        PhotoThumbnail(
                            photo,
                            model.library,
                            Modifier.width(94.dp)
                                .height(63.dp)
                                .clip(RoundedCornerShape(6.dp))
                                .border(
                                    if (photo.uri == state.selected?.uri) 2.dp else 0.dp,
                                    MapleColors.primary,
                                    RoundedCornerShape(6.dp),
                                )
                                .clickable { model.open(photo) },
                            revision = state.document.original.takeIf { photo == state.selected },
                        )
                    }
                }
            }
        MapleGlass(shape = RoundedCornerShape(8.dp)) {
            MuiIconButton(
                if (collapsed) "Expand filmstrip" else "Collapse filmstrip",
                if (collapsed) Icons.Outlined.ChevronRight else Icons.Outlined.ChevronLeft,
            ) {
                collapsed = !collapsed
            }
        }
    }
}

@Composable
internal fun HorizontalFilmstrip(model: MapleViewModel, state: MapleState) {
    LazyRow(
        Modifier.fillMaxWidth().height(64.dp).padding(5.dp),
        horizontalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        items(state.navigationPhotos, key = { it.uri.toString() }) { photo ->
            PhotoThumbnail(
                photo,
                model.library,
                Modifier.size(54.dp)
                    .clip(RoundedCornerShape(4.dp))
                    .border(
                        if (photo.uri == state.selected?.uri) 2.dp else 0.dp,
                        MapleColors.primary,
                        RoundedCornerShape(4.dp),
                    )
                    .clickable { model.open(photo) },
                revision = state.document.original.takeIf { photo == state.selected },
            )
        }
    }
}

/**
 * The photo canvas first, then the bottom controls pinned to the bottom. When [canvasAboveControls] the canvas
 * ends where the controls begin, measured in the same pass so the photo never lands a frame out of place.
 */
@Composable
private fun CanvasOverControls(canvasAboveControls: Boolean, content: @Composable () -> Unit) {
    Layout(content) { measurables, constraints ->
        val loose = constraints.copy(minWidth = 0, minHeight = 0)
        val controls = measurables.getOrNull(1)?.measure(loose)
        val controlsHeight = controls?.height ?: 0
        val canvasHeight =
            if (canvasAboveControls) (constraints.maxHeight - controlsHeight).coerceAtLeast(0) else constraints.maxHeight
        val canvas = measurables[0].measure(Constraints.fixed(constraints.maxWidth, canvasHeight))
        layout(constraints.maxWidth, constraints.maxHeight) {
            canvas.place(0, 0)
            controls?.place(0, constraints.maxHeight - controlsHeight)
        }
    }
}
