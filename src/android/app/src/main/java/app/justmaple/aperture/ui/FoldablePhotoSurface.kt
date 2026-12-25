package app.justmaple.aperture.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp

/** Half open like a book: the photo on the leading pane, the controls on the trailing one. */
@Composable
internal fun BookSplitPhotoSurface(scene: PhotoScene, posture: FoldablePosture) {
    val state = scene.state
    val filmstrip = state.showFilmstrip && !scene.editing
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
            SceneCanvas(scene, badgeBottomPadding = if (filmstrip) 76.dp else 12.dp)
            if (filmstrip)
                MapleGlass(
                    Modifier.align(Alignment.BottomCenter).fillMaxWidth(),
                    RoundedCornerShape(topStart = 16.dp, topEnd = 16.dp),
                ) {
                    HorizontalFilmstrip(scene.model, state)
                }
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
                    Column(Modifier.fillMaxSize()) {
                        Box(Modifier.weight(1f).fillMaxWidth()) {
                            InfoPanel(state, scene.model.library, onExportSidecar = scene.onExportSidecar)
                        }
                        if (!scene.editing)
                            MapleGlass(Modifier.fillMaxWidth().padding(top = 8.dp), CircleShape) {
                                PreviewActions(scene.model, state)
                            }
                    }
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
            if (state.showFilmstrip && !scene.editing)
                MapleGlass(Modifier.fillMaxWidth()) { HorizontalFilmstrip(scene.model, state) }
            BoxWithConstraints(Modifier.weight(1f).fillMaxWidth(), Alignment.Center) {
                when {
                    !scene.showInspector ->
                        InfoPanel(state, scene.model.library, onExportSidecar = scene.onExportSidecar)
                    !scene.editing ->
                        MapleGlass(Modifier.padding(16.dp).widthIn(max = 348.dp).fillMaxWidth(), CircleShape) {
                            PreviewActions(scene.model, state)
                        }
                    scene.showsPanel(layout) -> ScenePanel(scene, layout, maxHeight, Modifier.fillMaxWidth())
                }
            }
            if (scene.editing) SceneRail(scene, row = true, Modifier.fillMaxWidth())
        }
    }
}
