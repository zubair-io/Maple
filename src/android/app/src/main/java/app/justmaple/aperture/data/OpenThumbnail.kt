package app.justmaple.aperture.data

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.os.ParcelFileDescriptor
import java.io.Closeable
import java.io.File
import java.io.FileInputStream

/** The open descriptor keeps bytes readable even when LRU eviction unlinks the path. */
internal class OpenThumbnail(
    val file: File?,
    val input: FileInputStream,
    private val decoded: Bitmap? = null,
) : Closeable {
    constructor(file: File) : this(file, file.inputStream())

    /** Android 10/11 can't decode AVIF, so the core does. */
    fun picture(): Bitmap? =
        decoded
            ?: BitmapFactory.decodeFileDescriptor(input.fd)
            ?: ParcelFileDescriptor.dup(input.fd).use {
                NativeBridge.decodeAvif(it.fd, SharedCacheTier.Preview.edge)
            }

    override fun close() = input.close()

    companion object {
        // All library instances share this process cache. Publication, open and eviction
        // are atomic with respect to each other; rendering and decoding stay concurrent.
        val lock = Any()
    }
}
