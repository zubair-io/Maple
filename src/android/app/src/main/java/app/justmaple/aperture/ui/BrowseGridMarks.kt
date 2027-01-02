package app.justmaple.aperture.ui

import android.content.Context
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Typeface
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.toArgb
import app.justmaple.aperture.R
import app.justmaple.aperture.data.NativeBridge
import app.justmaple.aperture.data.Photo
import app.justmaple.aperture.generated.GridContract.LOOK_CORNER_BITS
import app.justmaple.aperture.generated.GridContract.LOOK_FRAME_BIT
import app.justmaple.aperture.generated.GridContract.LOOK_OPACITY_BIT
import app.justmaple.aperture.generated.GridContract.MARK_HEIGHT
import app.justmaple.aperture.generated.GridContract.MARK_WIDTH
import java.nio.ByteBuffer
import kotlin.math.ceil

/** What the grid draws in the corners of a photo. Each mark has a number; 0 is none. */
internal object GridMarks {
    const val CHECKED = 1
    const val UNCHECKED = 2
    const val EDITED = 3
    const val PAIR = 4
    private const val FIRST_CULLING = 5
    private const val RATINGS = 6
    const val LAST = FIRST_CULLING + 2 * RATINGS - 1

    fun culling(pick: Int, rating: Int): Int {
        val stars = rating.coerceIn(0, RATINGS - 1)
        return when {
            pick == -1 -> FIRST_CULLING + RATINGS + stars
            stars > 0 -> FIRST_CULLING + stars
            else -> 0
        }
    }

    /** As the grid takes it: top left, top right, bottom left and bottom right, the outline, the opacity. */
    fun look(photo: Photo, marks: PhotoCulling, checked: Boolean?): Int {
        val check = when (checked) {
            null -> 0
            true -> CHECKED
            false -> UNCHECKED
        }
        val pair = if (photo.companion != null) PAIR else 0
        val edited = if (marks.edited) EDITED else 0
        val frame = if (checked == true) 1 else 0
        return check or (pair shl LOOK_CORNER_BITS) or
            (culling(marks.pick, marks.rating) shl 2 * LOOK_CORNER_BITS) or (edited shl 3 * LOOK_CORNER_BITS) or
            (frame shl LOOK_FRAME_BIT) or PLAIN
    }

    /** No marks, fully opaque. */
    const val PLAIN = 100 shl LOOK_OPACITY_BIT

    fun upload(grid: Long, context: Context, density: Float, fontScale: Float) {
        val draw = MarkPainter(context, density, fontScale)
        for (number in 1..LAST) {
            val picture = when (number) {
                CHECKED -> draw.check(true)
                UNCHECKED -> draw.check(false)
                EDITED -> draw.dot()
                PAIR -> draw.pair()
                else -> {
                    val at = number - FIRST_CULLING
                    draw.culling(rejected = at >= RATINGS, stars = at % RATINGS) ?: continue
                }
            }
            val pixels = ByteBuffer.allocateDirect(picture.byteCount)
            picture.copyPixelsToBuffer(pixels)
            pixels.rewind()
            NativeBridge.gridSetMark(grid, number, picture.width, picture.height, pixels)
            picture.recycle()
        }
    }
}

/** Draws each mark with the room it keeps from the photo's edge. */
private class MarkPainter(context: Context, private val density: Float, private val fontScale: Float) {
    private val regular = context.resources.getFont(R.font.lato_regular)
    private val bold = context.resources.getFont(R.font.lato_bold)

    fun check(checked: Boolean) = picture(34f, 34f) { canvas ->
        val centre = 8f + 13f
        if (checked) {
            canvas.drawCircle(centre, centre, 13f, fill(MapleColors.active))
            val tick = line(MapleColors.ink, 1.6f)
            canvas.drawLine(centre - 4.8f, centre + .4f, centre - 1.6f, centre + 3.6f, tick)
            canvas.drawLine(centre - 1.6f, centre + 3.6f, centre + 5.2f, centre - 3.6f, tick)
        } else {
            canvas.drawCircle(centre, centre, 13f, fill(Color.Black.copy(alpha = .3f)))
            canvas.drawCircle(centre, centre, 12.25f, line(MapleColors.ink, 1.5f))
        }
    }

    fun dot() = picture(19f, 19f) { it.drawCircle(5f, 5f, 4f, fill(MapleColors.changed)) }

    fun pair(): Bitmap {
        val text = text(MapleColors.text, 8f, regular)
        val width = text.measureText(PAIR_LABEL) + 8f
        val height = text.fontSpacing + 8f
        return picture(width + 4f, height + 4f) { canvas ->
            canvas.drawRoundRect(0f, 4f, width, 4f + height, height / 2f, height / 2f, fill(MapleColors.primaryDim))
            canvas.drawText(PAIR_LABEL, 4f, 8f - text.ascent(), text)
        }
    }

    fun culling(rejected: Boolean, stars: Int): Bitmap? {
        if (!rejected && stars == 0) return null
        val label = text(MapleColors.ink, 10f, regular)
        val star = text(MapleColors.star, 11f, bold).apply {
            setShadowLayer(3f, 0f, 0f, Color.Black.toArgb())
        }
        val badge = if (rejected) label.measureText(REJECTED) + 12f else 0f
        val rating = if (stars > 0) "★ $stars" else ""
        val middle = maxOf(16f, label.fontSpacing, star.fontSpacing) / 2f
        val parts = listOf(badge, star.measureText(rating), if (rejected) CROSS else 0f).filter { it > 0f }
        return picture(4f + parts.sum() + 4f * parts.size, 2 * middle + 4f) { canvas ->
            var x = 4f
            if (rejected) {
                canvas.drawRoundRect(x, 0f, x + badge, 2 * middle, middle, middle, fill(MapleColors.error))
                canvas.drawText(REJECTED, x + 6f, middle - (label.ascent() + label.descent()) / 2f, label)
                x += badge + 4f
            }
            if (stars > 0) {
                canvas.drawText(rating, x, middle - (star.ascent() + star.descent()) / 2f, star)
                x += star.measureText(rating) + 4f
            }
            if (rejected) {
                val cross = line(MapleColors.error, 1.4f)
                canvas.drawLine(x + 3f, middle - 4f, x + 11f, middle + 4f, cross)
                canvas.drawLine(x + 11f, middle - 4f, x + 3f, middle + 4f, cross)
            }
        }
    }

    /** Sizes are in dp; a mark too large for its slot is drawn smaller. */
    private fun picture(width: Float, height: Float, draw: (Canvas) -> Unit): Bitmap {
        val scale = minOf(density, MARK_WIDTH / width, MARK_HEIGHT / height)
        val bitmap = Bitmap.createBitmap(
            ceil(width * scale).toInt().coerceIn(1, MARK_WIDTH), ceil(height * scale).toInt().coerceIn(1, MARK_HEIGHT),
            Bitmap.Config.ARGB_8888)
        draw(Canvas(bitmap).apply { scale(scale, scale) })
        return bitmap
    }

    private fun fill(color: Color) = Paint(Paint.ANTI_ALIAS_FLAG).apply { this.color = color.toArgb() }

    private fun line(color: Color, width: Float) = fill(color).apply {
        style = Paint.Style.STROKE
        strokeWidth = width
        strokeCap = Paint.Cap.ROUND
    }

    private fun text(color: Color, size: Float, face: Typeface) = fill(color).apply {
        textSize = size * fontScale
        typeface = face
        isSubpixelText = true
    }

    private companion object {
        const val CROSS = 14f
        const val PAIR_LABEL = "RAW+JPEG"
        const val REJECTED = "Rejected"
    }
}
