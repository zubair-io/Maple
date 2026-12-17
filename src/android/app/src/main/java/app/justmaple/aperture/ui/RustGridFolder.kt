package app.justmaple.aperture.ui

import android.content.Context
import android.graphics.Bitmap
import android.graphics.Canvas
import android.text.Layout
import android.text.StaticLayout
import android.text.TextPaint
import android.text.TextUtils
import androidx.compose.ui.graphics.toArgb
import app.justmaple.aperture.R
import java.nio.ByteBuffer

/** A folder tile for the Rust grid (#6628) at `cell` × `cell`: the folder glyph over the name, as
 * RGBA bytes for the atlas. */
internal fun folderTilePixels(context: Context, name: String, cell: Int): ByteBuffer {
    val tile = Bitmap.createBitmap(cell, cell, Bitmap.Config.ARGB_8888)
    val canvas = Canvas(tile)
    canvas.drawColor(MapleColors.surface.toArgb())
    val glyph = (cell * 0.3f).toInt()
    context.getDrawable(R.drawable.nav_folder)?.mutate()?.apply {
        setTint(MapleColors.primary.toArgb())
        val left = (cell - glyph) / 2
        val top = (cell * 0.4f - glyph / 2f).toInt()
        setBounds(left, top, left + glyph, top + glyph)
        draw(canvas)
    }
    val paint = TextPaint(TextPaint.ANTI_ALIAS_FLAG).apply {
        color = MapleColors.text.toArgb()
        textSize = cell * 0.075f
        typeface = context.resources.getFont(R.font.lato_regular)
    }
    val width = (cell * 0.84f).toInt()
    val label = StaticLayout.Builder.obtain(name, 0, name.length, paint, width)
        .setAlignment(Layout.Alignment.ALIGN_CENTER)
        .setMaxLines(2)
        .setEllipsize(TextUtils.TruncateAt.END)
        .build()
    canvas.save()
    canvas.translate((cell - width) / 2f, cell * 0.62f)
    label.draw(canvas)
    canvas.restore()
    val pixels = ByteBuffer.allocateDirect(cell * cell * 4)
    tile.copyPixelsToBuffer(pixels)
    tile.recycle()
    pixels.rewind()
    return pixels
}
