package app.justmaple.aperture.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import app.justmaple.aperture.MapleState
import app.justmaple.aperture.MapleViewModel
import app.justmaple.aperture.PhotoMode
import app.justmaple.aperture.generated.TransitTokens

/** Narrower than this, a photo's path starts at its own folder. */
private val SHORT_BELOW = 760.dp
private val SHADE_HEIGHT = 112.dp

/** The way out of a photo: its folders, its name and, while editing, Editor. */
internal fun photoPath(model: MapleViewModel, state: MapleState, width: Dp): List<PathStep> {
    val above = if (width < SHORT_BELOW) emptyList() else state.folderTrail.dropLast(1)
    val folders = above.map { folder -> PathStep(folder.name) { model.browse(folder) } }
    val open = PathStep(state.folderTrail.lastOrNull()?.name ?: "Photos", model::backToPhotos)
    val photo = PathStep(state.selected?.name.orEmpty(), model::back)
    val editor = PathStep("Editor").takeIf { state.mode == PhotoMode.Edit }
    return folders + listOfNotNull(open, photo, editor)
}

/** The path line under a photo [width] wide. It fades with the editor's other controls while a slider is dragged. */
@Composable
internal fun PhotoPathLine(scene: PhotoScene, width: Dp, modifier: Modifier = Modifier) =
    PathLine(
        photoPath(scene.model, scene.state, width),
        "Back to photos",
        scene.model::backToPhotos,
        modifier.fadingBy(editorFade(scene.rail)).testTag("photo-path-line"),
        before = TransitTokens.ink_2,
    )

/** The path line over the photo itself, on a shade that keeps it readable. */
@Composable
internal fun ShadedPhotoPathLine(scene: PhotoScene, width: Dp, modifier: Modifier = Modifier) =
    Box(modifier.width(width), Alignment.BottomCenter) {
        Spacer(
            Modifier.fillMaxWidth()
                .height(SHADE_HEIGHT)
                .fadingBy(editorFade(scene.rail))
                .background(Brush.verticalGradient(listOf(MapleColors.canvas.copy(alpha = 0f), MapleColors.canvas.copy(alpha = .86f))))
        )
        PhotoPathLine(scene, width)
    }
