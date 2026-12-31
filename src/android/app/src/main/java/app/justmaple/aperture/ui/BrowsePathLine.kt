package app.justmaple.aperture.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.outlined.KeyboardArrowRight
import androidx.compose.material.icons.outlined.PhotoCamera
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.justmaple.aperture.data.Folder
import app.justmaple.aperture.generated.TransitTokens

/** The path along the foot: the camera opens or closes the sources, then each folder down to the open one. */
@Composable
internal fun BrowsePathLine(trail: List<Folder>, onSources: () -> Unit, onFolder: (Folder) -> Unit, modifier: Modifier = Modifier) {
    val scroll = rememberScrollState()
    LaunchedEffect(trail, scroll.maxValue) { scroll.scrollTo(scroll.maxValue) }
    Row(
        modifier.fillMaxWidth()
            .background(MapleColors.surface)
            .drawBehind { drawRect(MapleColors.border, size = Size(size.width, 1.dp.toPx())) }
            .height(56.dp)
            .padding(horizontal = 12.dp)
            .testTag("browse-path-line"),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        MuiIconButton("Sources", Icons.Outlined.PhotoCamera, onClick = onSources)
        Row(Modifier.horizontalScroll(scroll), verticalAlignment = Alignment.CenterVertically) {
            trail.dropLast(1).forEach { folder ->
                Crumb(
                    folder.name,
                    Modifier.clickable(role = Role.Button) { onFolder(folder) }
                        .semantics { contentDescription = "Open ${folder.name}" },
                    open = false,
                )
                Icon(
                    Icons.AutoMirrored.Outlined.KeyboardArrowRight,
                    null,
                    Modifier.size(16.dp),
                    tint = MapleColors.ink.copy(alpha = TransitTokens.ink_3),
                )
            }
            Crumb(
                trail.lastOrNull()?.name ?: "Photos",
                Modifier.drawBehind {
                    val line = 2.dp.toPx()
                    drawRect(MapleColors.active, Offset(0f, size.height - line), Size(size.width, line))
                },
                open = true,
            )
        }
    }
}

@Composable
private fun Crumb(name: String, modifier: Modifier, open: Boolean) =
    Box(modifier.fillMaxHeight().padding(horizontal = 6.dp), Alignment.Center) {
        Text(
            name,
            letterSpacing = 0.sp,
            color = MapleColors.ink.copy(alpha = if (open) 1f else TransitTokens.ink_3),
            fontFamily = Lato,
            fontWeight = if (open) FontWeight.Bold else FontWeight.Normal,
            fontSize = 15.sp,
            maxLines = 1,
        )
    }
