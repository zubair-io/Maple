package app.justmaple.aperture.ui

import android.content.Context
import android.text.format.DateUtils
import android.text.format.Formatter
import app.justmaple.aperture.data.Photo
import app.justmaple.aperture.data.PhotoFacts
import java.time.LocalDate
import java.time.ZoneOffset
import java.util.Locale

/**
 * "5 photos · 275 MB · 7–8 Mar", "2 of 5 photos · …" while a filter hides some, "No match in 5 photos", or, for a
 * folder of folders, "4 folders · 18 photos inside".
 */
internal fun browseSummary(
    context: Context,
    photos: List<Photo>,
    shown: List<Photo>,
    facts: Map<String, PhotoFacts>,
    folders: Int,
    inside: Int?,
): String {
    if (photos.isEmpty()) {
        if (folders == 0) return "0 photos"
        return listOfNotNull(plural(folders, "folder"), inside?.takeIf { it > 0 }?.let { "${plural(it, "photo")} inside" })
            .joinToString(" · ")
    }
    val all = plural(photos.size, "photo")
    if (shown.isEmpty()) return "No match in $all"
    val size = Formatter.formatShortFileSize(context, shown.sumOf { it.size })
    return listOfNotNull(if (shown.size == photos.size) all else "${shown.size} of $all", size, days(context, shown, facts))
        .joinToString(" · ")
}

/** Null until every photo's day is known. */
private fun days(context: Context, photos: List<Photo>, facts: Map<String, PhotoFacts>): String? {
    val known = photos.map { facts[it.uri.toString()]?.captured?.toLocalDate() ?: return null }
    return dayRange(context, known.min(), known.max())
}

private fun dayRange(context: Context, first: LocalDate, last: LocalDate): String {
    val locale = context.resources.configuration.locales[0]
    val oneYear = first.year == last.year
    val year = if (oneYear) DateUtils.FORMAT_NO_YEAR else DateUtils.FORMAT_SHOW_YEAR
    return DateUtils.formatDateRange(
            context,
            java.util.Formatter(StringBuilder(), locale ?: Locale.getDefault()),
            first.atStartOfDay().toInstant(ZoneOffset.UTC).toEpochMilli(),
            // An end at midnight counts as the day before it.
            last.atTime(12, 0).toInstant(ZoneOffset.UTC).toEpochMilli(),
            DateUtils.FORMAT_SHOW_DATE or DateUtils.FORMAT_ABBREV_MONTH or year,
            "UTC",
        )
        .toString()
}
