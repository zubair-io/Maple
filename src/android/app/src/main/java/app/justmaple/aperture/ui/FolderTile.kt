package app.justmaple.aperture.ui

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.scale
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.justmaple.aperture.R
import app.justmaple.aperture.data.Folder
import app.justmaple.aperture.data.PhotoLibrary
import app.justmaple.aperture.generated.TransitTokens
import kotlinx.coroutines.CancellationException

/** Photos directly in each of [folders], as they are counted; a folder that can't be read stays out. */
@Composable
internal fun rememberFolderCounts(library: PhotoLibrary, folders: List<Folder>): Map<String, Int> {
    val counts = remember(folders) { mutableStateMapOf<String, Int>() }
    LaunchedEffect(folders) {
        for (folder in folders)
            try {
                counts[folder.uri.toString()] = library.photoCount(folder.uri)
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (_: Exception) {
                continue
            }
    }
    return counts
}

/** A folder on the folder screen, 180 by 64; [modifier] may narrow it so that two fit a phone. */
@Composable
internal fun FolderTile(folder: Folder, count: Int?, modifier: Modifier = Modifier, onClick: () -> Unit) {
    val interaction = remember { MutableInteractionSource() }
    val pressed by interaction.collectIsPressedAsState()
    val scale by animateFloatAsState(if (pressed) .97f else 1f, tween(120))
    Row(
        modifier.widthIn(max = 180.dp)
            .fillMaxWidth()
            .height(64.dp)
            .scale(scale)
            .clip(RoundedCornerShape(4.dp))
            .background(if (pressed) MapleColors.border else MapleColors.tile)
            .clickable(interactionSource = interaction, indication = null, role = Role.Button, onClick = onClick)
            .semantics { contentDescription = "Folder ${folder.name}" }
            .testTag("folder-tile:${folder.uri}")
            .padding(horizontal = 14.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Icon(painterResource(R.drawable.nav_folder), null, Modifier.size(20.dp), tint = MapleColors.active)
        Column {
            Text(
                folder.name,
                color = MapleColors.ink,
                fontFamily = Lato,
                fontSize = 15.sp,
                letterSpacing = 0.sp,
                lineHeight = 20.sp,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            Text(
                count?.let { plural(it, "photo") }.orEmpty(),
                color = MapleColors.ink.copy(alpha = TransitTokens.ink_3),
                fontFamily = Mono,
                fontSize = 11.sp,
                lineHeight = 14.sp,
                maxLines = 1,
            )
        }
    }
}
