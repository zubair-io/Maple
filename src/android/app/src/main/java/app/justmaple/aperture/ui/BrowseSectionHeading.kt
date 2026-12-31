package app.justmaple.aperture.ui

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.sp
import app.justmaple.aperture.generated.TransitTokens

/** "sat 7" in Light with "March · 2 · 1 pick" under it in the gutter, or beside it on a phone. A tap folds the day. */
@Composable
internal fun BrowseSectionHeading(section: BrowseSection, beside: Boolean, folded: Boolean, onFold: () -> Unit) {
    val frame =
        Modifier.fillMaxWidth()
            .clickable(role = Role.Button, onClickLabel = if (folded) "Show these photos" else "Hide these photos", onClick = onFold)
            .clearAndSetSemantics {
                heading()
                contentDescription = section.spoken
                stateDescription = if (folded) "Folded" else "Open"
            }
            .testTag("browse-section-${section.id}")
            .alpha(if (folded) TransitTokens.ink_3 else 1f)
    if (beside)
        Column(frame.padding(end = 12.dp)) {
            Name(section.name, large = true)
            Detail(section.detail, small = true, Modifier.padding(top = 4.dp))
        }
    else
        Row(frame.padding(top = 20.dp, bottom = 8.dp), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            Name(section.name, large = false, Modifier.alignByBaseline())
            Detail(section.detail, small = false, Modifier.alignByBaseline())
        }
}

@Composable
private fun Name(text: String, large: Boolean, modifier: Modifier = Modifier) =
    Text(
        text,
        modifier,
        color = MapleColors.ink,
        fontFamily = Lato,
        fontWeight = FontWeight.Light,
        fontSize = if (large) 40.sp else 28.sp,
        lineHeight = if (large) 44.sp else 34.sp,
        letterSpacing = (-.01).em,
        maxLines = 1,
        overflow = TextOverflow.Ellipsis,
    )

@Composable
private fun Detail(text: String, small: Boolean, modifier: Modifier) =
    Text(
        text,
        modifier,
        color = MapleColors.ink.copy(alpha = TransitTokens.ink_2),
        fontFamily = Lato,
        fontSize = if (small) 13.sp else 15.sp,
        lineHeight = if (small) 18.sp else 21.sp,
        letterSpacing = 0.sp,
        maxLines = if (small) 2 else 1,
        overflow = TextOverflow.Ellipsis,
    )
