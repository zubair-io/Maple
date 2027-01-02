package app.justmaple.aperture.data

import android.content.Context
import android.net.Uri
import android.os.Build
import android.os.ParcelFileDescriptor
import android.system.Os
import android.system.OsConstants
import java.io.File
import java.util.concurrent.atomic.AtomicBoolean
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive

internal data class CachedFolderDerivative(val image: OpenThumbnail, val inserted: Boolean)

/** The folder owns derivatives and is read in place; private files are capability fallbacks. */
internal class FolderDerivativeCache(private val context: Context, listings: LocalDocuments) {
    private val documents = CacheDocuments(context, listings)
    private val folder = File(context.cacheDir, "thumbnails")
    private val mirrorsRetired = AtomicBoolean(false)

    suspend fun load(
        edge: Int,
        snapshot: suspend (fresh: Boolean) -> FolderCacheSource,
        render: suspend (FolderCacheSource, File, SharedCacheTier) -> Unit,
    ): CachedFolderDerivative {
        folder.mkdirs()
        retireMirrors()
        val tier = SharedCacheTier.forEdge(edge)
        repeat(2) {
            currentCoroutineContext().ensureActive()
            val source = snapshot(false)
            currentCoroutineContext().ensureActive()
            val entries = optional {
                documents.directory(source.photo.parent!!, tier, false)?.let { directory ->
                    val listed = documents.entries(directory)
                    if (source.canShare) documents.adoptLegacy(source, tier, directory, listed)
                    else listed
                }
            }
                .orEmpty()
            val entry =
                if (source.canShare) documents.find(entries, tier.filename(source.photo.name))
                else null
            val candidates =
                if (source.canShare)
                    sharedPreviewCandidates(context, documents, source, tier, entries)
                else emptyList()
            var shared: OpenThumbnail? = null
            for (candidate in candidates) {
                currentCoroutineContext().ensureActive()
                val document = candidate.document
                shared = optional {
                    openShared(tier, document.uri, document.size, candidate.format)
                }
                if (shared != null) break
            }
            if (shared != null) {
                val unchanged =
                    try {
                        snapshot(false) == source
                    } catch (failure: Throwable) {
                        shared.close()
                        throw failure
                    }
                if (unchanged) return CachedFolderDerivative(shared, false)
                shared.close()
            }
            currentCoroutineContext().ensureActive()
            val key = "folder-${source.identity}-${tier.edge}"
            val ready = privateFile(key) { temporary -> render(source, temporary, tier) }
            val rendered = ready.image.file!!
            try {
                currentCoroutineContext().ensureActive()
                if (snapshot(false) == source) {
                    val published = optional {
                        ready.image.input.channel.position(0)
                        documents.publish(source, tier, ready.image.input, entry, snapshot)
                    }
                    val inPlace =
                        published?.let { uri ->
                            optional { openShared(tier, uri, rendered.length(), "avif") }
                        }
                    if (inPlace != null) {
                        // The folder now owns these bytes; the private render was only staging.
                        ready.image.close()
                        synchronized(OpenThumbnail.lock) { rendered.delete() }
                        val unchanged =
                            try {
                                snapshot(false) == source
                            } catch (failure: Throwable) {
                                inPlace.close()
                                throw failure
                            }
                        if (unchanged) return CachedFolderDerivative(inPlace, false)
                        inPlace.close()
                        return@repeat
                    }
                    ready.image.input.channel.position(0)
                    if (snapshot(false) == source) return ready
                }
            } catch (failure: Throwable) {
                ready.image.close()
                throw failure
            }
            ready.image.close()
        }
        error("The photo or sidecar changed while loading its preview. Reopen the folder.")
    }

    /** Reads the shared document through its own descriptor; any change while validating fails closed. */
    private suspend fun openShared(
        tier: SharedCacheTier,
        uri: Uri,
        listedSize: Long,
        format: String,
    ): OpenThumbnail {
        check(listedSize in 1..MAX_BYTES) { "Shared derivative size is out of range" }
        val descriptor =
            context.contentResolver.openFileDescriptor(uri, "r")
                ?: error("Shared derivative is unavailable")
        try {
            val opened = Os.fstat(descriptor.fileDescriptor)
            check(OsConstants.S_ISREG(opened.st_mode) && opened.st_size == listedSize) {
                "Shared derivative changed while reading"
            }
            currentCoroutineContext().ensureActive()
            // Validation decodes the file, so a system that can't display it keeps those pixels.
            val decoded =
                if (Build.VERSION.SDK_INT < 31 && format == "avif")
                    NativeBridge.decodeAvif(descriptor.fd, tier.edge)
                else null
            check(decoded != null || NativeBridge.cacheValid(descriptor.fd, tier.edge, format)) {
                "Invalid shared derivative"
            }
            val validated = Os.fstat(descriptor.fileDescriptor)
            check(
                validated.st_dev == opened.st_dev &&
                    validated.st_ino == opened.st_ino &&
                    validated.st_size == opened.st_size &&
                    validated.st_mtim == opened.st_mtim
            ) {
                "Shared derivative changed while reading"
            }
            Os.lseek(descriptor.fileDescriptor, 0, OsConstants.SEEK_SET)
            return OpenThumbnail(null, ParcelFileDescriptor.AutoCloseInputStream(descriptor), decoded)
        } catch (failure: Throwable) {
            descriptor.close()
            throw failure
        }
    }

    /** Earlier builds copied shared files here, and Android 10/11 kept a PNG of each; drop them once. */
    private fun retireMirrors() {
        if (!mirrorsRetired.compareAndSet(false, true)) return
        synchronized(OpenThumbnail.lock) {
            folder
                .listFiles()
                .orEmpty()
                .filter { it.name.startsWith("shared-") || it.name.startsWith("legacy-png-") }
                .forEach { it.delete() }
        }
    }

    private suspend fun privateFile(
        key: String,
        create: suspend (File) -> Unit,
    ): CachedFolderDerivative {
        val file = File(folder, "$key.avif")
        synchronized(OpenThumbnail.lock) {
            if (file.isFile && file.length() > 0) {
                file.setLastModified(System.currentTimeMillis())
                return CachedFolderDerivative(OpenThumbnail(file), false)
            }
        }
        val temporary = File.createTempFile("thumb-", ".avif", folder)
        try {
            create(temporary)
            currentCoroutineContext().ensureActive()
            return synchronized(OpenThumbnail.lock) {
                check(temporary.renameTo(file)) { "Cannot cache shared derivative" }
                CachedFolderDerivative(OpenThumbnail(file), true)
            }
        } finally {
            temporary.delete()
        }
    }

    private suspend fun <T> optional(action: suspend () -> T): T? =
        try {
            action()
        } catch (cancelled: CancellationException) {
            throw cancelled
        } catch (_: Exception) {
            null
        }

    companion object {
        private const val MAX_BYTES = 32L * 1024 * 1024
    }
}
