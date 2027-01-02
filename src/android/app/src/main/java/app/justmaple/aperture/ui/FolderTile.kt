package app.justmaple.aperture.ui

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import app.justmaple.aperture.data.Folder
import app.justmaple.aperture.data.PhotoLibrary
import kotlinx.coroutines.CancellationException

/** Photos directly in each of [folders], as they are counted; a folder that can't be read stays out. */
@Composable
internal fun rememberFolderCounts(library: PhotoLibrary, folders: List<Folder>): Map<String, Int> {
    var counts by remember(folders) { mutableStateOf(library.knownPhotoCounts(folders)) }
    LaunchedEffect(folders) {
        for (folder in folders)
            try {
                counts = counts + (folder.uri.toString() to library.photoCount(folder.uri))
            } catch (cancelled: CancellationException) {
                throw cancelled
            } catch (_: Exception) {
                continue
            }
    }
    return counts
}

/** A folder on the folder screen as touch and screen readers find it, over its picture in the grid; [count] is blank until known. */
@Composable
internal fun FolderTile(folder: Folder, count: String, modifier: Modifier, onClick: () -> Unit) =
    Box(
        modifier
            .clip(RoundedCornerShape(4.dp))
            .clickable(role = Role.Button, onClick = onClick)
            .semantics {
                set(SemanticsProperties.ContentDescription, listOf("Folder ${folder.name}", count).filter(String::isNotEmpty))
            }
            .testTag("folder-tile:${folder.uri}")
    )
