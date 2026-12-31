package app.justmaple.aperture.ui

import android.content.Context
import android.net.Uri
import app.justmaple.aperture.data.Photo
import app.justmaple.aperture.data.PhotoFacts
import java.time.LocalDate
import java.util.Locale

internal enum class BrowseGrouping(val label: String) {
    Day("Day"),
    Camera("Camera"),
    Nothing("Nothing"),
}

/** How a folder's photos are grouped and sorted; [reversed] turns the sort's own direction around. */
internal data class BrowseArrangement(
    val grouping: BrowseGrouping = BrowseGrouping.Day,
    val sort: BrowseSort = BrowseSort.Captured,
    val reversed: Boolean = false,
) {
    val descending
        get() = sort.startsHigh != reversed

    /** Picking the current sort again turns it around. */
    fun sortedBy(next: BrowseSort) =
        if (next == sort) copy(reversed = !reversed) else copy(sort = next, reversed = false)
}

/** Each folder keeps its own arrangement on this device. */
internal class BrowseArrangements(context: Context) {
    private val preferences = context.getSharedPreferences("browse-arrangements", Context.MODE_PRIVATE)

    fun of(folder: Uri?): BrowseArrangement {
        val parts = preferences.getString(folder.toString(), null)?.split(',').orEmpty()
        val standard = BrowseArrangement()
        return BrowseArrangement(
            BrowseGrouping.entries.find { it.name == parts.getOrNull(0) } ?: standard.grouping,
            BrowseSort.entries.find { it.name == parts.getOrNull(1) } ?: standard.sort,
            parts.getOrNull(2).toBoolean(),
        )
    }

    fun keep(folder: Uri?, arrangement: BrowseArrangement) =
        preferences.edit()
            .putString(folder.toString(), with(arrangement) { "${grouping.name},${sort.name},$reversed" })
            .apply()
}

/** A run of photos under one heading: [name] in Light, [detail] beside it. */
internal data class BrowseSection(
    val id: String,
    val name: String,
    val detail: String,
    val spoken: String,
    val photos: List<Photo>,
)

/** [photos], already filtered and sorted, under their headings; the undated or unnamed come last. */
internal fun browseSections(
    photos: List<Photo>,
    facts: Map<String, PhotoFacts>,
    culling: Map<String, PhotoCulling>,
    arrangement: BrowseArrangement,
    locale: Locale,
    today: LocalDate = LocalDate.now(),
): List<BrowseSection> {
    if (photos.isEmpty()) return emptyList()
    fun counts(group: List<Photo>): String {
        val picks = group.count { culling[it.uri.toString()]?.pick == 1 }
        val marked = if (picks > 0) plural(picks, "pick") else null
        return listOfNotNull("${group.size}", marked).joinToString(" · ")
    }
    /** Photos whose header hasn't been read yet wait at the end, and take their places as it is. */
    fun rest(group: List<Photo>?, name: String): List<BrowseSection> {
        val (read, unread) = group.orEmpty().partition { it.uri.toString() in facts }
        return listOf(name to read, "Still reading" to unread)
            .filter { it.second.isNotEmpty() }
            .map { (title, some) -> BrowseSection("- $title", title, counts(some), "$title, ${plural(some.size, "photo")}", some) }
    }
    return when (arrangement.grouping) {
        BrowseGrouping.Nothing -> listOf(BrowseSection("all", "", "", "", photos))
        BrowseGrouping.Day -> {
            val byDay = photos.groupBy { facts[it.uri.toString()]?.captured?.toLocalDate() }
            val backwards = arrangement.sort == BrowseSort.Captured && arrangement.descending
            val days = byDay.keys.filterNotNull().sorted().let { if (backwards) it.reversed() else it }
            days.map { day ->
                val group = byDay.getValue(day)
                val sameYear = day.year == today.year
                BrowseSection(
                    day.toString(),
                    "${spelled(day, "EEE", locale).lowercase(locale)} ${day.dayOfMonth}",
                    "${spelled(day, if (sameYear) "LLLL" else "yMMMM", locale)} · ${counts(group)}",
                    "${spelled(day, if (sameYear) "EEEEdMMMM" else "yEEEEdMMMM", locale)}, ${plural(group.size, "photo")}",
                    group,
                )
            } + rest(byDay[null], "No date")
        }
        BrowseGrouping.Camera -> {
            val byCamera = photos.groupBy { facts[it.uri.toString()]?.camera }
            byCamera.keys.filterNotNull().sortedBy { it.lowercase() }.map { camera ->
                val group = byCamera.getValue(camera)
                BrowseSection("camera:$camera", camera, counts(group), "$camera, ${plural(group.size, "photo")}", group)
            } + rest(byCamera[null], "Unknown camera")
        }
    }
}

internal fun plural(count: Int, noun: String) = if (count == 1) "1 $noun" else "$count ${noun}s"
