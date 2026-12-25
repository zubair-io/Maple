package app.justmaple.aperture.ui

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.outlined.Undo
import androidx.compose.material.icons.outlined.Close
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import app.justmaple.aperture.*

/** The editor's pill of actions and its Close button. */
@Composable
internal fun EditorTopBar(
    model: MapleViewModel,
    state: MapleState,
    rail: RailEditorState,
    layout: RailLayout,
    histogram: Result<RgbHistogram>?,
    onInfo: () -> Unit,
    onExport: () -> Unit,
    modifier: Modifier = Modifier,
    zoomState: CanvasZoomState? = null,
) {
    val fade = editorFade(rail)
    BoxWithConstraints(modifier.fillMaxWidth().padding(horizontal = 10.dp).testTag("photo-header")) {
        val centered = layout == RailLayout.Side
        val roomy = maxWidth >= 426.dp && layout != RailLayout.Short
        if (!roomy && (rail.showsHistogram || rail.dragged != null))
            Box(Modifier.align(Alignment.CenterStart).size(104.dp, 48.dp)) {
                HistogramChip(histogram)
            }
        Row(
            Modifier.align(if (centered) Alignment.Center else Alignment.CenterEnd)
                .padding(end = if (centered) 0.dp else 54.dp)
                .height(48.dp)
                .editorPlate(fade, CircleShape)
                .padding(horizontal = 2.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            if (roomy)
                Box(Modifier.padding(start = 2.dp).width(if (centered) 100.dp else 72.dp).fillMaxHeight()) {
                    HistogramChip(histogram)
                }
            Row(Modifier.fadingBy(fade), verticalAlignment = Alignment.CenterVertically) {
                MuiIconButton(
                    "Undo",
                    Icons.AutoMirrored.Outlined.Undo,
                    enabled = state.canUndo && state.canEdit,
                    onClick = model::undo,
                )
                CompareBeforeAfterButton(
                    enabled = (model.hasComparisonEdits(state) || state.comparingBefore) && state.canEdit,
                    comparingBefore = state.comparingBefore,
                    onSetComparingBefore = model::setComparingBefore,
                )
                PhotoActionsMenu(
                    model,
                    state,
                    onInfo,
                    onExport,
                    zoomState,
                    histogramShown = rail.showsHistogram.takeUnless { roomy },
                    onHistogram = { rail.showsHistogram = it },
                )
            }
        }
        Box(Modifier.align(Alignment.CenterEnd).size(48.dp).fadingBy(fade).editorPlate(fade, CircleShape), Alignment.Center) {
            MuiIconButton("Close", Icons.Outlined.Close, onClick = model::back)
        }
    }
}
