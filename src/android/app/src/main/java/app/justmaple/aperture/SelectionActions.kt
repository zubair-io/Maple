package app.justmaple.aperture

import android.app.Application
import android.net.Uri
import android.provider.DocumentsContract
import androidx.lifecycle.viewModelScope
import app.justmaple.aperture.data.Photo
import app.justmaple.aperture.data.PhotoExport
import app.justmaple.aperture.data.XmpDocument
import app.justmaple.aperture.ui.ExportOptions
import app.justmaple.aperture.ui.SelectionExport
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** Writes one rating or flag to every checked photo's sidecar, leaving everything else in it alone. */
fun MapleViewModel.markSelection(photos: List<Photo>, attribute: String, value: String?) {
    viewModelScope.launch {
        if (!flush()) return@launch
        val failed =
            photos.mapNotNull { photo ->
                try {
                    withContext(NonCancellable) {
                        val loaded = library.loadSidecar(photo)
                        if (loaded.document.attribute(attribute) != value)
                            library.save(photo, loaded.document.withAttribute(attribute, value), loaded.baseline)
                    }
                    null
                } catch (cancelled: CancellationException) {
                    throw cancelled
                } catch (failure: Exception) {
                    "${photo.name}: ${failure.message ?: "Could not save"}"
                }
            }
        browseSelection.marked()
        if (photos.any { it.uri == state.value.selected?.uri }) reloadSavedEdits()
        if (failed.isNotEmpty())
            report(IllegalStateException("${failed.size} of ${photos.size} photos were not changed.\n${failed.joinToString("\n")}"))
    }
}

/** Develops each photo with its saved edits into [tree], a folder the reader picked; names never replace a file. */
internal fun MapleViewModel.exportSelection(
    photos: List<Photo>,
    tree: Uri,
    options: ExportOptions,
    write: suspend (Photo, XmpDocument, Uri) -> Unit = { photo, document, destination ->
        PhotoExport(getApplication(), library).write(photo, document, destination, xmp = false, options)
    },
) {
    val progress = browseSelection.export
    if (progress.value?.running == true) return
    progress.value = SelectionExport(photos.size)
    viewModelScope.launch {
        if (!flush()) {
            progress.value = null
            return@launch
        }
        val folder = DocumentsContract.buildDocumentUriUsingTree(tree, DocumentsContract.getTreeDocumentId(tree))
        for (photo in photos) {
            if (progress.value?.running != true) break
            val problem =
                try {
                    exportInto(folder, photo, options, write)
                    null
                } catch (cancelled: CancellationException) {
                    throw cancelled
                } catch (failure: Exception) {
                    "${photo.name}: ${failure.message ?: "Could not export"}"
                }
            progress.update { it?.next(problem) }
        }
        progress.update { it?.copy(running = false) }
    }
}

private suspend fun MapleViewModel.exportInto(
    folder: Uri,
    photo: Photo,
    options: ExportOptions,
    write: suspend (Photo, XmpDocument, Uri) -> Unit,
) {
    val resolver = getApplication<Application>().contentResolver
    val document = library.loadSidecar(photo).document
    val destination =
        withContext(Dispatchers.IO) {
            DocumentsContract.createDocument(
                resolver, folder, options.format.mimeType, options.suggestedFileName(photo.name),
            )
        } ?: error("The folder can't be written to")
    try {
        write(photo, document, destination)
    } catch (failure: Exception) {
        withContext(NonCancellable + Dispatchers.IO) {
            runCatching { DocumentsContract.deleteDocument(resolver, destination) }
        }
        throw failure
    }
}
