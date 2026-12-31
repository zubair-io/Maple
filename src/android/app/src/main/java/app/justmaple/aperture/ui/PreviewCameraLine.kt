package app.justmaple.aperture.ui

import android.text.format.DateFormat
import app.justmaple.aperture.data.PhotoExifMetadata
import java.time.LocalDate
import java.time.format.DateTimeFormatter
import java.util.Locale

/** "X-T5 · 23 mm · f/8 · 1/500 · ISO 160 · Saturday 7 March"; facts the photo lacks drop out. */
internal fun previewCameraLine(exif: PhotoExifMetadata, locale: Locale): String =
    listOfNotNull(
            exif.cameraModel ?: exif.cameraMake,
            exif.focalLength,
            exif.aperture?.replace('ƒ', 'f'),
            exif.shutterSpeed?.let { if (it.startsWith("1/")) it.removeSuffix(" s") else it },
            exif.iso?.let { "ISO $it" },
            exif.captureDay?.let { spelled(it, "EEEEdMMMM", locale) },
        )
        .joinToString(" · ")

internal fun spelled(day: LocalDate, skeleton: String, locale: Locale): String =
    day.format(DateTimeFormatter.ofPattern(DateFormat.getBestDateTimePattern(locale, skeleton), locale))
