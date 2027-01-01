package app.justmaple.aperture.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.outlined.KeyboardArrowRight
import androidx.compose.material.icons.outlined.PhotoCamera
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.justmaple.aperture.data.Folder
import app.justmaple.aperture.generated.TransitTokens

internal val PATH_LINE_HEIGHT = 56.dp

/** A place on the path line. The last one is where you are, and isn't pressed. */
internal class PathStep(val name: String, val onOpen: () -> Unit = {})

/** The path along the foot: the camera opens or closes the sources, then each folder down to the open one. */
@Composable
internal fun BrowsePathLine(trail: List<Folder>, onSources: () -> Unit, onFolder: (Folder) -> Unit, modifier: Modifier = Modifier) =
    PathLine(
        trail.map { folder -> PathStep(folder.name) { onFolder(folder) } }.ifEmpty { listOf(PathStep("Photos")) },
        "Sources",
        onSources,
        modifier.background(MapleColors.surface)
            .drawBehind { drawRect(MapleColors.border, size = Size(size.width, 1.dp.toPx())) }
            .testTag("browse-path-line"),
        before = TransitTokens.ink_3,
    )

@Composable
internal fun PathLine(steps: List<PathStep>, cameraLabel: String, onCamera: () -> Unit, modifier: Modifier, before: Float) {
    val scroll = rememberScrollState()
    LaunchedEffect(steps.map { it.name }, scroll.maxValue) { scroll.scrollTo(scroll.maxValue) }
    Row(
        modifier.fillMaxWidth().height(PATH_LINE_HEIGHT).padding(horizontal = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        MuiIconButton(cameraLabel, Icons.Outlined.PhotoCamera, onClick = onCamera)
        Row(Modifier.horizontalScroll(scroll), verticalAlignment = Alignment.CenterVertically) {
            for (step in steps.dropLast(1)) {
                Crumb(
                    step.name,
                    Modifier.clickable(role = Role.Button, onClick = step.onOpen)
                        .semantics { contentDescription = "Open ${step.name}" },
                    alpha = before,
                )
                Icon(
                    Icons.AutoMirrored.Outlined.KeyboardArrowRight,
                    null,
                    Modifier.size(16.dp),
                    tint = MapleColors.ink.copy(alpha = before),
                )
            }
            Crumb(
                steps.last().name,
                Modifier.drawBehind {
                    val line = 2.dp.toPx()
                    drawRect(MapleColors.active, Offset(0f, size.height - line), Size(size.width, line))
                },
                here = true,
            )
        }
    }
}

@Composable
private fun Crumb(name: String, modifier: Modifier, here: Boolean = false, alpha: Float = 1f) =
    Box(modifier.fillMaxHeight().padding(horizontal = 6.dp), Alignment.Center) {
        Text(
            name,
            letterSpacing = 0.sp,
            color = MapleColors.ink.copy(alpha = alpha),
            fontFamily = Lato,
            fontWeight = if (here) FontWeight.Bold else FontWeight.Normal,
            fontSize = 15.sp,
            maxLines = 1,
        )
    }
