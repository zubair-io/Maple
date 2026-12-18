package app.justmaple.aperture.ui

import android.content.Context
import android.graphics.Bitmap
import android.graphics.Canvas
import android.text.TextPaint
import android.text.TextUtils
import androidx.compose.ui.graphics.toArgb
import app.justmaple.aperture.R
import java.nio.ByteBuffer
import kotlin.math.roundToInt

private const val TILE_WIDTH = 180f
private const val TILE_HEIGHT = 64f
private const val SIDE_PADDING = 14f
private const val ICON_SIZE = 24f
private const val ICON_GAP = 10f
private const val FONT_SIZE = 14f

/** [FolderTile] for the Rust grid (#6628) as RGBA bytes for one `cell` × `cell` atlas slot. The tile
 * fills the top of the slot in its 180 × 64 shape, which is all the grid samples: folder glyph on the
 * left, the name on one line beside it. */
internal fun folderTilePixels(context: Context, name: String, cell: Int): ByteBuffer {
    val scale = cell / TILE_WIDTH
    val rows = (TILE_HEIGHT * scale).roundToInt().coerceIn(1, cell)
    val tile = Bitmap.createBitmap(cell, cell, Bitmap.Config.ARGB_8888)
    val canvas = Canvas(tile)
    canvas.clipRect(0, 0, cell, rows)
    canvas.drawColor(MapleColors.surface.toArgb())
    canvas.scale(scale, scale)
    val middle = rows / scale / 2f
    context.getDrawable(R.drawable.nav_folder)?.mutate()?.apply {
        setTint(MapleColors.primary.toArgb())
        val top = (middle - ICON_SIZE / 2f).roundToInt()
        setBounds(SIDE_PADDING.toInt(), top, (SIDE_PADDING + ICON_SIZE).toInt(), top + ICON_SIZE.toInt())
        draw(canvas)
    }
    val paint = TextPaint(TextPaint.ANTI_ALIAS_FLAG).apply {
        color = MapleColors.text.toArgb()
        textSize = FONT_SIZE
        typeface = context.resources.getFont(R.font.lato_regular)
    }
    val textLeft = SIDE_PADDING + ICON_SIZE + ICON_GAP
    val label = TextUtils.ellipsize(name, paint, TILE_WIDTH - textLeft - SIDE_PADDING, TextUtils.TruncateAt.END)
    val baseline = middle - (paint.descent() + paint.ascent()) / 2f
    canvas.drawText(label, 0, label.length, textLeft, baseline, paint)
    val pixels = ByteBuffer.allocateDirect(cell * cell * 4)
    tile.copyPixelsToBuffer(pixels)
    tile.recycle()
    pixels.rewind()
    return pixels
}
