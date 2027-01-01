package app.justmaple.aperture.ui

import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.IntSize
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
        PostureKind.Normal -> FullPhotoSurface(scene)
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
internal fun SceneHeader(scene: PhotoScene, layout: RailLayout, modifier: Modifier, more: Boolean = true) {
    if (scene.editing)
        EditorTopBar(
            scene.model, scene.state, scene.rail, layout, scene.histogram, scene.onInfo, scene.onExport, modifier, scene.zoomState,
        )
    else if (more) PreviewTopControls(scene.model, scene.state, scene.onInfo, scene.onExport, modifier, scene.zoomState)
}

@Composable
internal fun SceneRail(scene: PhotoScene, row: Boolean, modifier: Modifier = Modifier) =
    EditorRail(scene.model, scene.state, scene.rail, row, modifier, scene::onPicked)

@Composable
internal fun ScenePanel(scene: PhotoScene, layout: RailLayout, maxHeight: Dp, modifier: Modifier = Modifier) =
    EditorPanel(scene.model, scene.state, scene.rail, layout, maxHeight, modifier)

@Composable
private fun FullPhotoSurface(scene: PhotoScene) {
    val state = scene.state
    val density = LocalDensity.current
    val editing = scene.editing
    BoxWithConstraints(Modifier.fillMaxSize().background(MapleColors.canvas)) {
        val width = maxWidth
        val height = maxHeight
        val layout = RailLayout.of(width, height)
        val bar = PreviewBarLayout.of(width, height)
        var controlsHeight by remember { mutableStateOf(0.dp) }
        val onControls = { size: IntSize -> controlsHeight = with(density) { size.height.toDp() } }
        val canvasAboveControls = layout.atBottom && scene.authoring
        val sideReach = RAIL_WIDTH + 38.dp + if (scene.showsPanel(layout)) layout.panelWidth(width) + 12.dp else 0.dp
        val clearance =
            when {
                layout == RailLayout.Short && scene.authoring ->
                    PaddingValues(start = 12.dp, top = 12.dp, end = SHORT_COLUMN_WIDTH + 12.dp, bottom = PATH_LINE_HEIGHT + 12.dp)
                layout == RailLayout.Side && scene.authoring ->
                    PaddingValues(start = 12.dp, top = 64.dp, end = sideReach, bottom = PATH_LINE_HEIGHT + 12.dp)
                else -> PaddingValues()
            }
        CanvasOverControls(canvasAboveControls) {
            SceneCanvas(
                scene,
                Modifier.fillMaxSize().padding(clearance),
                badgeStartPadding = if (editing) 12.dp else bar.padding.calculateStartPadding(LocalLayoutDirection.current),
                badgeBottomPadding =
                    when {
                        !editing -> (controlsHeight - bar.padding.calculateTopPadding() + 12.dp).coerceAtLeast(12.dp)
                        canvasAboveControls || clearance.calculateBottomPadding() > 0.dp -> 12.dp
                        layout == RailLayout.Ruler -> controlsHeight + 12.dp
                        else -> PATH_LINE_HEIGHT + 12.dp
                    },
            )
            when {
                editing && layout == RailLayout.Ruler ->
                    Column(Modifier.onSizeChanged(onControls).fillMaxWidth().editorSheet()) {
                        if (scene.showsPanel(layout)) ScenePanel(scene, layout, layout.panelMaxHeight(height))
                        SceneRail(scene, row = true, Modifier.padding(horizontal = 2.dp))
                        PhotoPathLine(scene, width)
                    }
                editing && layout == RailLayout.Stacked ->
                    Box(Modifier.fillMaxWidth().padding(top = 12.dp, bottom = PATH_LINE_HEIGHT + 8.dp), Alignment.Center) {
                        FloatingControls(scene, layout, width, height)
                    }
                !editing ->
                    PreviewBar(
                        scene.model,
                        state,
                        bar,
                        Modifier.onSizeChanged(onControls),
                        bleeds = true,
                        footRoom = PATH_LINE_HEIGHT,
                        more =
                            if (bar.holdsMore) {
                                { PhotoActionsMenu(scene.model, state, scene.onInfo, scene.onExport, scene.zoomState) }
                            } else null,
                    )
            }
        }
        val lineWidth = if (editing && layout == RailLayout.Short) width - SHORT_COLUMN_WIDTH else width
        when {
            !editing -> PhotoPathLine(scene, lineWidth, Modifier.align(Alignment.BottomStart))
            layout != RailLayout.Ruler -> ShadedPhotoPathLine(scene, lineWidth, Modifier.align(Alignment.BottomStart))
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
        SceneHeader(scene, layout, Modifier.align(Alignment.TopCenter).padding(top = 8.dp), more = !bar.holdsMore)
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
