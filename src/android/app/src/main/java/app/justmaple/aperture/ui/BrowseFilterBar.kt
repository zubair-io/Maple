package app.justmaple.aperture.ui

import androidx.compose.foundation.border
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.Close
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shadow
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.justmaple.aperture.data.Photo
import app.justmaple.aperture.data.PhotoFacts
import app.justmaple.aperture.data.XmpDocument
import app.justmaple.aperture.generated.TransitTokens
import java.time.ZoneOffset

val GRID_COLUMN_TIERS = listOf(1, 2, 3, 4, 5, 7)

/** The Rust grid pinches to more columns than the regular one, which keeps what it is given. */
const val MOST_GRID_COLUMNS = 13

fun nextGridColumnsForPinch(current: Int, zoom: Float): Int {
    val tiers = GRID_COLUMN_TIERS
    val clamped = current.coerceIn(tiers.first(), tiers.last())
    return when {
        zoom >= 1.2f -> tiers.lastOrNull { it < clamped } ?: tiers.first()
        zoom <= 0.85f -> tiers.firstOrNull { it > clamped } ?: tiers.last()
        else -> clamped
    }
}

fun flagToPick(flag: String?): Int =
    when (flag) {
        "pick" -> 1
        "reject" -> -1
        else -> 0
    }

fun pickToFlag(pick: Int): String? =
    when (pick) {
        1 -> "pick"
        -1 -> "reject"
        else -> null
    }

enum class BrowseFilter(val label: String, val testTag: String) {
    All("All", "grid-filter-all"),
    Picks("Picks", "grid-filter-picks"),
    Unrejected("Unrejected", "grid-filter-unrejected"),
    ThreePlus("3+ ★", "grid-filter-3plus"),
    FourPlus("4+ ★", "grid-filter-4plus"),
}

/** [startsHigh]: the best or newest first, until the reader turns the sort around. */
enum class BrowseSort(val label: String, val startsHigh: Boolean = false) {
    Captured("Capture time"),
    Name("Name"),
    Rating("Rating", startsHigh = true),
    Size("Size", startsHigh = true),
    Changed("Changed", startsHigh = true),
}

data class PhotoCulling(val pick: Int = 0, val rating: Int = 0, val edited: Boolean = false) {
    fun matches(filter: BrowseFilter): Boolean =
        when (filter) {
            BrowseFilter.All -> true
            BrowseFilter.Picks -> pick == 1
            BrowseFilter.Unrejected -> pick >= 0
            BrowseFilter.ThreePlus -> rating >= 3
            BrowseFilter.FourPlus -> rating >= 4
        }
}

fun cullingOf(document: XmpDocument): PhotoCulling =
    PhotoCulling(flagToPick(document.attribute("papp:Flag")), document.rating, !document.isBlank)

internal fun applyBrowseCulling(
    photos: List<Photo>,
    culling: Map<String, PhotoCulling>,
    filter: BrowseFilter,
    sort: BrowseSort,
    facts: Map<String, PhotoFacts> = emptyMap(),
    descending: Boolean = sort.startsHigh,
): List<Photo> {
    fun marks(photo: Photo) = culling[photo.uri.toString()] ?: PhotoCulling()
    val kept = if (filter == BrowseFilter.All) photos else photos.filter { marks(it).matches(filter) }
    val names = kept.associate { it.uri to it.name.lowercase() }
    val byName = compareBy<Photo> { names.getValue(it.uri) }
    fun <T : Comparable<T>> by(value: (Photo) -> T?): Comparator<Photo> {
        val way = if (descending) reverseOrder<T>() else naturalOrder()
        return compareBy(nullsLast(way), value).then(byName)
    }
    return kept.sortedWith(
        when (sort) {
            BrowseSort.Captured -> by { photo -> facts[photo.uri.toString()]?.captured?.toEpochSecond(ZoneOffset.UTC) }
            BrowseSort.Name -> if (descending) byName.reversed() else byName
            BrowseSort.Rating -> by { marks(it).rating }
            BrowseSort.Size -> by { it.size }
            BrowseSort.Changed -> by { it.modified }
        }
    )
}

/** The filter's quick choices, in a row that shows while the field is in use. */
@Composable
internal fun BrowseFilterChips(filter: BrowseFilter, onFilter: (BrowseFilter) -> Unit, modifier: Modifier = Modifier) {
    Row(
        modifier.fillMaxWidth().horizontalScroll(rememberScrollState()),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        BrowseFilter.entries.forEach { entry ->
            val chosen = filter == entry
            val edge = if (chosen) Modifier.border(1.dp, MapleColors.active, CircleShape) else Modifier
            Box(
                Modifier.height(44.dp)
                    .selectable(chosen, role = Role.RadioButton) { onFilter(entry) }
                    .testTag(entry.testTag),
                Alignment.Center,
            ) {
                Text(
                    entry.label,
                    edge.padding(horizontal = 14.dp, vertical = 6.dp),
                    color = MapleColors.ink.copy(alpha = if (chosen) 1f else TransitTokens.ink_3),
                    fontFamily = Lato,
                    fontSize = 15.sp,
                )
            }
        }
    }
}

@Composable
fun CullingBadges(pick: Int, rating: Int, modifier: Modifier = Modifier) {
    Row(
        modifier.padding(4.dp),
        horizontalArrangement = Arrangement.spacedBy(4.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (pick == -1)
            Badge(containerColor = MapleColors.error) {
                Text("Rejected", fontSize = 10.sp, modifier = Modifier.padding(horizontal = 2.dp))
            }
        if (rating > 0)
            Text(
                "★ $rating",
                color = MapleColors.star,
                fontSize = 11.sp,
                fontWeight = FontWeight.Bold,
                style = LocalTextStyle.current.copy(shadow = Shadow(Color.Black.copy(alpha = .8f), blurRadius = 6f)),
            )
        if (pick == -1)
            Icon(
                Icons.Outlined.Close,
                "Rejected",
                tint = MapleColors.error,
                modifier = Modifier.size(14.dp),
            )
    }
}
