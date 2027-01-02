package app.justmaple.aperture.ui

import android.content.Context
import android.graphics.Bitmap
import android.os.SystemClock
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Canvas
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.drawscope.CanvasDrawScope
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.text.TextMeasurer
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.drawText
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.font.createFontFamilyResolver
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.sp
import app.justmaple.aperture.R
import app.justmaple.aperture.data.NativeBridge
import app.justmaple.aperture.generated.TransitTokens
import java.nio.ByteBuffer
import kotlin.math.ceil
import kotlin.math.roundToInt

/** What a label shows. Equal ones share their picture. */
internal sealed interface GridLabelFace {
    data class FolderTile(val name: String, val count: String) : GridLabelFace

    /** "sat 7" in Light with "March · 2 · 1 pick" under it in the gutter, or beside it on a phone. */
    data class Heading(
        val name: String, val detail: String, val beside: Boolean, val slim: Boolean, val folded: Boolean,
    ) : GridLabelFace
}

/** A day's name or a folder's tile, in dp from the top of the grid's content. */
internal data class GridLabel(val face: GridLabelFace, val x: Float, val y: Float, val width: Float, val height: Float)

/**
 * Has the grid draw what scrolls among its photos. Views over the grid's surface reach the screen a frame before
 * or after it, so in a fast scroll they would lie over the photos.
 */
internal class BrowseGridLabels(private val context: Context) {
    private data class Picture(val face: GridLabelFace, val width: Float, val height: Float, val size: GridSize)

    private val keys = HashMap<Picture, Long>()
    private var labels = emptyList<GridLabel>()
    private var painter: LabelPainter? = null
    private var pixels = ByteBuffer.allocateDirect(0)

    fun show(grid: Long, next: List<GridLabel>, size: GridSize) {
        val scale = GridSize(0f, 0f, size.density, size.fontScale)
        if (next == labels && painter?.size == scale) return
        labels = next
        if (painter?.size != scale) painter = LabelPainter(context, scale)
        val rects = FloatArray(next.size * 4)
        val numbers = LongArray(next.size) { at ->
            val label = next[at]
            floatArrayOf(label.x, label.y, label.width, label.height).copyInto(rects, at * 4)
            val picture = Picture(label.face, label.width, label.height, scale)
            keys.getOrPut(picture) { keys.size.toLong() }
        }
        NativeBridge.gridSetLabels(grid, numbers, rects)
    }

    /** Draws every label on screen, and then some that come next. Returns whether any are left. */
    fun draw(grid: Long): Boolean {
        val end = SystemClock.uptimeMillis() + AHEAD_MILLIS
        while (true) {
            val due = NativeBridge.gridNextLabel(grid, true)
            val id = if (due >= 0) due else NativeBridge.gridNextLabel(grid, false)
            if (id < 0) return false
            if (due < 0 && SystemClock.uptimeMillis() >= end) return true
            if (!draw(grid, id)) return false
        }
    }

    private fun draw(grid: Long, id: Int): Boolean {
        val picture = painter?.paint(labels.getOrNull(id) ?: return false) ?: return false
        if (pixels.capacity() < picture.byteCount) pixels = ByteBuffer.allocateDirect(picture.byteCount)
        pixels.clear()
        picture.copyPixelsToBuffer(pixels)
        return NativeBridge.gridSetLabel(grid, id, picture.width, picture.height, pixels).also { picture.recycle() }
    }

    fun forget() {
        labels = emptyList()
        painter = null
        keys.clear()
    }

    private companion object {
        const val AHEAD_MILLIS = 2L
    }
}

/** Draws labels with the text engine the rest of the screen uses. */
private class LabelPainter(context: Context, val size: GridSize) {
    private val density = Density(size.density, size.fontScale)
    private val measurer = TextMeasurer(createFontFamilyResolver(context), density, LayoutDirection.Ltr, cacheSize = 0)
    private val folder = checkNotNull(context.getDrawable(R.drawable.nav_folder)).mutate()
        .apply { setTint(MapleColors.active.toArgb()) }

