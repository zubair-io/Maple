package app.justmaple.aperture.data

import android.media.ExifInterface
import java.time.LocalDate
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.coroutines.CancellationException

data class PhotoExifMetadata(
    val cameraMake: String? = null,
    val cameraModel: String? = null,
    val lensModel: String? = null,
    val focalLength: String? = null,
    val aperture: String? = null,
    val shutterSpeed: String? = null,
    val iso: String? = null,
    val dimensions: String? = null,
    val captureDate: String? = null,
) {
    val hasAnyExif: Boolean
        get() =
            listOf(
                cameraMake,
                cameraModel,
                lensModel,
                focalLength,
                aperture,
                shutterSpeed,
                iso,
                dimensions,
                captureDate,
            ).any { !it.isNullOrBlank() }

    val captureDay: LocalDate?
        get() = captureDate?.take(10)?.let { runCatching { LocalDate.parse(it) }.getOrNull() }

    val cameraSummary: String?
        get() {
            val make = cameraMake?.trim().orEmpty()
            val model = cameraModel?.trim().orEmpty()
            if (make.isEmpty() && model.isEmpty()) return null
            if (make.isNotEmpty() && model.startsWith(make, ignoreCase = true)) return model
            return listOf(make, model).filter { it.isNotEmpty() }.joinToString(" ")
        }
}

private const val LENS_MODEL_TAG = "LensModel"
private const val PHOTOGRAPHIC_SENSITIVITY_TAG = "PhotographicSensitivity"

suspend fun readPhotoExif(library: PhotoLibrary, photo: Photo): PhotoExifMetadata = withContext(Dispatchers.IO) {
    try {
        readHeaderExif(library, photo).takeIf { it.hasAnyExif }
            ?: library.withSourceMetadata(photo) { file -> file.inputStream().use { parseExif(ExifInterface(it)) } }
    } catch (cancelled: CancellationException) {
        throw cancelled
    } catch (_: Exception) {
        PhotoExifMetadata()
    }
}

/** What the photo's header says, read in place; empty where the provider can't seek in the file. */
internal suspend fun readHeaderExif(library: PhotoLibrary, photo: Photo): PhotoExifMetadata =
    withContext(Dispatchers.IO) { library.peek(photo) { parseExif(ExifInterface(it)) } } ?: PhotoExifMetadata()

private fun parseExif(exif: ExifInterface): PhotoExifMetadata =
    parseExifAttributes(
        mapOf(
            "Make" to exif.getAttribute(ExifInterface.TAG_MAKE),
            "Model" to exif.getAttribute(ExifInterface.TAG_MODEL),
            "LensModel" to exif.getAttribute(LENS_MODEL_TAG),
            "FocalLength" to exif.getAttribute(ExifInterface.TAG_FOCAL_LENGTH),
            "FNumber" to exif.getAttribute(ExifInterface.TAG_F_NUMBER),
            "ExposureTime" to exif.getAttribute(ExifInterface.TAG_EXPOSURE_TIME),
            "Iso" to
                (exif.getAttribute(ExifInterface.TAG_ISO_SPEED_RATINGS)
                    ?: exif.getAttribute(PHOTOGRAPHIC_SENSITIVITY_TAG)),
            "ImageWidth" to exif.getAttribute(ExifInterface.TAG_IMAGE_WIDTH),
            "ImageLength" to exif.getAttribute(ExifInterface.TAG_IMAGE_LENGTH),
            "DateTimeOriginal" to exif.getAttribute(ExifInterface.TAG_DATETIME_ORIGINAL),
        )
    )

fun parseExifAttributes(attrs: Map<String, String?>): PhotoExifMetadata {
    val make = attrs["Make"]?.trim()?.takeIf { it.isNotEmpty() }
    val model = attrs["Model"]?.trim()?.takeIf { it.isNotEmpty() }
    val lens = attrs["LensModel"]?.trim()?.takeIf { it.isNotEmpty() }
    val focal = parseRational(attrs["FocalLength"])?.let { formatNumber(it) + " mm" }
    val aperture = parseRational(attrs["FNumber"])?.let { "ƒ/" + formatNumber(it) }
    val shutter = formatShutter(attrs["ExposureTime"])
    val iso = attrs["Iso"]?.trim()?.split(Regex("[,\\s]+"))?.firstOrNull()?.takeIf { it.isNotEmpty() }
    val width = attrs["ImageWidth"]?.trim()?.toIntOrNull()
    val height = attrs["ImageLength"]?.trim()?.toIntOrNull()
    val dimensions =
        if (width != null && height != null && width > 0 && height > 0) "$width × $height" else null
    val capture = formatExifDate(attrs["DateTimeOriginal"]?.trim())
    return PhotoExifMetadata(make, model, lens, focal, aperture, shutter, iso, dimensions, capture)
}

private fun parseRational(raw: String?): Double? {
    val value = raw?.trim()?.takeIf { it.isNotEmpty() } ?: return null
    val slash = value.indexOf('/')
    return try {
        if (slash < 0) value.toDouble()
        else {
            val num = value.substring(0, slash).toDouble()
            val den = value.substring(slash + 1).toDouble()
            if (den == 0.0) null else num / den
        }
    } catch (_: NumberFormatException) {
        null
    }
}

private fun formatNumber(value: Double): String {
    val rounded = Math.round(value * 10.0) / 10.0
    return if (rounded == Math.floor(rounded)) rounded.toInt().toString() else rounded.toString()
}

private fun formatShutter(raw: String?): String? {
    val value = raw?.trim()?.takeIf { it.isNotEmpty() } ?: return null
    val seconds = parseRational(value) ?: return value
    if (!seconds.isFinite() || seconds <= 0) return value
    val reciprocal = 1.0 / seconds
    val denominator = Math.round(reciprocal)
    return if (seconds < 1.0 && kotlin.math.abs(reciprocal - denominator) <= reciprocal * 1e-6) {
        "1/$denominator s"
    } else {
        "${java.math.BigDecimal.valueOf(seconds).stripTrailingZeros().toPlainString()} s"
    }
}

private fun formatExifDate(raw: String?): String? {
    if (raw.isNullOrEmpty()) return null
    if (raw.length < 10 || raw[4] != ':' || raw[7] != ':') return raw
    return raw.substring(0, 4) + "-" + raw.substring(5, 7) + "-" + raw.substring(8)
}
