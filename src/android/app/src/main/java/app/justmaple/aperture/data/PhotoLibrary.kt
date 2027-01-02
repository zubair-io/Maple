package app.justmaple.aperture.data

import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.net.Uri
import android.os.SystemClock
import android.system.Os
import android.system.OsConstants
import androidx.documentfile.provider.DocumentFile
import java.io.File
import java.io.FileInputStream
import java.io.InputStream
import java.io.OutputStream
import java.io.OutputStreamWriter
import java.io.StringReader
import java.security.MessageDigest
import java.util.concurrent.ConcurrentHashMap
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.Semaphore
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.sync.withPermit
import kotlinx.coroutines.withContext

data class Photo(
    val uri: Uri,
    val name: String,
    val size: Long,
    val modified: Long,
    val parent: Uri?,
    val contentDigest: String? = null,
    val companion: Photo? = null,
) {
    val extension
        get() = name.substringAfterLast('.', "").lowercase()

    val sidecarName
        get() = name.substringBeforeLast('.') + ".xmp"

    val key
        get() = "$uri:$size:$modified" + (contentDigest?.let { ":sha256:$it" } ?: "")
}

data class Folder(val uri: Uri, val name: String)

data class LibraryListing(val folders: List<Folder>, val photos: List<Photo>)

data class LoadedSidecar(val document: XmpDocument, val baseline: String?)