    fun paint(label: GridLabel): Bitmap {
        val width = ceil(label.width * size.density).toInt().coerceAtLeast(1)
        val height = ceil(label.height * size.density).toInt().coerceAtLeast(1)
        val bitmap = Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888)
        val area = Size(width.toFloat(), height.toFloat())
        CanvasDrawScope().draw(density, LayoutDirection.Ltr, Canvas(bitmap.asImageBitmap()), area) {
            when (val face = label.face) {
                is GridLabelFace.FolderTile -> tile(face)
                is GridLabelFace.Heading -> if (face.beside) headingBeside(face) else headingAbove(face)
            }
        }
        return bitmap
    }

    private fun DrawScope.tile(face: GridLabelFace.FolderTile) {
        drawRoundRect(MapleColors.tile, cornerRadius = CornerRadius(4.dp.toPx()))
        val icon = 20.dp.roundToPx()
        val left = 14.dp.roundToPx()
        val top = ((size.height - icon) / 2).roundToInt()
        folder.setBounds(left, top, left + icon, top + icon)
        folder.draw(drawContext.canvas.nativeCanvas)
        val x = (14 + 20 + 12).dp.toPx()
        val room = size.width - x - 14.dp.toPx()
        val name = text(face.name, TextStyle(MapleColors.ink, 15.sp, fontFamily = Lato, letterSpacing = 0.sp, lineHeight = 20.sp), room)
        val count = text(face.count, TextStyle(MapleColors.ink.copy(TransitTokens.ink_3), 11.sp, fontFamily = Mono, lineHeight = 14.sp), room)
        val y = ((size.height - name.size.height - count.size.height) / 2).roundToInt().toFloat()
        drawText(name, topLeft = Offset(x, y))
        drawText(count, topLeft = Offset(x, y + name.size.height))
    }

    private fun DrawScope.headingBeside(face: GridLabelFace.Heading) {
        val room = size.width - 12.dp.toPx()
        val name = text(face.name, name(if (face.slim) 32 else 40, face.folded), room)
        drawText(name)
        drawText(
            text(face.detail, detail(13, 18, face.folded), room, lines = 2),
            topLeft = Offset(0f, name.size.height + 4.dp.toPx()),
        )
    }

    private fun DrawScope.headingAbove(face: GridLabelFace.Heading) {
        val top = 20.dp.toPx()
        val name = text(face.name, name(28, face.folded), size.width)
        drawText(name, topLeft = Offset(0f, top))
        val x = name.size.width + 12.dp.toPx()
        if (x >= size.width) return
        val detail = text(face.detail, detail(15, 21, face.folded), size.width - x)
        drawText(detail, topLeft = Offset(x, top + name.firstBaseline - detail.firstBaseline))
    }

    private fun name(size: Int, folded: Boolean) = TextStyle(
        shade(MapleColors.ink, folded), size.sp, FontWeight.Light, fontFamily = Lato, letterSpacing = (-.01).em,
        lineHeight = (if (size > 28) size + 4 else 34).sp,
    )

    private fun detail(size: Int, line: Int, folded: Boolean) = TextStyle(
        shade(MapleColors.ink.copy(TransitTokens.ink_2), folded), size.sp, fontFamily = Lato, letterSpacing = 0.sp,
        lineHeight = line.sp,
    )

    private fun shade(color: Color, folded: Boolean) =
        if (folded) color.copy(color.alpha * TransitTokens.ink_3) else color

    private fun text(text: String, style: TextStyle, room: Float, lines: Int = 1): TextLayoutResult =
        measurer.measure(text, style, TextOverflow.Ellipsis, softWrap = lines > 1, maxLines = lines,
            constraints = Constraints(maxWidth = room.toInt().coerceAtLeast(0)))
}
