package app.justmaple.aperture.ui

import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.outlined.DriveFileMove
import androidx.compose.material.icons.filled.Star
import androidx.compose.material.icons.outlined.Flag
import androidx.compose.material.icons.outlined.IosShare
import androidx.compose.material.icons.outlined.PanoramaHorizontal
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.text
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.justmaple.aperture.*
import app.justmaple.aperture.data.Photo
import kotlinx.coroutines.flow.update

/** The narrowest bar that says "12 selected"; a narrower one shows only the number. */
private val SPELLED_WIDTH = 420.dp
/** The narrowest bar with room for Move to; on a smaller one it's only in More. */
private val MOVE_WIDTH = 330.dp

/** Floats over the photos while selecting; what it has no room for is in More. */
@Composable
internal fun SelectionBar(model: MapleViewModel, selected: List<Photo>, wide: Boolean, busy: Boolean, onMove: () -> Unit) =
    BoxWithConstraints {
        SelectionBarRow(model, selected, wide, busy, onMove, spelled = wide || maxWidth >= SPELLED_WIDTH, moves = wide || maxWidth >= MOVE_WIDTH)
    }

@Composable
private fun SelectionBarRow(
    model: MapleViewModel, selected: List<Photo>, wide: Boolean, busy: Boolean, onMove: () -> Unit, spelled: Boolean, moves: Boolean,
) {
    var options by rememberSaveable(stateSaver = ExportOptionsSaver) { mutableStateOf(ExportOptions()) }
    var choosing by remember { mutableStateOf(false) }
    val destination =
        rememberLauncherForActivityResult(ActivityResultContracts.OpenDocumentTree()) { tree ->
            if (tree != null) model.exportSelection(selected, tree, options)
        }
    val export by model.browseSelection.export.collectAsState()
    val enabled = selected.isNotEmpty() && !busy
    val shape = RoundedCornerShape(4.dp)
    val mark: (String, String?) -> Unit = { attribute, value -> model.markSelection(selected, attribute, value) }
    Row(
        (if (wide) Modifier else Modifier.fillMaxWidth())
            .shadow(12.dp, shape)
            .background(MapleColors.tile, shape)
            .border(1.dp, MapleColors.border, shape)
            .heightIn(min = 56.dp)
            .padding(start = 20.dp, end = 4.dp)
            .testTag("browse-selection-bar"),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            if (spelled) "${selected.size} selected" else "${selected.size}",
            Modifier.semantics { text = AnnotatedString("${selected.size} selected") }.padding(end = if (spelled) 12.dp else 0.dp).then(if (wide) Modifier else Modifier.weight(1f)),
            color = MapleColors.ink,
            fontFamily = Lato,
            fontWeight = FontWeight.Bold,
            fontSize = 15.sp,
            letterSpacing = 0.sp,
            maxLines = 1,
        )
        BarMenu("Rate", Icons.Filled.Star, enabled) { close ->
            for (stars in 5 downTo 0)
                BrowseMenuRow(if (stars == 0) "No rating" else plural(stars, "star"), "selection-rate-$stars") {
                    close()
                    mark("xmp:Rating", stars.takeIf { it > 0 }?.toString())
                }
        }
        BarMenu("Flag", Icons.Outlined.Flag, enabled) { close ->
            for ((name, flag) in listOf("Pick" to "pick", "Reject" to "reject", "No flag" to null))
                BrowseMenuRow(name, "selection-flag-${flag ?: "none"}") {
                    close()
                    mark("papp:Flag", flag)
                }
        }
        if (wide) BarText("Move to", "selection-move", onMove, enabled)
        else if (moves) MuiIconButton("Move to", Icons.AutoMirrored.Outlined.DriveFileMove, enabled, testTag = "selection-move", onClick = onMove)
        val merges = enabled && panoramaFrames(selected).isNotEmpty()
        val merge = { model.panorama.begin(selected) }
        if (wide) BarText("Merge Panorama", "selection-panorama", merge, merges)
        else MuiIconButton("Merge Panorama", Icons.Outlined.PanoramaHorizontal, merges, testTag = "selection-panorama", onClick = merge)
        MuiIconButton("Export", Icons.Outlined.IosShare, enabled && export?.running != true) { choosing = true }
        BarText("Done", "browse-selection-cancel", { model.browseSelection.cancel() })
    }
    if (choosing)
        ExportOptionsDialog(
            options,
            onConfirm = {
                options = it
                choosing = false
                destination.launch(null)
            },
            onDismiss = { choosing = false },
        )
}

