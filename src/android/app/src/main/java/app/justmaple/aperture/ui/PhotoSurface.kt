package app.justmaple.aperture.ui

import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.ChevronLeft
import androidx.compose.material.icons.outlined.ChevronRight
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import app.justmaple.aperture.*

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
    val rail = rememberRailEditorState()
    var histogram by remember { mutableStateOf<Result<RgbHistogram>?>(null) }
    val zoomState = rememberCanvasZoomState()
    val editing = state.mode == PhotoMode.Edit
    if (state.selected == null) return
    LaunchedEffect(editing) { UiActivity.tag = if (editing) "editor" else "preview" }
    LaunchedEffect(editing, state.selected.key) { rail.endDrag() }
    VisibleGroupKeys(rail.group.takeIf { editing })
    val scene =
        PhotoScene(
            model, state, rail, zoomState, histogram, { histogram = it }, showInspector, onInfo, onExport, onExportSidecar,
        )
    when (posture.kind) {
        PostureKind.BookVerticalSplit -> BookSplitPhotoSurface(scene, posture)
        PostureKind.TabletopHorizontalSplit -> TabletopSplitPhotoSurface(scene, posture)
        PostureKind.Normal -> FullPhotoSurface(scene, wide = tablet || posture.isWideLayout)
    }
}

/** One photo with its chrome; every posture arranges the same pieces. */
internal class PhotoScene(
    val model: MapleViewModel,
    val state: MapleState,
    val rail: RailEditorState,
    val zoomState: CanvasZoomState,
    val histogram: Result<RgbHistogram>?,
    val onHistogram: (Result<RgbHistogram>?) -> Unit,
    val showInspector: Boolean,
    val onInfo: () -> Unit,
    val onExport: () -> Unit,
    val onExportSidecar: () -> Unit,
) {
    val editing = state.mode == PhotoMode.Edit
    val cropping = editing && rail.subTool == CROP
    val canvasTool = canvasToolFor(editing, rail.group, rail.subTool, raw = state.values["_raw"] == 1f)

    /** Handles on the photo need the whole frame clear of the controls. */
    val authoring = cropping || canvasTool != null

    /** Info takes the panel's place where the two share the side of the window. */
    fun showsPanel(layout: RailLayout) = rail.panelOpen && (showInspector || layout.usesRuler)

    fun onPicked() {
        if (!showInspector) onInfo()
    }
}

@Composable
internal fun SceneCanvas(
    scene: PhotoScene,
    modifier: Modifier = Modifier.fillMaxSize(),
    badgeStartPadding: Dp = 12.dp,
    badgeBottomPadding: Dp = 12.dp,
) =
    PhotoCanvas(
        model = scene.model,
        state = scene.state,
        onHistogram = scene.onHistogram,
        modifier = modifier,
        zoomState = scene.zoomState,
        badgeStartPadding = badgeStartPadding,
        badgeBottomPadding = badgeBottomPadding,
        showCropOverlay = scene.cropping,
        canvasTool = scene.canvasTool,
    )

@Composable
internal fun SceneHeader(scene: PhotoScene, layout: RailLayout, modifier: Modifier) =
    if (scene.editing)
        EditorTopBar(
            scene.model, scene.state, scene.rail, layout, scene.histogram, scene.onInfo, scene.onExport, modifier, scene.zoomState,
        )
    else FloatingPhotoHeader(scene.model, scene.state, scene.onInfo, scene.onExport, modifier, scene.zoomState)

@Composable
internal fun SceneRail(scene: PhotoScene, row: Boolean, modifier: Modifier = Modifier) =
    EditorRail(scene.model, scene.state, scene.rail, row, modifier, scene::onPicked)

@Composable
internal fun ScenePanel(scene: PhotoScene, layout: RailLayout, maxHeight: Dp, modifier: Modifier = Modifier) =
    EditorPanel(scene.model, scene.state, scene.rail, layout, maxHeight, modifier)

