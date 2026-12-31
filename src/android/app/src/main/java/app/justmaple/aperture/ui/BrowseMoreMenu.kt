package app.justmaple.aperture.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MenuDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.sp
import app.justmaple.aperture.generated.TransitTokens

@Composable
internal fun BrowseMenu(open: Boolean, onDismiss: () -> Unit, rows: @Composable ColumnScope.() -> Unit) =
    DropdownMenu(open, onDismiss, Modifier.widthIn(min = 240.dp), containerColor = MapleColors.tile, content = rows)

@Composable
internal fun BrowseMenuHeading(text: String) =
    Text(
        text.uppercase(),
        Modifier.padding(start = 12.dp, top = 8.dp, bottom = 4.dp).semantics { heading() },
        color = MapleColors.ink.copy(alpha = TransitTokens.ink_3),
        fontFamily = Lato,
        fontWeight = FontWeight.Bold,
        fontSize = 11.sp,
        letterSpacing = .12.em,
    )

/** One menu command; [current] marks the choice in force with a maple dot. */
@Composable
internal fun BrowseMenuRow(
    name: String,
    tag: String,
    current: Boolean? = null,
    detail: String? = null,
    enabled: Boolean = true,
    label: String? = null,
    onClick: () -> Unit,
) =
    DropdownMenuItem(
        text = { Text(name, fontFamily = Lato, fontSize = 15.sp, letterSpacing = 0.sp) },
        onClick = onClick,
        modifier =
            Modifier.testTag(tag).semantics {
                if (current != null) selected = current
                if (label != null) contentDescription = label
            },
        enabled = enabled,
        colors = MenuDefaults.itemColors(textColor = MapleColors.ink),
        trailingIcon = {
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = androidx.compose.ui.Alignment.CenterVertically) {
                if (detail != null)
                    Text(
                        detail,
                        color = MapleColors.ink.copy(alpha = TransitTokens.ink_3),
                        fontFamily = Lato,
                        fontSize = 13.sp,
                        letterSpacing = 0.sp,
                    )
                if (current == true) Box(Modifier.size(6.dp).background(MapleColors.active, CircleShape))
            }
        },
    )

@Composable internal fun BrowseMenuDivider() = HorizontalDivider(Modifier.padding(vertical = 4.dp), color = MapleColors.border)

/** How the photos lie, kept for this folder, and the size they are drawn at. */
@Composable
internal fun BrowseArrangementRows(
    arrangement: BrowseArrangement,
    onArrangement: (BrowseArrangement) -> Unit,
    columns: Int,
    onColumns: (Int) -> Unit,
) {
    BrowseMenuHeading("Group by")
    BrowseGrouping.entries.forEach { grouping ->
        BrowseMenuRow(grouping.label, "browse-group-${grouping.name}", current = grouping == arrangement.grouping) {
            onArrangement(arrangement.copy(grouping = grouping))
        }
    }
    BrowseMenuDivider()
    BrowseMenuHeading("Sort by")
    BrowseSort.entries.forEach { sort ->
        val current = sort == arrangement.sort
        BrowseMenuRow(
            sort.label,
            "browse-sort-${sort.name}",
            current = current,
            detail = (if (arrangement.descending) "Down" else "Up").takeIf { current },
        ) {
            onArrangement(arrangement.sortedBy(sort))
        }
    }
    BrowseMenuDivider()
    BrowseMenuHeading("Size")
    val larger = GRID_COLUMN_TIERS.lastOrNull { it < columns }
    val smaller = GRID_COLUMN_TIERS.firstOrNull { it > columns }
    BrowseMenuRow("Larger", "browse-size-larger", enabled = larger != null, label = "Larger thumbnails") {
        larger?.let(onColumns)
    }
    BrowseMenuRow("Smaller", "browse-size-smaller", enabled = smaller != null, label = "Smaller thumbnails") {
        smaller?.let(onColumns)
    }
}