@Composable
private fun BarText(label: String, tag: String, onClick: () -> Unit, enabled: Boolean = true) =
    TextButton(onClick, Modifier.testTag(tag), enabled) {
        Text(
            label,
            color = if (enabled) MapleColors.ink else MapleColors.muted.copy(alpha = .35f),
            fontFamily = Lato,
            fontWeight = FontWeight.Bold,
            fontSize = 13.sp,
            letterSpacing = 0.sp,
        )
    }

/** Asks for a folder with the system's picker, then moves the checked photos into it. */
@Composable
internal fun rememberMoveSelection(model: MapleViewModel, selected: List<Photo>, from: Uri?): () -> Unit {
    val destination =
        rememberLauncherForActivityResult(ActivityResultContracts.OpenDocumentTree()) { tree ->
            if (tree != null) model.moveSelection(selected, tree)
        }
    return { destination.launch(from) }
}

@Composable
private fun BarMenu(label: String, icon: ImageVector, enabled: Boolean, rows: @Composable (close: () -> Unit) -> Unit) {
    var open by remember { mutableStateOf(false) }
    Box {
        MuiIconButton(label, icon, enabled) { open = true }
        BrowseMenu(open, { open = false }) { rows { open = false } }
    }
}

/** More's rows for the checked photos. */
@Composable
internal fun SelectionMenuRows(
    model: MapleViewModel,
    visible: List<Photo>,
    selected: List<Photo>,
    busy: Boolean,
    canPaste: Boolean,
    onPaste: () -> Unit,
    onMove: () -> Unit,
    close: () -> Unit,
) {
    fun row(action: () -> Unit) = {
        close()
        action()
    }
    BrowseMenuHeading("Selected photos")
    BrowseMenuRow("Select all", "browse-select-all", enabled = visible.isNotEmpty(),
        onClick = row { model.browseSelection.selectAll(visible) })
    BrowseMenuRow("Clear", "browse-select-none", enabled = selected.isNotEmpty(), onClick = row { model.browseSelection.clear() })
    BrowseMenuRow("Paste settings…", "browse-paste-settings", enabled = canPaste, onClick = row(onPaste))
    BrowseMenuRow("Move to…", "browse-move", enabled = selected.isNotEmpty() && !busy, onClick = row(onMove))
    BrowseMenuRow("Merge to Panorama…", "browse-merge-panorama", enabled = !busy && panoramaFrames(selected).isNotEmpty(),
        onClick = row { model.panorama.begin(selected) })
    BrowseMenuDivider()
}

/** An export's progress, which outlives the selection that started it. */
@Composable
internal fun SelectionExportProgress(model: MapleViewModel) {
    val progress = model.browseSelection.export
    val export = progress.collectAsState().value ?: return
    Surface(
        Modifier.fillMaxWidth().padding(8.dp).testTag("browse-export-progress"),
        color = MapleColors.tile, contentColor = MapleColors.ink, shape = RoundedCornerShape(4.dp),
    ) {
        Column(Modifier.padding(12.dp)) {
            val saved = export.done - export.failures.size
            Text("$saved of ${plural(export.total, "photo")} exported" +
                if (export.failures.isEmpty()) "" else " · ${export.failures.size} failed")
            if (export.running) LinearProgressIndicator({ export.done / export.total.toFloat() }, Modifier.fillMaxWidth().padding(top = 8.dp))
            if (export.failures.isNotEmpty())
                Column(Modifier.heightIn(max = 120.dp).verticalScroll(rememberScrollState())) {
                    export.failures.forEach { Text(it, color = MapleColors.error, fontSize = 13.sp, letterSpacing = 0.sp) }
                }
            TextButton(
                { if (export.running) progress.update { it?.copy(running = false) } else progress.value = null },
                Modifier.align(Alignment.End),
            ) {
                Text(if (export.running) "Stop" else "Dismiss")
            }
        }
    }
}