@Composable
private fun FullPhotoSurface(scene: PhotoScene, wide: Boolean) {
    val state = scene.state
    val editing = scene.editing
    BoxWithConstraints(Modifier.fillMaxSize().background(MapleColors.canvas)) {
        val width = maxWidth
        val height = maxHeight
        val layout = RailLayout.of(width, height)
        // Preview only: a phone turned sideways takes the tablet's floating chrome.
        val regular = (wide && width >= 600.dp) || (width > height && width >= SIDEWAYS_MIN_WIDTH)
        val floatingFilmstrip = !editing && regular && state.showFilmstrip
        val canvasAboveControls = editing && (layout == RailLayout.Ruler || (layout == RailLayout.Stacked && scene.authoring))
        val sideReach = RAIL_WIDTH + 38.dp + if (scene.showsPanel(layout)) layout.panelWidth(width) + 12.dp else 0.dp
        val clearance =
            when {
                editing && layout == RailLayout.Short ->
                    PaddingValues(start = 12.dp, top = 12.dp, end = SHORT_COLUMN_WIDTH + 12.dp, bottom = 12.dp)
                layout == RailLayout.Side && scene.authoring ->
                    PaddingValues(start = 12.dp, top = 64.dp, end = sideReach, bottom = 12.dp)
                else -> PaddingValues()
            }
        CanvasOverControls(canvasAboveControls) {
            SceneCanvas(
                scene,
                Modifier.fillMaxSize().padding(clearance),
                badgeStartPadding = if (floatingFilmstrip) 136.dp else 12.dp,
                badgeBottomPadding =
                    when {
                        editing || regular -> 12.dp
                        state.showFilmstrip -> 132.dp
                        else -> 72.dp
                    },
            )
            when {
                editing && layout == RailLayout.Ruler ->
                    Column(Modifier.fillMaxWidth().editorSheet()) {
                        if (scene.showsPanel(layout)) ScenePanel(scene, layout, layout.panelMaxHeight(height))
                        SceneRail(scene, row = true, Modifier.padding(horizontal = 2.dp))
                    }
                editing && layout == RailLayout.Stacked ->
                    Box(Modifier.fillMaxWidth().padding(vertical = 12.dp), Alignment.Center) {
                        FloatingControls(scene, layout, width, height)
                    }
                !editing && !regular && state.showFilmstrip ->
                    MapleGlass(Modifier.fillMaxWidth(), RoundedCornerShape(topStart = 16.dp, topEnd = 16.dp)) {
                        HorizontalFilmstrip(scene.model, state)
                    }
            }
        }
        if (editing && layout == RailLayout.Side)
            Box(Modifier.align(Alignment.TopEnd).padding(top = railSideTop(height), end = 14.dp)) {
                FloatingControls(scene, layout, width, height)
            }
        if (editing && layout == RailLayout.Short)
            Column(
                Modifier.align(Alignment.CenterEnd).width(SHORT_COLUMN_WIDTH).fillMaxHeight().editorSheet(),
                verticalArrangement = Arrangement.Bottom,
            ) {
                if (scene.showsPanel(layout)) ScenePanel(scene, layout, layout.panelMaxHeight(height))
                SceneRail(scene, row = true)
            }
        if (floatingFilmstrip)
            FloatingFilmstrip(
                scene.model,
                state,
                Modifier.align(Alignment.CenterStart)
                    .padding(start = 12.dp)
                    .heightIn(max = (height - 96.dp).coerceAtLeast(1.dp)),
            )
        if (!editing)
            MapleGlass(
                Modifier.align(Alignment.BottomCenter)
                    .padding(bottom = if (!regular && state.showFilmstrip) 76.dp else 16.dp)
                    .widthIn(max = 348.dp)
                    .fillMaxWidth(),
                CircleShape,
            ) {
                PreviewActions(scene.model, state)
            }
        SceneHeader(scene, layout, Modifier.align(Alignment.TopCenter).padding(top = 8.dp))
    }
}

/** The panel and the rail on plates of their own over the photo. */
@Composable
private fun FloatingControls(scene: PhotoScene, layout: RailLayout, width: Dp, height: Dp) {
    val fade = editorFade(scene.rail)
    val panelWidth = layout.panelWidth(width)
    val panel: @Composable () -> Unit = {
        if (scene.showsPanel(layout))
            ScenePanel(scene, layout, layout.panelMaxHeight(height), Modifier.width(panelWidth).editorPlate(fade))
    }
    if (layout == RailLayout.Side)
        Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            panel()
            SceneRail(scene, row = false, Modifier.width(RAIL_WIDTH).editorPlate(fade))
        }
    else
        Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
            panel()
            SceneRail(scene, row = true, Modifier.width(panelWidth).editorPlate(fade))
        }
}

private val SIDEWAYS_MIN_WIDTH = 732.dp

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
