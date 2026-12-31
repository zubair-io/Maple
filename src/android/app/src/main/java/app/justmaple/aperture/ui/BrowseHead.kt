package app.justmaple.aperture.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.CheckCircle
import androidx.compose.material.icons.outlined.Close
import androidx.compose.material.icons.outlined.MoreHoriz
import androidx.compose.material.icons.outlined.Search
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.sp
import app.justmaple.aperture.generated.TransitTokens

/** The folder screen's shape: a phone stacks its head and names days above their photos. */
internal data class BrowseLayout(val width: Dp, val short: Boolean) {
    val wide = width >= 560.dp
    val roomy = width >= 900.dp
    val margin = if (roomy) 48.dp else if (wide) 28.dp else 20.dp
    val gutter = if (roomy) 192.dp else if (wide) 136.dp else 0.dp
    val gap = if (wide) 2.dp else 4.dp
}

/** What the head's filter field and chips hold. */
internal data class BrowseQuery(val text: String = "", val filter: BrowseFilter = BrowseFilter.All) {
    val active
        get() = text.isNotBlank() || filter != BrowseFilter.All
}

/** The folder's name in big Light type, one filter field, Select and More, and what the folder holds. */
@Composable
internal fun BrowseHead(
    title: String,
    summary: String,
    layout: BrowseLayout,
    query: BrowseQuery,
    onQuery: (BrowseQuery) -> Unit,
    filters: Boolean,
    selecting: Boolean,
    onSelecting: (() -> Unit)?,
    more: @Composable (close: () -> Unit) -> Unit,
) {
    var focused by remember { mutableStateOf(false) }
    val controls: @Composable (Modifier) -> Unit = { field ->
        if (filters) FilterField(query, onQuery, { focused = it }, field)
        if (onSelecting != null) SelectToggle(selecting, onSelecting)
        MoreMenu(more)
    }
    Column(
        Modifier.fillMaxWidth()
            .padding(horizontal = layout.margin)
            .padding(top = if (layout.wide && !layout.short) 36.dp else 12.dp, bottom = if (layout.wide) 28.dp else 20.dp)
            .testTag("browse-header"),
    ) {
        if (layout.wide)
            Row(verticalAlignment = Alignment.Top) {
                Title(title, layout, Modifier.weight(1f).padding(end = 16.dp))
                Column(
                    Modifier.padding(top = if (layout.roomy && !layout.short) 10.dp else 0.dp),
                    horizontalAlignment = Alignment.End,
                ) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        controls(Modifier.width(if (layout.roomy) 208.dp else 124.dp))
                    }
                    Summary(summary, Modifier.padding(top = 10.dp, end = 12.dp), TextAlign.End)
                }
            }
        else {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Title(title, layout, Modifier.weight(1f))
                if (!filters) controls(Modifier)
            }
            if (filters) Row(
                Modifier.fillMaxWidth().padding(top = 8.dp),
                horizontalArrangement = Arrangement.End,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                controls(Modifier.weight(1f))
            }
            Summary(summary, Modifier.padding(top = 12.dp), TextAlign.Start)
        }
        if (filters && (focused || query.active))
            BrowseFilterChips(query.filter, { onQuery(query.copy(filter = it)) }, Modifier.padding(top = 4.dp))
    }
}

@Composable
private fun Title(title: String, layout: BrowseLayout, modifier: Modifier) {
    val (size, line) =
        when {
            layout.short -> 28.sp to 34.sp
            layout.roomy -> 64.sp to 68.sp
            else -> 40.sp to 44.sp
        }
    Text(
        title,
        modifier.semantics { heading() }.testTag("browse-title"),
        color = MapleColors.ink,
        fontFamily = Lato,
        fontWeight = FontWeight.Light,
        fontSize = size,
        lineHeight = line,
        letterSpacing = (-.015).em,
        maxLines = if (layout.short) 1 else 2,
        overflow = TextOverflow.Ellipsis,
    )
}

@Composable
private fun Summary(text: String, modifier: Modifier, align: TextAlign) =
    Text(
        text,
        modifier.testTag("browse-summary"),
        color = MapleColors.ink.copy(alpha = TransitTokens.ink_3),
        fontFamily = Lato,
        fontSize = 15.sp,
        lineHeight = 21.sp,
        letterSpacing = 0.sp,
        textAlign = align,
        maxLines = 2,
    )

@Composable
private fun FilterField(
    query: BrowseQuery,
    onQuery: (BrowseQuery) -> Unit,
    onFocus: (Boolean) -> Unit,
    modifier: Modifier,
) {
    val focus = LocalFocusManager.current
    BasicTextField(
        query.text,
        { onQuery(query.copy(text = it)) },
        modifier.padding(end = 8.dp).height(44.dp)
            .onFocusChanged { onFocus(it.isFocused) }
            .semantics { contentDescription = "Filter photos by name" }
            .testTag("browse-filter-field"),
        textStyle = TextStyle(MapleColors.ink, 15.sp, fontFamily = Lato),
        singleLine = true,
        cursorBrush = SolidColor(MapleColors.active),
        keyboardOptions = KeyboardOptions(imeAction = ImeAction.Done),
        keyboardActions = KeyboardActions(onDone = { focus.clearFocus() }),
    ) { field ->
        Row(
            Modifier.background(MapleColors.tile, RoundedCornerShape(4.dp)).padding(start = 14.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Icon(Icons.Outlined.Search, null, Modifier.size(18.dp), tint = MapleColors.ink)
            Box(Modifier.weight(1f).padding(horizontal = 10.dp)) {
                if (query.text.isEmpty())
                    Text(
                        "Filter",
                        color = MapleColors.ink.copy(alpha = TransitTokens.ink_4),
                        fontFamily = Lato,
                        fontSize = 15.sp,
                        maxLines = 1,
                    )
                field()
            }
            if (query.text.isNotEmpty())
                MuiIconButton("Clear filter", Icons.Outlined.Close) { onQuery(query.copy(text = "")) }
        }
    }
}

@Composable
private fun SelectToggle(selecting: Boolean, onSelecting: () -> Unit) {
    val ground = if (selecting) MapleColors.active.copy(alpha = .16f) else Color.Transparent
    Box(Modifier.background(ground, CircleShape)) {
        MuiIconButton(
            if (selecting) "Stop selecting" else "Select",
            Icons.Outlined.CheckCircle,
            selected = selecting,
            testTag = "browse-selection-enter",
            onClick = onSelecting,
        )
    }
}

@Composable
private fun MoreMenu(rows: @Composable (close: () -> Unit) -> Unit) {
    var open by remember { mutableStateOf(false) }
    Box {
        MuiIconButton("More", Icons.Outlined.MoreHoriz, testTag = "browse-more") { open = true }
        BrowseMenu(open, { open = false }) { rows { open = false } }
    }
}
