package app.justmaple.aperture

import android.content.Context
import android.net.Uri
import android.os.Bundle
import android.provider.DocumentsContract
import java.io.File

internal class TimingFolders(val fixture: CacheProviderFixture = CacheProviderFixture()) {
    private val context = fixture.context
    val directory = File(context.cacheDir, "cache-provider-fixtures")
    val tree: Uri = DocumentsContract.buildTreeDocumentUri(AUTHORITY, "root")

    fun populate(name: String, count: Int): File {
        val folder = if (name.isEmpty()) directory else File(directory, name).apply { mkdirs() }
        val bytes = fixture.asset("source.dng")
        val modified = System.currentTimeMillis() - 3_600_000
        for (index in 1..count) {
            File(folder, "IMG_%05d.dng".format(index)).apply {
                writeBytes(bytes)
                setLastModified(modified)
            }
        }
        return folder
    }

    fun subtree(name: String): Uri = DocumentsContract.buildTreeDocumentUri(AUTHORITY, "root/$name")

    fun counters(): Counters {
        val state = checkNotNull(fixture.call("cache-test-state"))
        return Counters(
            state.getInt("childQueries"),
            state.getInt("childRows"),
            state.getInt("documentQueries"),
            state.getInt("sidecarReads"),
            state.getStringArrayList("queriesByParent").orEmpty().associate {
                it.substringBeforeLast('=') to it.substringAfterLast('=').toInt()
            },
        )
    }

    data class Counters(
        val childQueries: Int,
        val childRows: Int,
        val documentQueries: Int,
        val sidecarReads: Int,
        val byParent: Map<String, Int>,
    ) {
        operator fun minus(other: Counters) =
            Counters(
                childQueries - other.childQueries,
                childRows - other.childRows,
                documentQueries - other.documentQueries,
                sidecarReads - other.sidecarReads,
                byParent.mapValues { it.value - (other.byParent[it.key] ?: 0) }.filterValues { it != 0 },
            )
    }

    companion object {
        const val AUTHORITY = "app.justmaple.aperture.test.cache-documents"
    }
}

internal object TimingSources {
    private const val LIBRARY = "maple-library"
    private const val BACKUP = "maple-timing-sources-backup"
    private const val SOURCES = "sources"

    private fun preferences(context: Context, name: String) =
        context.getSharedPreferences(name, Context.MODE_PRIVATE)

    /**
     * Keeps the app's own saved folders in a separate file, once:
     * a second call while a backup exists changes nothing, so a run that was killed before [restore]
     * cannot make the next run back up its own timing configuration.
     */
    fun backUp(context: Context) {
        val backup = preferences(context, BACKUP)
        if (backup.getBoolean("present", false)) return
        val edit = backup.edit().putBoolean("present", true)
        preferences(context, LIBRARY).getStringSet(SOURCES, null)?.let { edit.putStringSet(SOURCES, it) }
        check(edit.commit())
    }

    fun restore(context: Context) {
        val backup = preferences(context, BACKUP)
        if (!backup.getBoolean("present", false)) return
        val library = preferences(context, LIBRARY).edit()
        backup.getStringSet(SOURCES, null)?.let { library.putStringSet(SOURCES, it) } ?: library.remove(SOURCES)
        check(library.commit())
        check(backup.edit().clear().commit())
    }

    fun set(context: Context, trees: List<Uri>) {
        backUp(context)
        check(
            preferences(context, LIBRARY)
                .edit()
                .putStringSet(SOURCES, trees.map { it.toString() }.toSet())
                .commit()
        )
    }
}

internal fun Bundle.describe() = keySet().joinToString { "$it=${get(it)}" }
