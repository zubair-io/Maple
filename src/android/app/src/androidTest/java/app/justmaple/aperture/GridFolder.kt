package app.justmaple.aperture

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.LinearGradient
import android.graphics.Paint
import android.graphics.Path
import android.graphics.Shader
import android.media.ExifInterface
import app.justmaple.aperture.data.Folder
import java.io.Closeable
import java.io.File

/** A real folder of dated JPEGs in several shapes, each in its own colour. */
internal class GridFolder(count: Int) : Closeable {
    private val fixture = CacheProviderFixture()
    val folder = Folder(fixture.root, "Coast")

    init {
        val directory = File(fixture.context.cacheDir, "cache-provider-fixtures")
        check(File(directory, "photo.dng").delete())
        for (index in 0 until count) {
            val file = File(directory, "IMG_%04d.jpg".format(index))
            val (width, height) = SHAPES[index % SHAPES.size]
            val picture = landscape(width, height, index * 47f % 360f)
            file.outputStream().use { check(picture.compress(Bitmap.CompressFormat.JPEG, 90, it)) }
            picture.recycle()
            ExifInterface(file.path).apply {
                val day = 20 - index / PHOTOS_A_DAY
                setAttribute(ExifInterface.TAG_DATETIME_ORIGINAL, "2026:06:%02d 12:%02d:00".format(day, index % 60))
                saveAttributes()
            }
        }
    }

    private fun landscape(width: Int, height: Int, hue: Float): Bitmap {
        val bitmap = Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888)
        val (w, h) = width.toFloat() to height.toFloat()
        fun color(saturation: Float, value: Float) = Color.HSVToColor(floatArrayOf(hue, saturation, value))
        val sky = Paint().apply {
            shader = LinearGradient(0f, 0f, 0f, h, color(.5f, .7f), color(.25f, .95f), Shader.TileMode.CLAMP)
        }
        val hill = Path().apply {
            moveTo(0f, h * .75f)
            cubicTo(w * .3f, h * .6f, w * .6f, h * .9f, w, h * .7f)
            lineTo(w, h)
            lineTo(0f, h)
            close()
        }
        Canvas(bitmap).apply {
            drawRect(0f, 0f, w, h, sky)
            drawCircle(w * .8f, h * .25f, h * .08f, Paint().apply { color = Color.WHITE })
            drawPath(hill, Paint().apply { color = color(.8f, .35f) })
        }
        return bitmap
    }

    override fun close() = fixture.close()

    private companion object {
        const val PHOTOS_A_DAY = 9
        val SHAPES = listOf(1200 to 800, 800 to 1200, 1600 to 900, 1000 to 1000, 1200 to 800)
    }
}
