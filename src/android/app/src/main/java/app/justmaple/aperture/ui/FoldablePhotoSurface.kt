package app.justmaple.aperture.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp

/** Half open like a book: the photo on the leading pane, the controls on the trailing one. */
@Composable
internal fun BookSplitPhotoSurface(scene: PhotoScene, posture: FoldablePosture) {
    val state = scene.state
    Row(
        Modifier.fillMaxSize()
            .background(MapleColors.canvas)
            .testTag("foldable-book-surface"),
    ) {
        Box(
            Modifier.width(posture.primaryPaneSpanDp)
                .fillMaxHeight()
                .testTag("foldable-primary-pane"),
        ) {
            val bar = PreviewBarLayout.of(posture.primaryPaneSpanDp, posture.windowHeightDp)
            val density = LocalDensity.current
            var barHeight by remember { mutableStateOf(0.dp) }
            SceneCanvas(
                scene,
                badgeBottomPadding =
                    if (scene.editing) PATH_LINE_HEIGHT + 12.dp
                    else (barHeight - bar.padding.calculateTopPadding() + 12.dp).coerceAtLeast(12.dp),
            )
            if (!scene.editing)
                PreviewBar(
                    scene.model,
                    state,
                    bar,
                    Modifier.align(Alignment.BottomCenter)
                        .onSizeChanged { barHeight = with(density) { it.height.toDp() } },
                    footRoom = PATH_LINE_HEIGHT,
                )
            val line = Modifier.align(Alignment.BottomStart)
            if (scene.editing) ShadedPhotoPathLine(scene, posture.primaryPaneSpanDp, line)
            else PhotoPathLine(scene, posture.primaryPaneSpanDp, line)
            SceneHeader(scene, RailLayout.Stacked, Modifier.align(Alignment.TopCenter).padding(top = 8.dp))
        }
        Spacer(
            Modifier.width(posture.hingeSpanDp)
                .fillMaxHeight()
                .testTag("foldable-hinge-spacer"),
        )
        Row(
            Modifier.width(posture.secondaryPaneSpanDp)
                .fillMaxHeight()
                .background(MapleColors.base)
                .padding(12.dp)
                .testTag("foldable-secondary-pane"),
        ) {
            BoxWithConstraints(Modifier.weight(1f).fillMaxHeight()) {
                if (scene.editing && scene.showsPanel(RailLayout.Side))
                    ScenePanel(scene, RailLayout.Side, maxHeight, Modifier.fillMaxWidth())
                else
                    InfoPanel(state, scene.model.library, onExportSidecar = scene.onExportSidecar)
            }
            if (scene.editing) SceneRail(scene, row = false, Modifier.width(RAIL_WIDTH))
        }
    }
}

/** Half open like a laptop: the photo stands on the top pane, the controls lie on the bottom one. */
@Composable
internal fun TabletopSplitPhotoSurface(scene: PhotoScene, posture: FoldablePosture) {
    val state = scene.state
    val layout = if (posture.windowWidthDp >= 600.dp) RailLayout.Stacked else RailLayout.Ruler
    Column(
        Modifier.fillMaxSize()
            .background(MapleColors.canvas)
            .testTag("foldable-tabletop-surface"),
    ) {
        Box(
            Modifier.height(posture.primaryPaneSpanDp)
                .fillMaxWidth()
                .testTag("tabletop-top-pane"),
        ) {
            SceneCanvas(scene)
            SceneHeader(scene, layout, Modifier.align(Alignment.TopCenter).padding(top = 8.dp))
        }
        Spacer(
            Modifier.height(posture.hingeSpanDp)
                .fillMaxWidth()
                .testTag("tabletop-hinge-spacer"),
        )
        Column(
            Modifier.height(posture.secondaryPaneSpanDp)
                .fillMaxWidth()
                .background(MapleColors.base)
                .testTag("tabletop-bottom-pane"),
        ) {
            BoxWithConstraints(Modifier.weight(1f).fillMaxWidth(), Alignment.Center) {
                when {
                    !scene.showInspector ->
                        InfoPanel(state, scene.model.library, onExportSidecar = scene.onExportSidecar)
                    !scene.editing ->
                        PreviewBar(
                            scene.model,
                            state,
                            PreviewBarLayout.of(posture.windowWidthDp, posture.windowHeightDp),
                            fades = false,
                        )
                    scene.showsPanel(layout) -> ScenePanel(scene, layout, maxHeight, Modifier.fillMaxWidth())
                }
            }
            if (scene.editing) SceneRail(scene, row = true, Modifier.fillMaxWidth())
            PhotoPathLine(scene, posture.windowWidthDp)
        }
    }
}