class PhotoLibrary(
    private val context: Context,
    clock: () -> Long = SystemClock::elapsedRealtime,
) {
    private val photoCounts = ConcurrentHashMap<String, Int>()

    private val preferences = context.getSharedPreferences("maple-library", Context.MODE_PRIVATE)
    internal val local = LocalDocuments(context, clock)
    internal val saf = SafSidecars(context, local)
    private val shared = FolderDerivativeCache(context, local)
    internal val tiles =
        ThumbnailTiles(ThumbnailBitmapCache.forDevice(context)) { photo, edge, early ->
            withContext(Dispatchers.IO) {
                thumbnail(photo, edge, early).use {
                    currentCoroutineContext().ensureActive()
                    it.picture()
                }
            }
        }
    internal val facts = PhotoFactsReader(this)
    val sources: List<Folder>
        get() =
            preferences
                .getStringSet("sources", emptySet())
                .orEmpty()
                .mapNotNull { value ->
                    runCatching { DocumentFile.fromTreeUri(context, Uri.parse(value)) }
                        .getOrNull()
                        ?.let { Folder(it.uri, it.name ?: "Folder") }
                }
                .sortedBy { it.name.lowercase() }

    var stackRawJpeg: Boolean
        get() = preferences.getBoolean("stack-raw-jpeg", true)
        set(value) = preferences.edit().putBoolean("stack-raw-jpeg", value).apply()

    fun remember(uri: Uri) {
        context.contentResolver.takePersistableUriPermission(
            uri,
            Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_GRANT_WRITE_URI_PERMISSION,
        )
        preferences
            .edit()
            .putStringSet(
                "sources",
                preferences.getStringSet("sources", emptySet()).orEmpty() + uri.toString(),
            )
            .apply()
    }

    suspend fun list(folder: Uri): LibraryListing =
        withContext(Dispatchers.IO) {
            local.invalidate(folder)
            val entries = local.list(folder, fresh = true)
            LibraryListing(
                entries
                    .filter { it.directory && !it.name.startsWith(".") }
                    .map { Folder(it.uri, it.name) }
                    .sortedBy { it.name.lowercase() },
                photosIn(folder, entries),
            )
        }

    private fun photosIn(folder: Uri, entries: List<LocalDocument>): List<Photo> =
        entries
            .filter { !it.directory && it.name.substringAfterLast('.', "").lowercase() in EXTENSIONS }
            .map { Photo(it.uri, it.name, it.size, it.modified, folder) }
            .sortedBy { it.name.lowercase() }
            .let { if (stackRawJpeg) RawJpegPairing.fold(it) else it }

    /** How many photos the folder itself shows, without touching the open folder's listing. */
    suspend fun photoCount(folder: Uri): Int =
        withContext(Dispatchers.IO) { photosIn(folder, local.recent(folder)).size }
            .also { photoCounts[folder.toString()] = it }

    /** What [photoCount] last found in those of [folders] that were counted. */
    fun knownPhotoCounts(folders: List<Folder>): Map<String, Int> =
        buildMap { for (folder in folders) folder.uri.toString().let { uri -> photoCounts[uri]?.let { put(uri, it) } } }

    suspend fun folders(folder: Uri): List<Folder> = withContext(Dispatchers.IO) { local.folders(folder) }

    suspend fun single(uri: Uri): Photo =
        withContext(Dispatchers.IO) {
            val document =
                if (uri.scheme == "file")
                    DocumentFile.fromFile(File(uri.path ?: error("Missing photo path")))
                else DocumentFile.fromSingleUri(context, uri) ?: error("Photo is unavailable")
            val displayName = document.name ?: "Photo"
            val inferred =
                context.contentResolver
                    .getType(uri)
                    ?.takeIf { it.startsWith("image/") }
                    ?.substringAfterLast('-')
                    ?.substringAfter('/')
                    ?.let { if (it == "dcraw") "raw" else it }
                    ?.takeIf { it in EXTENSIONS }
            val name =
                if (!displayName.contains('.') && inferred != null) "$displayName.$inferred"
                else displayName
            require(name.substringAfterLast('.', "").lowercase() in EXTENSIONS) {
                "Maple cannot open $name. Choose a supported photo format."
            }
            val folder = File(context.cacheDir, "originals").apply { mkdirs() }
            val temporary = File.createTempFile("import-", ".tmp", folder)
            try {
                val hash = MessageDigest.getInstance("SHA-256")
                context.contentResolver.openInputStream(uri)?.use { input ->
                    temporary.outputStream().use { output ->
                        val buffer = ByteArray(64 * 1024)
                        while (true) {
                            currentCoroutineContext().ensureActive()
                            val count = input.read(buffer)
                            if (count < 0) break
                            output.write(buffer, 0, count)
                            hash.update(buffer, 0, count)
                        }
                    }
                } ?: error("Read permission was revoked for $name")
                val photo =
                    Photo(
                        uri,
                        name,
                        temporary.length(),
                        document.lastModified(),
                        null,
                        hash.digest().joinToString("") { "%02x".format(it) },
                    )
                val staged = singleSnapshot(photo, folder)
                originals.withLock {
                    check(temporary.renameTo(staged)) { "Could not stage $name" }
                    staged.setLastModified(System.currentTimeMillis())
                    trimCache(folder, 512L * 1024 * 1024, setOf(staged))
                }
                photo
            } finally {
                temporary.delete()
            }
        }

    private fun singleSnapshot(photo: Photo, folder: File): File {
        val identity =
            if (photo.extension in setOf("heic", "heif", "avif")) "single-input:${photo.key}"
            else photo.key
        return File(folder, "${digest(identity)}.${photo.extension}")
    }

    private suspend fun materialize(photo: Photo, edge: Int?): File =
        withContext(Dispatchers.IO) {
            val folder = File(context.cacheDir, "originals").apply { mkdirs() }
            if (photo.extension !in setOf("heic", "heif", "avif"))
                return@withContext sourceOriginal(photo, folder)
            val file =
                File(folder, "${digest("platform-rgb-v2:${edge ?: "full"}:${photo.key}")}.tiff")
            if (!file.exists()) {
                val source = sourceOriginal(photo, folder)
                val converted = File(folder, "convert-${java.util.UUID.randomUUID()}.tiff")
                try {
                    PlatformRasterStage.write(source, converted, edge)
                    check(converted.renameTo(file)) { "Could not stage ${photo.name}" }
                } finally {
                    converted.delete()
                }
                trimCache(folder, 512L * 1024 * 1024, setOf(source, file))
            }
            file.setLastModified(System.currentTimeMillis())
            file
        }

    private suspend fun sourceOriginal(photo: Photo, folder: File): File {
        val file =
            if (photo.contentDigest != null) singleSnapshot(photo, folder)
            else File(folder, "${digest(photo.key)}.${photo.extension}")
        if (!file.exists()) {
            check(photo.contentDigest == null) {
                "The imported photo cache was cleared. Reopen the photo."
            }
            val temporary = File.createTempFile("import-", ".tmp", folder)
            try {
                context.contentResolver.openInputStream(photo.uri)?.use { input ->
                    temporary.outputStream().use { copyWhileActive(input, it) }
                } ?: error("Read permission was revoked for ${photo.name}")
                check(temporary.renameTo(file)) { "Could not stage ${photo.name}" }
            } finally {
                temporary.delete()
            }
            trimCache(folder, 512L * 1024 * 1024, setOf(file))
        }
        file.setLastModified(System.currentTimeMillis())
        return file
    }

    private suspend fun copyWhileActive(input: InputStream, output: OutputStream) {
        val chunk = ByteArray(COPY_CHUNK_BYTES)
        while (true) {
            currentCoroutineContext().ensureActive()
            val read = input.read(chunk)
            if (read < 0) return
            output.write(chunk, 0, read)
        }
    }

    /** Reads the start of the photo in place, copying nothing; null when it can't be read that way. */
    internal fun <T> peek(photo: Photo, read: (InputStream) -> T?): T? =
        runCatching {
                context.contentResolver.openAssetFileDescriptor(photo.uri, "r")?.use { opened ->
                    opened.createInputStream().use(read)
                }
            }
            .getOrNull()

    /**
     * Reads the original where it is, copying nothing. Null when [read] has no answer or the provider
     * doesn't serve a regular file, and the caller then needs the private copy.
     */
    internal suspend fun <T : Any> inPlace(photo: Photo, read: suspend (fd: Int) -> T?): T? =
        withContext(Dispatchers.IO) {
            if (photo.contentDigest != null) return@withContext null
            runCatching { context.contentResolver.openFileDescriptor(photo.uri, "r") }
                .getOrNull()
                ?.use { opened ->
                    val regular =
                        runCatching { Os.fstat(opened.fileDescriptor) }
                            .getOrNull()
                            ?.let { OsConstants.S_ISREG(it.st_mode) && it.st_size > 0 } == true
                    if (regular) read(opened.fd) else null
                }
        }

    internal suspend fun <T : Any> rawInPlace(photo: Photo, read: suspend (fd: Int) -> T?): T? =
        if (photo.extension in RawJpegPairing.RAW_EXTENSIONS) inPlace(photo, read) else null

    /** Metadata reads retain the immutable original without creating a full OS-decoded raster. */
    suspend fun <T> withSourceMetadata(photo: Photo, action: suspend (File) -> T): T = originals.withLock {
        val source = withContext(Dispatchers.IO) {
            val folder = File(context.cacheDir, "originals").apply { mkdirs() }
            sourceOriginal(photo, folder)
        }
        action(source)
    }

    suspend fun <T> withOriginal(photo: Photo, action: suspend (File) -> T): T =
        withMaterialized(photo, null, action)

    suspend fun <T> withNativeDetailOriginal(photo: Photo, action: suspend (File) -> T): T = originals.withLock {
        if (photo.extension in setOf("heic", "heif", "avif")) {
            withContext(Dispatchers.IO) {
                val source = sourceOriginal(photo, File(context.cacheDir, "originals").apply { mkdirs() })
                val bounds = android.graphics.BitmapFactory.Options().apply { inJustDecodeBounds = true }
                android.graphics.BitmapFactory.decodeFile(source.path, bounds)
                check(NativeBridge.platformNativeDetailFits(bounds.outWidth, bounds.outHeight, source.length())) {
                    "Native detail raster exceeds the decode memory budget"
                }
            }
        }
        action(materialize(photo, null))
    }

    suspend fun <T> withPreview(photo: Photo, edge: Int, action: suspend (File) -> T): T =
        withMaterialized(photo, edge, action)

    private suspend fun <T> withMaterialized(
        photo: Photo,
        edge: Int?,
        action: suspend (File) -> T,
    ): T = originals.withLock {
        val file = materialize(photo, edge)
        action(file)
    }

    /** [early] gets the picture of a photo whose derivative still has to be saved. */
    suspend fun <T> withThumbnail(
        photo: Photo,
        edge: Int = 512,
        early: suspend (Bitmap) -> Unit = {},
        action: suspend (File?, FileInputStream) -> T,
    ): T =
        withContext(Dispatchers.IO) {
            thumbnail(photo, edge, early).use {
                currentCoroutineContext().ensureActive()
                action(it.file, it.input)
            }
        }

    private suspend fun renderDerivative(
        source: FolderCacheSource,
        target: File,
        tier: SharedCacheTier,
        early: suspend (Bitmap) -> Unit,
    ) {
        val xml = source.xml.orEmpty()
        val preview = tier == SharedCacheTier.Preview
        val embedded =
            embeddedReads.withPermit {
                rawInPlace(source.photo) { fd ->
                    runCatching {
                            NativeBridge.embeddedPreview(fd, source.photo.extension, xml, tier.edge)
                        }
                        .getOrNull()
                }
            }
        if (embedded == null) {
            withPreview(source.photo, tier.edge) { input ->
                NativeBridge.sharedDerivative(input.absolutePath, target.absolutePath, xml, preview)
            }
            return
        }
        early(embedded)
        currentCoroutineContext().ensureActive()
        NativeBridge.encodeDerivative(embedded, target.absolutePath, preview)
    }

    private suspend fun thumbnail(
        photo: Photo,
        edge: Int,
        early: suspend (Bitmap) -> Unit,
    ): OpenThumbnail {
        val folder = File(context.cacheDir, "thumbnails").apply { mkdirs() }
        if (photo.parent != null) {
            val result =
                shared.load(edge, { fresh -> folderCacheSource(photo, fresh) }) { source, target, tier ->
                    renderDerivative(source, target, tier, early)
                }
            try {
                if (result.inserted)
                    trimCache(folder, THUMBNAIL_BYTES, setOfNotNull(result.image.file))
                return result.image
            } catch (failure: Throwable) {
                result.image.close()
                throw failure
            }
        }
        val sidecar = readingSidecar(photo) { readSidecar(photo) }
        val file =
            File(
                folder,
                "${digestParts("android-thumb-v4:${photo.key}:$edge:", sidecar.orEmpty())}.jpg",
            )
        val cached =
            synchronized(OpenThumbnail.lock) {
                if (file.isFile) {
                    file.setLastModified(System.currentTimeMillis())
                    OpenThumbnail(file)
                } else null
            }
        if (cached != null) return cached
        val temporary = File.createTempFile("thumb-", ".jpg", folder)
        try {
            withPreview(photo, edge) { input ->
                NativeBridge.thumbnail(
                    input.absolutePath,
                    temporary.absolutePath,
                    sidecar.orEmpty(),
                    edge,
                )
            }
            return synchronized(OpenThumbnail.lock) {
                check(temporary.renameTo(file))
                trimCache(folder, THUMBNAIL_BYTES, setOf(file))
                OpenThumbnail(file)
            }
        } finally {
            temporary.delete()
        }
    }

    private fun privateSidecar(photo: Photo) =
        File(
            File(context.filesDir, "sidecars").apply { mkdirs() },
            // Earlier URI/metadata-only identities remain untouched and unassigned.
            "${digest("private-sidecar-v3:${photo.key}")}.xmp",
        )

    internal fun readSidecar(photo: Photo, fresh: Boolean = false): String? =
        if (photo.parent == null)
            privateSidecar(photo).takeIf { it.exists() }?.let { XmpEncoding.decode(it.readBytes()) }
        else saf.read(photo, fresh)

    internal suspend fun folderCacheSource(photo: Photo, fresh: Boolean = false): FolderCacheSource = readingSidecar(photo) {
        val (xml, entries) =
            if (fresh) saf.readListed(photo) else saf.readRecent(photo) to local.recent(photo.parent!!)
        val original =
            entries.singleOrNull { it.uri == photo.uri && !it.directory }
                ?: error("The photo is no longer in this folder")
        check(original.name == photo.name) {
            "The photo was renamed. Reopen the folder before loading its preview."
        }
        val sidecars = entries.filter { it.name.equals(photo.sidecarName, ignoreCase = true) }
        check(sidecars.size <= 1) { "Multiple sidecars match this photo" }
        val current =
            if (original.modified <= 0L || original.size <= 0L)
                single(photo.uri).copy(parent = photo.parent)
            else photo.copy(size = original.size, modified = original.modified)
        FolderCacheSource(
            current,
            xml,
            sidecars.singleOrNull(),
        )
    }

    internal suspend fun <T> readingSidecar(photo: Photo, read: suspend () -> T): T =
        io.reading({ photo.parent != null && saf.recoveryPending(photo) }) {
            // Only a read that repairs an interrupted save gets here pending, and nothing else can run beside it.
            val repairs = photo.parent != null && saf.recoveryPending(photo)
            try {
                read()
            } finally {
                if (repairs) wasWritten(photo)
            }
        }

    suspend fun loadSidecars(photos: List<Photo>): Map<String, LoadedSidecar> =
        buildMap { scanSidecars(photos, { null }) { photo, scanned -> scanned.loaded?.let { put(photo.uri.toString(), it) } } }

    private fun sidecarId(photo: Photo) =
        if (photo.parent != null)
            "${photo.parent}|${RawJpegPairing.sidecarKey(photo.sidecarName)}"
        else photo.uri.toString()

    internal fun savedHere(photo: Photo) = saves[sidecarId(photo)] ?: 0

    private fun wasWritten(photo: Photo) {
        saves.merge(sidecarId(photo), 1, Int::plus)
    }

    suspend fun loadSidecar(photo: Photo): LoadedSidecar = readingSidecar(photo) {
        withContext(Dispatchers.IO) {
            val xml = readSidecar(photo, fresh = true)
            LoadedSidecar(XmpDocument(xml ?: XmpDocument.EMPTY), xml)
        }
    }

    suspend fun save(photo: Photo, document: XmpDocument, baseline: String?): LoadedSidecar =
        io.exclusive {
            withContext(Dispatchers.IO) {
                wasWritten(photo)
                val xml = document.serialize()
                if (photo.parent != null) saf.save(photo, xml, baseline)
                else {
                    check(readSidecar(photo) == baseline) {
                        "The sidecar changed outside Maple. Reopen the photo before saving."
                    }
                    val target = privateSidecar(photo)
                    val temp = File.createTempFile("sidecar-", ".xmp", target.parentFile)
                    try {
                        temp.writeBytes(XmpEncoding.encode(xml))
                        check(temp.renameTo(target)) { "Could not save sidecar" }
                    } finally {
                        temp.delete()
                    }
                }
                LoadedSidecar(XmpDocument(xml), xml)
            }
        }.also { tiles.cache.drop(photo.uri.toString()) }

    /** Moves the original, so it can't be cancelled halfway. Returns the photos that left their folder. */
    suspend fun move(photo: Photo, selected: List<Photo>, destination: Uri): List<Uri> =
        withContext(NonCancellable + Dispatchers.IO) {
            io.exclusive { PhotoMove(context.contentResolver, local, saf).run(photo, selected, destination) }
        }.onEach { tiles.cache.drop(it.toString()) }

    companion object {
        // Journals and sidecar files are shared by every library instance (#4771).
        // A reader can recover/rename them, so reads and saves need the same lock.
        internal val io = SidecarLock()
        private val saves = ConcurrentHashMap<String, Int>()
        private val originals = Mutex()

        // A camera's full-size preview decodes to hundreds of megabytes before it is scaled down.
        private val embeddedReads = Semaphore(2)

        /** The `cacheDir/thumbnails` budget. */
        const val THUMBNAIL_BYTES = 64L * 1024 * 1024
        private const val COPY_CHUNK_BYTES = 1024 * 1024
        val EXTENSIONS =
            RawJpegPairing.RAW_EXTENSIONS +
                setOf("jpg", "jpeg", "png", "webp", "tif", "tiff", "heic", "heif") +
                if (android.os.Build.VERSION.SDK_INT >= 31) setOf("avif") else emptySet()

        fun digest(value: String): String = digestParts(value)

        internal fun digestParts(vararg parts: String): String {
            val hash = MessageDigest.getInstance("SHA-256")
            val sink =
                object : OutputStream() {
                    override fun write(value: Int) {
                        hash.update(value.toByte())
                    }

                    override fun write(bytes: ByteArray, offset: Int, length: Int) {
                        hash.update(bytes, offset, length)
                    }
                }
            OutputStreamWriter(sink, Charsets.UTF_8).use { writer ->
                for (part in parts) StringReader(part).use { it.copyTo(writer, 4096) }
            }
            return hash.digest().joinToString("") { "%02x".format(it) }
        }
    }
}
