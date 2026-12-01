package app.justmaple.aperture.data

import java.io.File

private const val EVICTION_TARGET_PERCENT = 90

/** Least-recently-used eviction down to [EVICTION_TARGET_PERCENT] of the limit. */
internal fun trimCache(folder: File, limit: Long, keep: Set<File>) =
    synchronized(OpenThumbnail.lock) {
        val files =
            folder.listFiles().orEmpty().filter {
                it.isFile && !it.name.endsWith(".tmp") && !it.name.startsWith("thumb-")
            }
        if (files.sumOf { it.length() } <= limit) return@synchronized
        val (protected, evictable) = files.sortedByDescending { it.lastModified() }.partition { it in keep }
        val target = limit * EVICTION_TARGET_PERCENT / 100
        var bytes = protected.sumOf { it.length() }
        for (file in evictable) {
            val size = file.length()
            if (bytes + size <= target) bytes += size else file.delete()
        }
    }
