package app.justmaple.aperture.ui

import androidx.compose.foundation.ExperimentalFoundationApi
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.Check
import androidx.compose.material3.Icon
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.*
import androidx.compose.ui.state.ToggleableState
import androidx.compose.ui.unit.dp
import app.justmaple.aperture.data.Photo
import app.justmaple.aperture.data.PhotoLibrary

/** One photo on the folder screen. [checked] is null unless photos are being selected. */
@OptIn(ExperimentalFoundationApi::class)
@Composable
internal fun BrowsePhotoCell(
    photo: Photo,
    library: PhotoLibrary,
    marks: PhotoCulling,
    revision: String?,
    checked: Boolean?,
    onClick: () -> Unit,
    onLongClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    Box(
        modifier
            .combinedClickable(onClick = onClick, onLongClickLabel = "Select ${photo.name}", onLongClick = onLongClick)
            .testTag("browse-photo-${photo.name}")
            .semantics {
                contentDescription = photo.name
                if (checked != null) {
                    selected = checked
                    role = Role.Checkbox
                    toggleableState = if (checked) ToggleableState.On else ToggleableState.Off
                }
            }
    ) {
        val frame = if (checked == true) Modifier.border(3.dp, MapleColors.active).padding(5.dp) else Modifier
        PhotoThumbnail(
            photo,
            library,
            Modifier.fillMaxSize().then(frame),
            revision = revision,
            pick = marks.pick.coerceAtMost(0),
            rating = marks.rating,
        )
        if (marks.pick == 1)
            Box(
                Modifier.align(Alignment.BottomEnd)
                    .padding(10.dp)
                    .size(8.dp)
                    .background(MapleColors.changed, CircleShape)
                    .semantics { contentDescription = "Picked" }
            )
        if (checked != null) SelectionMark(checked, Modifier.align(Alignment.TopStart).padding(8.dp))
    }
}

@Composable
private fun SelectionMark(checked: Boolean, modifier: Modifier) {
    val look =
        if (checked) Modifier.background(MapleColors.active, CircleShape)
        else Modifier.background(Color.Black.copy(alpha = .3f), CircleShape).border(1.5.dp, MapleColors.ink, CircleShape)
    Box(modifier.size(26.dp).then(look), Alignment.Center) {
        if (checked) Icon(Icons.Outlined.Check, null, Modifier.size(16.dp), tint = MapleColors.ink)
    }
}
