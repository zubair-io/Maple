package app.justmaple.aperture.ui

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import app.justmaple.aperture.*
import app.justmaple.aperture.data.*
import kotlinx.coroutines.CancellationException

/** Reads the checked photos' settings, then lets the reader review what the copied ones would change. */
@Stable
internal class PasteReview(private val model: MapleViewModel) {
    var preparing by mutableStateOf(false)
        private set

    var targets by mutableStateOf(emptyList<Pair<XmpDocument, Boolean>>())
        private set

    var photos by mutableStateOf(emptyList<Photo>())
        private set

    var unread by mutableStateOf<String?>(null)
        private set

    fun close() {
        targets = emptyList()
    }

    suspend fun prepare(selected: List<Photo>) {
        preparing = true
        try {
            if (!model.flush()) return
            val errors = mutableListOf<String>()
            val read = selected.mapNotNull { photo ->
                try {
                    model.library.loadSidecar(photo).document to isRawTransferTarget(photo)
                } catch (failure: Exception) {
                    if (failure is CancellationException) throw failure
                    errors += "${photo.name}: ${failure.message ?: "Could not read sidecar"}"
                    null
                }
            }
            val message = errors.takeIf { it.isNotEmpty() }?.joinToString("\n")
            if (read.isEmpty()) return model.report(IllegalStateException(message ?: "Could not read selection"))
            val selection = model.browseSelection.state.value
            if (!selection.active || selection.ids != selected.map { it.uri.toString() }.toSet()) return
            photos = selected
            unread = message
            targets = read
        } catch (failure: Exception) {
            if (failure is CancellationException) throw failure
            model.report(failure)
        } finally {
            preparing = false
        }
    }
}

@Composable
internal fun PasteReviewDialog(review: PasteReview, copied: CopiedSettings?, model: MapleViewModel) {
    val first = review.targets.firstOrNull()
    if (copied == null || first == null) return
    PasteSettingsDialog(first.first, copied, first.second,
        onPaste = { groups ->
            review.close()
            model.pasteSelection(review.photos, groups, copied)
        }, onDismiss = review::close, targets = review.targets, reviewMessage = review.unread)
}

/** The batch paste's progress, which outlives the selection that started it. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun BatchPasteProgress(model: MapleViewModel) {
    val batch by model.batchSettings.state.collectAsState()
    var failures by remember { mutableStateOf(false) }
    var dismissing by remember { mutableStateOf(false) }
    if (batch.hasJob) {
        Surface(color = MapleColors.raised, shape = RoundedCornerShape(16.dp),
            modifier = Modifier.fillMaxWidth().padding(8.dp).testTag("browse-paste-progress")) {
            Column(Modifier.padding(12.dp)) {
                Text("${batch.completed} saved · ${batch.pending} pending · ${batch.failed} failed")
                if (batch.running) LinearProgressIndicator(Modifier.fillMaxWidth())
                FlowRow {
                    if (batch.running) TextButton(onClick = { model.batchSettings.cancel() }) { Text("Cancel paste") }
                    if (!batch.running && batch.pending > 0)
                        TextButton(onClick = { model.resumeBatchPaste() }) { Text("Resume") }
                    if (!batch.running && batch.failed > 0) {
                        TextButton(onClick = { model.resumeBatchPaste(retryFailed = true) }) { Text("Retry failed") }
                        TextButton(onClick = { failures = true }) { Text("View failures") }
                    }
                    if (!batch.running) TextButton(onClick = {
                        if (batch.pending + batch.failed > 0) dismissing = true else model.dismissBatchPaste()
                    }) { Text("Dismiss batch") }
                }
            }
        }
    }
    if (failures) AlertDialog(onDismissRequest = { failures = false },
        title = { Text("Paste failures") },
        text = { Column(Modifier.verticalScroll(rememberScrollState())) {
            batch.entries.filter { it.error != null }.forEach { Text("${it.photo.name}: ${it.error}") }
        } }, confirmButton = { TextButton(onClick = { failures = false }) { Text("Close") } })
    if (dismissing) AlertDialog(onDismissRequest = { dismissing = false },
        title = { Text("Dismiss this batch?") },
        text = { Text("Pending photos and failed photos will not be retried. Saved sidecars are kept.") },
        confirmButton = { TextButton(onClick = {
            dismissing = false
            model.dismissBatchPaste()
        }) { Text("Dismiss batch") } },
        dismissButton = { TextButton(onClick = { dismissing = false }) { Text("Keep batch") } })
}
