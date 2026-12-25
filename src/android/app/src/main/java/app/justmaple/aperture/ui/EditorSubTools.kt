package app.justmaple.aperture.ui

import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import app.justmaple.aperture.MapleViewModel
import app.justmaple.aperture.generated.AdjustmentField
import app.justmaple.aperture.generated.AdjustmentFields

enum class HslBand(val label: String, val key: String) {
    Red("Red", "red"),
    Orange("Orange", "orange"),
    Yellow("Yellow", "yellow"),
    Green("Green", "green"),
    Aqua("Aqua", "aqua"),
    Blue("Blue", "blue"),
    Purple("Purple", "purple"),
    Magenta("Magenta", "magenta"),
}

data class WbPreset(val label: String, val temperature: Float?, val tint: Float?, val automatic: Boolean = false, val xmpName: String? = null)

val wbPresets = listOf(
    WbPreset("As Shot", null, null),
    WbPreset("Auto", null, null, automatic = true),
) + app.justmaple.aperture.generated.WhiteBalancePresets.fixed.map {
    WbPreset("${it.name} ${it.temperature.toInt()}K", it.temperature, it.tint, xmpName = it.name)
}

data class EditorSubTool(val id: String, val label: String)

val toneCurveFieldNames =
    listOf(
        "parametric_shadows",
        "parametric_darks",
        "parametric_lights",
        "parametric_highlights",
        "parametric_shadow_split",
        "parametric_midtone_split",
        "parametric_highlight_split",
    )

val toneCurveFields: List<AdjustmentField>
    get() = toneCurveFieldNames.map(AdjustmentFields.byName::getValue)

/** The parametric region and split sliders shape the scene family only, as on iPad. */
fun toneCurveSliders(family: ToneCurveFamily): List<AdjustmentField> =
    if (family == ToneCurveFamily.Scene) toneCurveFields else emptyList()

val geometryFieldNames =
    listOf(
        "perspective_vertical",
        "perspective_horizontal",
        "perspective_rotate",
        "perspective_scale",
        "perspective_aspect",
        "perspective_x",
        "perspective_y",
    )

val geometryFields: List<AdjustmentField>
    get() = geometryFieldNames.map(AdjustmentFields.byName::getValue)

internal const val BASIC = "basic"
internal const val CROP = "crop"

/** The tabs inside a group's panel; a group with only its basic sliders has none. */
fun tabsFor(group: EditorGroup): List<EditorSubTool> =
    when (group) {
        EditorGroup.Light -> emptyList()
        EditorGroup.Color ->
            listOf(
                EditorSubTool(BASIC, "Basic"),
                EditorSubTool("wb", "WB"),
                EditorSubTool("hsl", "HSL"),
                EditorSubTool("bw", "B&W"),
            )
        EditorGroup.Effects ->
            listOf(EditorSubTool(BASIC, "Basic"), EditorSubTool("grade", "Color Grade"))
        EditorGroup.Detail ->
            listOf(
                EditorSubTool(BASIC, "Basic"),
                EditorSubTool("lens", "Lens"),
                EditorSubTool("defringe", "Defringe"),
            )
    }

/** The tools behind More, each opening a panel of its own. */
enum class ExtraTool(val label: String, val group: EditorGroup, val id: String) {
    ToneCurve("Tone Curve", EditorGroup.Light, "curve"),
    FilmLook("Film Look", EditorGroup.Effects, "film"),
    Geometry("Geometry", EditorGroup.Detail, "geometry"),
    Mask("Mask", EditorGroup.Detail, "mask"),
    Heal("Heal", EditorGroup.Detail, "heal"),
    Presets("Presets", EditorGroup.Effects, "presets"),
}

/** [raw]: the photo is a RAW, so RAW-only tools (Heal: `retouch_spots` is raster-restricted) are offered. */
fun extraToolsFor(raw: Boolean): List<ExtraTool> = ExtraTool.entries.filter { raw || it != ExtraTool.Heal }

fun extraToolFor(group: EditorGroup, subTool: String): ExtraTool? =
    ExtraTool.entries.find { it.group == group && it.id == subTool }

