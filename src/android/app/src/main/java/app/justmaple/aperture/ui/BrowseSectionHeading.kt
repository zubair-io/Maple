package app.justmaple.aperture.ui

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.*

/** A heading as touch and screen readers find it, over its picture in the grid. A tap folds the day. */
@Composable
internal fun BrowseSectionHeading(section: BrowseSection, folded: Boolean, modifier: Modifier, onFold: () -> Unit) =
    Box(
        modifier
            .clickable(role = Role.Button, onClickLabel = if (folded) "Show these photos" else "Hide these photos", onClick = onFold)
            .semantics {
                heading()
                contentDescription = section.spoken
                stateDescription = if (folded) "Folded" else "Open"
            }
    )
