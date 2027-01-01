package app.justmaple.aperture.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Star
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.*
import app.justmaple.aperture.MapleState
import app.justmaple.aperture.MapleViewModel
import app.justmaple.aperture.data.Photo
import app.justmaple.aperture.data.readHeaderExif
import app.justmaple.aperture.generated.TransitTokens

/** The viewer bar's four sizes from Transit 5.4; mirrors Apple's `PreviewBarLayout`. */
internal enum class PreviewBarLayout(
    val padding: PaddingValues,
    val rowGap: Dp,
    val title: TextUnit,
    val titleLine: TextUnit,
    val frame: DpSize,
    val currentFrame: DpSize,
    val starWidth: Dp,
    val actionGap: Dp,
    val edit: DpSize,
) {
    /** One row. */
    Roomy(PaddingValues(32.dp, 56.dp, 32.dp, 24.dp), 14.dp, 40.sp, 44.sp, DpSize(96.dp, 66.dp), DpSize(100.dp, 88.dp),
        40.dp, 16.dp, DpSize(88.dp, 48.dp)),
    /** The filmstrip on a row above the title and the actions. */
    Tablet(PaddingValues(24.dp, 64.dp, 24.dp, 18.dp), 14.dp, 32.sp, 36.sp, DpSize(72.dp, 52.dp), DpSize(76.dp, 68.dp),
        40.dp, 16.dp, DpSize(88.dp, 48.dp)),
    /** A phone on its side: the tablet's rows, smaller. */
    Short(PaddingValues(16.dp, 64.dp, 16.dp, 14.dp), 12.dp, 28.sp, 32.sp, DpSize(60.dp, 44.dp), DpSize(64.dp, 58.dp),
        40.dp, 4.dp, DpSize(72.dp, 44.dp)),
    /** The actions take a third row. */
    Phone(PaddingValues(16.dp, 64.dp, 16.dp, 14.dp), 10.dp, 28.sp, 32.sp, DpSize(60.dp, 44.dp), DpSize(64.dp, 58.dp),
        44.dp, 4.dp, DpSize(72.dp, 44.dp));

    /** Away from the bar, a wide window's ⋯ would lie across the photo's edge. */
    val holdsMore
        get() = this != Phone

    companion object {
        fun of(width: Dp, height: Dp) =
            when {
                width < 760.dp -> Phone
                height <= 560.dp -> Short
                width < 1100.dp -> Tablet
                else -> Roomy
            }
    }
}

/**
 * The photo's name and camera line, the folder's filmstrip, the stars and Edit, over the foot of the photo.
 * [bleeds] carries the fade under the system bars; [fades] is off where the bar lies beside the photo;
 * [footRoom] is kept clear under it for the path line.
 */
@Composable
internal fun PreviewBar(
    model: MapleViewModel,
    state: MapleState,
    layout: PreviewBarLayout,
    modifier: Modifier = Modifier,
    fades: Boolean = true,
    bleeds: Boolean = false,
    footRoom: Dp = 0.dp,
    more: (@Composable () -> Unit)? = null,
) {
    val photo = state.selected ?: return
    val fade = if (fades) Modifier.footFade(bleeds) else Modifier
    val strip: @Composable (Modifier) -> Unit = { if (state.showFilmstrip) PreviewStrip(model, state, photo, layout, it) }
    val meta: @Composable (Modifier) -> Unit = { PreviewMeta(model, photo, layout, it) }
    Box(modifier.fillMaxWidth().then(fade).padding(bottom = footRoom).padding(layout.padding).testTag("preview-bar")) {
        when (layout) {
            PreviewBarLayout.Roomy ->
                BoxWithConstraints {
                    val metaWidth = maxWidth * .38f
                    Row(horizontalArrangement = Arrangement.spacedBy(28.dp), verticalAlignment = Alignment.Bottom) {
                        meta(Modifier.widthIn(max = metaWidth).padding(bottom = 6.dp))
                        Box(Modifier.weight(1f)) { strip(Modifier) }
                        Actions(model, state, layout, more, Modifier.padding(bottom = 16.dp))
                    }
                }
            PreviewBarLayout.Tablet, PreviewBarLayout.Short ->
                Column(verticalArrangement = Arrangement.spacedBy(layout.rowGap)) {
                    strip(Modifier)
                    Row(horizontalArrangement = Arrangement.spacedBy(16.dp), verticalAlignment = Alignment.Bottom) {
                        meta(Modifier.weight(1f))
                        Actions(model, state, layout, more)
                    }
                }
            PreviewBarLayout.Phone ->
                Column(verticalArrangement = Arrangement.spacedBy(layout.rowGap)) {
                    strip(Modifier)
                    meta(Modifier.fillMaxWidth())
                    Actions(model, state, layout, more, Modifier.fillMaxWidth())
                }
        }
    }
}

@Composable
private fun Modifier.footFade(bleeds: Boolean): Modifier {
    val density = LocalDensity.current
    val direction = LocalLayoutDirection.current
    val insets = WindowInsets.systemBars.union(WindowInsets.displayCutout)
    val left = if (bleeds) insets.getLeft(density, direction).toFloat() else 0f
    val right = if (bleeds) insets.getRight(density, direction).toFloat() else 0f
    val bottom = if (bleeds) insets.getBottom(density).toFloat() else 0f
    val ground = MapleColors.canvas
    return drawBehind {
        drawRect(
            Brush.verticalGradient(
                0f to ground.copy(alpha = 0f),
                .45f to ground.copy(alpha = .55f),
                1f to ground.copy(alpha = .86f),
                endY = size.height,
            ),
            topLeft = Offset(-left, 0f),
            size = Size(size.width + left + right, size.height + bottom),
        )
    }
}

