package app.justmaple.aperture.data

/**
 * `papp:LensFrameVersion` (#6836): the framing of a lens-corrected picture. `1` keeps the
 * sensor's frame, whose corrected edges can repeat; `2` zooms in just enough to hide them.
 * raw-core's `LensFrame` reads it.
 */
internal object XmpLensFrame {
    const val KEY = "papp:LensFrameVersion"
    private val LISTS = listOf("papp:LocalAdjustments", "papp:InpaintRemovals")
    private val FULL_FRAME =
        mapOf("crs:CropTop" to 0f, "crs:CropLeft" to 0f, "crs:CropBottom" to 1f, "crs:CropRight" to 1f)

    /** Whether [attribute] places an edit at a position on the picture: a crop or a JSON list. */
    fun placesEdits(attribute: (String) -> String?): Boolean {
        val hasCrop = attribute("crs:HasCrop").equals("True", ignoreCase = true)
        return hasCrop && FULL_FRAME.any { (key, edge) -> (attribute(key)?.toFloatOrNull() ?: edge) != edge } ||
            (attribute("crs:CropAngle")?.toFloatOrNull() ?: 0f) != 0f ||
            LISTS.any { attribute(it)?.trim() !in setOf(null, "", "[]") }
    }
}
