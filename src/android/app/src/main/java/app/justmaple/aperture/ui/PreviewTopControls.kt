package app.justmaple.aperture.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.Close
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import app.justmaple.aperture.MapleState
import app.justmaple.aperture.MapleViewModel

/** Preview's round Close at the top right, with everything the bar leaves out in More beside it unless the bar holds [more]. */
@Composable
internal fun PreviewTopControls(
    model: MapleViewModel,
    state: MapleState,
    onInfo: () -> Unit,
    onExport: () -> Unit,
    modifier: Modifier = Modifier,
    zoomState: CanvasZoomState? = null,
    more: Boolean = true,
) {
    Box(modifier.fillMaxWidth().padding(horizontal = 12.dp), Alignment.CenterEnd) {
        Row(Modifier.testTag("photo-header"), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            if (more) Round { PhotoActionsMenu(model, state, onInfo, onExport, zoomState) }
            Round { MuiIconButton("Close", Icons.Outlined.Close, onClick = model::back) }
        }
    }
}

@Composable
private fun Round(content: @Composable () -> Unit) =
    Box(Modifier.size(48.dp).background(MapleColors.plate, CircleShape), Alignment.Center) { content() }