@Composable
private fun PreviewMeta(model: MapleViewModel, photo: Photo, layout: PreviewBarLayout, modifier: Modifier) {
    val locale = LocalConfiguration.current.locales[0]
    var line by remember(photo.key) { mutableStateOf("") }
    LaunchedEffect(photo.key, locale) { line = previewCameraLine(readHeaderExif(model.library, photo), locale) }
    Column(modifier, verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Text(
            photo.name,
            Modifier.testTag("preview-filename"),
            color = MapleColors.ink,
            fontFamily = Lato,
            fontWeight = FontWeight.Light,
            fontSize = layout.title,
            lineHeight = layout.titleLine,
            letterSpacing = (-.01).em,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
        if (line.isNotEmpty())
            Text(
                line,
                Modifier.testTag("preview-camera-line"),
                color = MapleColors.ink.copy(alpha = TransitTokens.ink_2),
                fontFamily = Mono,
                fontSize = 12.sp,
                lineHeight = 16.sp,
                letterSpacing = .02.em,
                maxLines = if (layout == PreviewBarLayout.Phone || layout == PreviewBarLayout.Tablet) 2 else 1,
                overflow = TextOverflow.Ellipsis,
            )
    }
}

@Composable
private fun PreviewStrip(
    model: MapleViewModel,
    state: MapleState,
    current: Photo,
    layout: PreviewBarLayout,
    modifier: Modifier,
) {
    val photos = state.navigationPhotos
    val index = photos.indexOfFirst { it.uri == current.uri }.coerceAtLeast(0)
    val list = rememberLazyListState(initialFirstVisibleItemIndex = index)
    LaunchedEffect(index) {
        val shown = list.layoutInfo.visibleItemsInfo.firstOrNull { it.index == index }
        val whole = shown != null && shown.offset >= 0 && shown.offset + shown.size <= list.layoutInfo.viewportSize.width
        if (!whole) list.animateScrollToItem(index)
    }
    LazyRow(
        modifier.height(layout.currentFrame.height).testTag("photo-filmstrip")
            .semantics { contentDescription = "Photos in this folder" },
        state = list,
        horizontalArrangement = Arrangement.spacedBy(4.dp),
        verticalAlignment = Alignment.Bottom,
    ) {
        items(photos, key = { it.uri.toString() }) { photo ->
            val chosen = photo.uri == current.uri
            val shape = RoundedCornerShape(2.dp)
            PhotoThumbnail(
                photo,
                model.library,
                Modifier.size(if (chosen) layout.currentFrame else layout.frame)
                    .alpha(if (chosen) 1f else .72f)
                    .clip(shape)
                    .clickable { model.open(photo) }
                    .semantics { selected = chosen },
                revision = state.document.original.takeIf { chosen },
                marksPair = false,
                over = if (chosen) Modifier.border(2.dp, MapleColors.ink, shape) else Modifier,
            )
        }
    }
}

@Composable
private fun Actions(
    model: MapleViewModel,
    state: MapleState,
    layout: PreviewBarLayout,
    more: (@Composable () -> Unit)?,
    modifier: Modifier = Modifier,
) {
    Row(
        modifier,
        horizontalArrangement = Arrangement.spacedBy(layout.actionGap),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        PreviewStars(model, state, layout.starWidth)
        if (layout == PreviewBarLayout.Phone) Spacer(Modifier.weight(1f))
        more?.invoke()
        val enabled = state.documentLoaded && !state.loading
        Box(
            Modifier.defaultMinSize(layout.edit.width, layout.edit.height)
                .alpha(if (enabled) 1f else TransitTokens.ink_4)
                .clip(CircleShape)
                .background(MapleColors.ink)
                .clickable(enabled, role = Role.Button, onClick = model::edit)
                .semantics { contentDescription = "Edit" }
                .padding(horizontal = 16.dp),
            Alignment.Center,
        ) {
            Text("Edit", color = MapleColors.background, fontFamily = Lato, fontSize = 16.sp)
        }
    }
}

/** Tapping the current rating clears it. */
@Composable
private fun PreviewStars(model: MapleViewModel, state: MapleState, width: Dp) {
    val rating = state.document.rating
    Row {
        for (star in 1..5) {
            val lit = star <= rating
            Box(
                Modifier.size(width, 44.dp)
                    .clip(RoundedCornerShape(4.dp))
                    .clickable(state.canChangeMetadata, role = Role.Button) {
                        model.attribute("xmp:Rating", if (rating == star) null else star.toString())
                    }
                    .semantics {
                        contentDescription = "Rate $star stars"
                        selected = lit
                    },
                Alignment.Center,
            ) {
                Icon(
                    Icons.Filled.Star,
                    null,
                    Modifier.size(16.dp),
                    tint = MapleColors.ink.copy(alpha = if (lit) 1f else TransitTokens.ink_4),
                )
            }
        }
    }
}