/** The rail's entries: the four groups, Crop, and More for the rest. */
enum class RailTool(val label: String, val group: EditorGroup? = null) {
    Light("Light", EditorGroup.Light),
    Color("Color", EditorGroup.Color),
    Effects("Effects", EditorGroup.Effects),
    Detail("Detail", EditorGroup.Detail),
    Crop("Crop"),
    More("More"),
}

fun railToolFor(group: EditorGroup, subTool: String): RailTool =
    when {
        subTool == CROP -> RailTool.Crop
        extraToolFor(group, subTool) != null -> RailTool.More
        else -> RailTool.entries.first { it.group == group }
    }

/** A RAW-only tool falls back to its group's sliders when the photo is not a RAW. */
fun availableSubTool(subTool: String, raw: Boolean): String = if (subTool == "heal" && !raw) BASIC else subTool

/** The canvas authoring overlay a sub-tool arms; arming one snaps the canvas to fit. */
enum class CanvasTool { Mask, Heal }

fun canvasToolFor(editing: Boolean, group: EditorGroup, subTool: String, raw: Boolean): CanvasTool? =
    when {
        !editing || group != EditorGroup.Detail -> null
        subTool == "mask" -> CanvasTool.Mask
        subTool == "heal" && raw -> CanvasTool.Heal
        else -> null
    }

private val bodyOnlySubTools = setOf("wb", "hsl", "presets", CROP, "mask", "heal")

fun fieldsForSubTool(group: EditorGroup, subToolId: String): List<AdjustmentField> =
    when (subToolId) {
        "curve" -> toneCurveFields
        "geometry" -> geometryFields
        in bodyOnlySubTools -> emptyList()
        else -> group.fields.filter { tabOf(it.name) == subToolId }
    }

/** Every field in [EditorGroup.fields] shows under exactly one tab or More tool. */
private fun tabOf(field: String): String =
    when {
        field.startsWith("gray_mixer_") -> "bw"
        field == "film_strength" -> "film"
        field.startsWith("split_tone_") || field.startsWith("color_grade_") -> "grade"
        field.startsWith("lens_correction_") -> "lens"
        field.startsWith("defringe_") -> "defringe"
        field.startsWith("perspective_") -> "geometry"
        else -> BASIC
    }

fun hslBandFields(band: HslBand): List<AdjustmentField> =
    listOf("hue_adjustment_", "saturation_adjustment_", "luminance_adjustment_").map {
        AdjustmentFields.byName.getValue(it + band.key)
    }

fun wbPresetEdits(preset: WbPreset): Map<String, Float>? {
    val temperature = preset.temperature
    val tint = preset.tint
    if (temperature == null || tint == null) return null
    return mapOf("temperature" to temperature, "tint" to tint)
}

fun MapleViewModel.applyWbPreset(preset: WbPreset) {
    if (preset.automatic) { autoWhiteBalance(); return }
    val edits = wbPresetEdits(preset)
    if (edits == null) {
        resetFields(listOf("temperature", "tint"))
    } else {
        applyWhiteBalancePreset(requireNotNull(preset.xmpName))
    }
}

@Composable
internal fun WbPresetChips(
    presets: List<WbPreset>,
    onApply: (WbPreset) -> Unit,
    state: app.justmaple.aperture.MapleState,
    modifier: Modifier = Modifier,
) {
    LazyRow(modifier.testTag("wb-presets")) {
        items(presets, key = { it.label }) { preset ->
            FilterChip(
                false,
                { onApply(preset) },
                { Text(if (preset.automatic && state.autoWhiteBalanceInFlight) "Analyzing…" else preset.label) },
                Modifier.padding(end = 8.dp).testTag("wb-preset-${preset.label}"),
                enabled = state.canEdit && (!preset.automatic || (state.values["_raw"] == 1f && !state.autoWhiteBalanceInFlight)),
            )
        }
    }
}

@Composable
internal fun HslBandChips(
    band: HslBand,
    onBand: (HslBand) -> Unit,
    modifier: Modifier = Modifier,
) {
    LazyRow(modifier.testTag("hsl-bands")) {
        items(HslBand.entries, key = { it.key }) { entry ->
            FilterChip(
                entry == band,
                { onBand(entry) },
                { Text(entry.label) },
                Modifier.padding(end = 8.dp).testTag("hsl-band-${entry.key}"),
            )
        }
    }
}
