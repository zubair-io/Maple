package app.justmaple.aperture.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import app.justmaple.aperture.MapleState
import app.justmaple.aperture.MapleViewModel

/** Everything Preview's bar leaves out, in a round More at the top right. */
@Composable
internal fun PreviewTopControls(
    model: MapleViewModel,
    state: MapleState,
    onInfo: () -> Unit,
    onExport: () -> Unit,
    modifier: Modifier = Modifier,
    zoomState: CanvasZoomState? = null,
) {
    Box(modifier.fillMaxWidth().padding(horizontal = 12.dp), Alignment.CenterEnd) {
        Box(Modifier.testTag("photo-header").size(48.dp).background(MapleColors.plate, CircleShape), Alignment.Center) {
            PhotoActionsMenu(model, state, onInfo, onExport, zoomState)
        }
    }
}
