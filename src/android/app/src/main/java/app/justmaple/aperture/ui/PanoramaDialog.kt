package app.justmaple.aperture.ui

import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.DialogProperties
import app.justmaple.aperture.PanoramaMerge
import app.justmaple.aperture.PanoramaState
import app.justmaple.aperture.data.PanoramaStrategy

/** Merge Panorama: how the frames are kept, aligned and laid out, a preview, and the merge itself. */
@Composable
internal fun PanoramaDialog(panorama: PanoramaMerge) {
    val state = panorama.state.collectAsState().value ?: return
    if (state.job != null) KeepScreenOn()
    AlertDialog(
        modifier = Modifier.testTag("panorama-dialog"),
        onDismissRequest = { if (state.job == null) panorama.close() },
        properties = DialogProperties(dismissOnClickOutside = false),
        title = { Text("Merge Panorama") },
        text = {
            Column(Modifier.fillMaxWidth().verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                when {
                    state.saved != null ->
                        Text("Saved as ${state.saved}, beside the first photo.", Modifier.testTag("panorama-saved"))
                    else -> PanoramaForm(panorama, state)
                }
            }
        },
        confirmButton = {
            when {
                state.saved != null -> TextButton(panorama::close, Modifier.testTag("panorama-done")) { Text("Done") }
                state.job == null -> TextButton(panorama::merge, Modifier.testTag("panorama-merge")) { Text("Merge") }
            }
        },
        dismissButton = {
            when {
                state.saved != null -> Unit
                state.job != null ->
                    TextButton(panorama::stop, Modifier.testTag("panorama-stop"), enabled = !state.stopping) { Text("Stop") }
                else -> TextButton(panorama::close, Modifier.testTag("panorama-cancel")) { Text("Cancel") }
            }
        },
        containerColor = MapleColors.surface,
    )
}

@Composable
private fun PanoramaForm(panorama: PanoramaMerge, state: PanoramaState) {
    val choices = state.choices
    val idle = state.job == null
    Text(
        "${plural(state.frames.size, "RAW photo")}, merged in file-name order. This can take several minutes, with Maple " +
            "open. The panorama is saved beside the first photo.",
        color = MapleColors.muted, fontSize = 14.sp,
    )
    state.preview?.let { preview ->
        Image(preview.image.asImageBitmap(), "Panorama preview",
            Modifier.fillMaxWidth().heightIn(max = 220.dp).testTag("panorama-preview"), contentScale = ContentScale.Fit)
        Text(
            if (state.previewed != choices) "The options changed since this preview was made."
            else "The merged panorama will be about ${preview.width} × ${preview.height} pixels.",
            color = MapleColors.muted, fontSize = 13.sp,
        )
    }
    PanoramaChips("Weaker photos", listOf(false to "Keep", true to "Leave out"), choices.dropWeak, idle) {
        panorama.choose(choices.copy(dropWeak = it))
    }
    PanoramaChips("Local alignment", listOf(true to "Mesh", false to "Off"), choices.localAlign, idle) {
        panorama.choose(choices.copy(localAlign = it))
    }
    PanoramaChips("Layout", PanoramaStrategy.entries.map { it to it.label }, choices.strategy, idle) {
        panorama.choose(choices.copy(strategy = it))
    }
    state.problem?.let { Text(it, Modifier.testTag("panorama-problem"), color = MapleColors.error, fontSize = 14.sp) }
    if (idle)
        OutlinedButton(panorama::preview, Modifier.testTag("panorama-preview-build")) {
            Text(if (state.preview == null) "Show a preview" else "Make a new preview")
        }
    else {
        Text(if (state.stopping) "Stopping…" else state.progress.ifEmpty { "Starting" }, Modifier.testTag("panorama-progress"))
        LinearProgressIndicator({ state.fraction }, Modifier.fillMaxWidth())
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun <T> PanoramaChips(title: String, options: List<Pair<T, String>>, chosen: T, enabled: Boolean, onChoose: (T) -> Unit) {
    Text(title)
    FlowRow(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        for ((option, label) in options)
            FilterChip(option == chosen, { onChoose(option) }, { Text(label) }, enabled = enabled)
    }
}

/** A merge runs only while Maple is open, and a sleeping screen would pause it. */
@Composable
private fun KeepScreenOn() {
    val view = LocalView.current
    DisposableEffect(view) {
        view.keepScreenOn = true
        onDispose { view.keepScreenOn = false }
    }
}
