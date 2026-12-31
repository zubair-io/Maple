package app.justmaple.aperture.data

import android.content.ContentResolver
import android.net.Uri
import android.provider.DocumentsContract
import android.provider.DocumentsContract.Document
import java.io.IOException
import java.util.UUID

/**
 * Moves a photo, its hidden JPEG and its edits to another folder of the same storage.
 * Runs under the sidecar lock. Nothing is ever replaced, and a failed move puts everything back.
 */
internal class PhotoMove(
    private val resolver: ContentResolver,
    private val documents: LocalDocuments,
    private val sidecars: SafSidecars,
) {
    /** Returns every photo that moved: [photo], and those in [selected] that share its edits. */
    fun run(photo: Photo, selected: List<Photo>, destination: Uri): List<Uri> {
        val source = photo.parent ?: error("Only photos in a folder can be moved")
        check(destination.authority == source.authority) { ONE_STORAGE }
        check(DocumentsContract.getDocumentId(destination) != DocumentsContract.getDocumentId(source)) {
            "It is already in that folder"
        }
        val stem = stemKey(photo.name)
        val sharing = selected.filter { it.uri != photo.uri && it.parent == source && stemKey(it.name) == stem }
        (listOf(photo) + sharing).forEach { sidecars.read(it, fresh = true) }
        try {
            val here = documents.list(source, fresh = true)
            val edits = sidecars.find(here, photo.sidecarName)
            val chosen = listOfNotNull(photo, photo.companion) + if (edits != null) sharing else emptyList()
            val moving = chosen.map { wanted ->
                here.singleOrNull { it.uri == wanted.uri } ?: error("${wanted.name} is no longer in this folder")
            }
            if (edits != null)
                (here - moving.toSet()).firstOrNull { isPhoto(it) && stemKey(it.name) == stem }?.let {
                    error("${it.name} has the same edits. Select it too")
                }
            check(moving.all { it.flags and Document.FLAG_SUPPORTS_MOVE != 0 }) { "This storage can't move files" }
            checkRoom(moving, edits != null, documents.list(destination, fresh = true))
            forgetDerivatives(destination, moving)
            transfer(moving, edits, source, destination)
            runCatching { forgetDerivatives(source, moving) }
            return moving.map { it.uri }
        } finally {
            documents.invalidateAll()
        }
    }

    private fun checkRoom(moving: List<LocalDocument>, edited: Boolean, there: List<LocalDocument>) {
        there.firstOrNull { held -> moving.any { it.name.equals(held.name, ignoreCase = true) } }?.let {
            error("That folder already has ${it.name}")
        }
        val stem = stemKey(moving.first().name)
        val sameStem = there.filter { !it.directory && stemKey(it.name) == stem }
        sameStem.firstOrNull { isSidecar(it) || edited && isPhoto(it) }?.let {
            error("That folder has ${it.name}, and the two would share their edits")
        }
    }

    // The edits are copied before the photo moves and removed after it, so an interruption never parts them.
    private fun transfer(moving: List<LocalDocument>, edits: LocalDocument?, source: Uri, destination: Uri) {
        val copied = edits?.let { copy(it, destination) }
        val moved = mutableListOf<Uri>()
        try {
            moving.forEach { moved += move(it.uri, it.name, source, destination) }
            val arrived = documents.list(destination, fresh = true)
            for (photo in moving)
                check(arrived.any { it.name == photo.name && it.size == photo.size }) {
                    "${photo.name} did not arrive unchanged"
                }
        } catch (failure: Exception) {
            try {
                moved.asReversed().forEach { move(it, "The photo", destination, source) }
                copied?.let(::remove)
            } catch (stranded: Exception) {
                failure.addSuppressed(stranded)
                throw IOException("The move stopped halfway and part of the photo is in the other folder", failure)
            }
            throw failure
        }
        if (edits != null)
            try {
                remove(edits.uri)
            } catch (failure: Exception) {
                throw IOException("The photo moved with its edits, but ${edits.name} also stayed behind", failure)
            }
    }

    private fun move(uri: Uri, name: String, from: Uri, to: Uri): Uri {
        val moved =
            try {
                DocumentsContract.moveDocument(resolver, uri, from, to)
            } catch (failure: Exception) {
                throw IOException("$name could not be moved. $ONE_STORAGE", failure)
            } ?: error("$name could not be moved. $ONE_STORAGE")
        return DocumentsContract.buildDocumentUriUsingTree(to, DocumentsContract.getDocumentId(moved))
    }

    private fun copy(edits: LocalDocument, destination: Uri): Uri {
        val bytes = bytes(edits.uri)
        val staged =
            DocumentsContract.createDocument(
                resolver, destination, "application/rdf+xml", ".maple-${UUID.randomUUID()}.xmp",
            ) ?: error("That folder can't be written to")
        var current = staged
        try {
            resolver.openOutputStream(staged, "wt")?.use { it.write(bytes) } ?: error("The edits can't be written")
            current = DocumentsContract.renameDocument(resolver, staged, edits.name) ?: error("The edits can't be named")
            check(sidecars.find(documents.list(destination, fresh = true), edits.name)?.name == edits.name) {
                "The edits can't be named"
            }
            check(bytes(current).contentEquals(bytes)) { "The edits did not arrive unchanged" }
            return current
        } catch (failure: Exception) {
            runCatching { remove(current) }.onFailure(failure::addSuppressed)
            throw failure
        }
    }

    /** Previews are kept by name, so one left by an earlier photo of this name would be shown for the new one. */
    private fun forgetDerivatives(folder: Uri, photos: List<LocalDocument>) {
        val maple = documents.list(folder, fresh = true).singleOrNull { it.directory && it.name == ".maple" } ?: return
        val tiers = documents.list(maple.uri, fresh = true)
        for (tier in SharedCacheTier.entries) {
            val directory = tiers.singleOrNull { it.directory && it.name == tier.directory } ?: continue
            documents.list(directory.uri, fresh = true)
                .filter { held ->
                    photos.any { held.name.startsWith("${it.name}.") || held.name == tier.legacyFilename(it.name) }
                }
                .forEach { remove(it.uri) }
        }
    }

    private fun bytes(uri: Uri) = resolver.openInputStream(uri)?.use { it.readBytes() } ?: error("The edits can't be read")

    private fun remove(uri: Uri) = check(DocumentsContract.deleteDocument(resolver, uri)) { "A file could not be removed" }

    private fun stemKey(name: String) = RawJpegPairing.sidecarKey(name.substringBeforeLast('.'))

    private fun isPhoto(entry: LocalDocument) =
        !entry.directory && RawJpegPairing.extension(entry.name) in PhotoLibrary.EXTENSIONS

    private fun isSidecar(entry: LocalDocument) = RawJpegPairing.extension(entry.name) == "xmp"

    private companion object {
        const val ONE_STORAGE = "Both folders must be on the same storage"
    }
}
