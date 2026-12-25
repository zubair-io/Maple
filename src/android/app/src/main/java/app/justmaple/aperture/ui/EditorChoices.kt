package app.justmaple.aperture.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.justmaple.aperture.generated.TransitTokens

/** A row of words where one is chosen, marked by the red line under it. */
@Composable
internal fun ChoiceRow(modifier: Modifier = Modifier, content: @Composable RowScope.() -> Unit) {
    Row(
        modifier.fillMaxWidth().horizontalScroll(rememberScrollState()),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(18.dp),
        content = content,
    )
}

/** [modifier] goes on the pressable word, so a tag on it finds the choice. */
@Composable
internal fun ChoiceWord(
    label: String,
    selected: Boolean,
    modifier: Modifier = Modifier,
    changed: Boolean = false,
    enabled: Boolean = true,
    onClick: () -> Unit,
) {
    Box(
        Modifier.height(44.dp).selectable(selected = selected, enabled = enabled, role = Role.Tab, onClick = onClick).then(modifier),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            label,
            Modifier.padding(vertical = 6.dp).underlined(selected).padding(vertical = 4.dp),
            color = MapleColors.ink.copy(alpha = if (selected && enabled) 1f else TransitTokens.ink_3),
            fontFamily = Lato,
            fontSize = 14.sp,
            maxLines = 1,
        )
        if (changed)
            Box(Modifier.align(Alignment.TopEnd).offset(6.dp, 10.dp).size(4.dp).background(MapleColors.changed, CircleShape))
    }
}
