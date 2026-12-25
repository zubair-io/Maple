package app.justmaple.aperture.ui

import app.justmaple.aperture.generated.AdjustmentFields
import org.junit.Assert.*
import org.junit.Test

class EditorSubToolsTest {
    @Test
    fun everyGroupFieldShowsUnderExactlyOneTabOrExtraTool() {
        for (group in EditorGroup.entries) {
            val places =
                (tabsFor(group).map { it.id } + BASIC).distinct() + ExtraTool.entries.filter { it.group == group }.map { it.id }
            val shown = places.filter { it != "curve" }.flatMap { fieldsForSubTool(group, it) }.map { it.name }
            assertEquals(group.fields.map { it.name }.sorted(), shown.sorted())
        }
    }

    @Test
    fun inspectorDoesNotExposeCurveHslOrTechnicalFieldsAsLooseSliders() {
        val names = EditorGroup.entries.flatMap { it.fields }.map { it.name }
        assertFalse(names.any { it.startsWith("parametric_") })
        assertFalse(names.any { it.contains("_adjustment_") })
        assertFalse(names.any { it.startsWith("wb_") })
        assertFalse(names.contains("capture_sharpening_radius"))
        assertEquals(names.size, names.distinct().size)
    }

    @Test
    fun retainsIosNoiseControlsAndEveryNamedTool() {
        val detail = fieldsForSubTool(EditorGroup.Detail, BASIC).map { it.name }
        assertTrue(detail.containsAll(listOf("nr_luminance", "nr_color", "deep_denoise", "chroma_prefilter")))
        for (group in EditorGroup.entries) {
            assertTrue(fieldsForSubTool(group, BASIC).map { it.name }.containsAll(group.tools.map { it.field }))
        }
    }

    @Test
    fun toneCurveUsesParametricFieldsFromSchema() {
        val fields = fieldsForSubTool(EditorGroup.Light, "curve")
        assertEquals(
            listOf(
                "parametric_shadows",
                "parametric_darks",
                "parametric_lights",
                "parametric_highlights",
                "parametric_shadow_split",
                "parametric_midtone_split",
                "parametric_highlight_split",
            ),
            fields.map { it.name },
        )
        assertEquals(fields.map { it.name }, toneCurveFieldNames)
        for (field in fields) {
            assertSame(AdjustmentFields.byName.getValue(field.name), field)
        }
    }

    @Test
    fun basicSubToolsMirrorExistingGroupSliders() {
        assertEquals(
            EditorGroup.Light.tools.map { it.field },
            fieldsForSubTool(EditorGroup.Light, "basic").map { it.name },
        )
        assertEquals(
            listOf("temperature", "tint", "vibrance", "saturation", "richness"),
            fieldsForSubTool(EditorGroup.Color, "basic").map { it.name },
        )
    }

    @Test
    fun hslCoversEightBandsWithHueSaturationAndLuminance() {
        assertEquals(8, HslBand.entries.size)
        assertEquals(
            listOf("Red", "Orange", "Yellow", "Green", "Aqua", "Blue", "Purple", "Magenta"),
            HslBand.entries.map { it.label },
        )
        val all = HslBand.entries.flatMap(::hslBandFields)
        assertEquals(24, all.size)
        assertEquals(24, all.map { it.name }.distinct().size)
        for (band in HslBand.entries) {
            assertEquals(
                listOf(
                    "hue_adjustment_${band.key}",
                    "saturation_adjustment_${band.key}",
                    "luminance_adjustment_${band.key}",
                ),
                hslBandFields(band).map { it.name },
            )
        }
    }

    @Test
    fun whiteBalancePresetsCoverEightChipsWithFixedKelvinValues() {
        assertEquals(
            listOf(
                "As Shot",
                "Auto",
                "Daylight 5500K",
                "Cloudy 6500K",
                "Shade 7500K",
                "Tungsten 2850K",
                "Fluorescent 3800K",
                "Flash 5500K",
            ),
            wbPresets.map { it.label },
        )
        val kelvin = wbPresets.associate { it.label to it.temperature }
        assertEquals(5500f, kelvin.getValue("Daylight 5500K"))
        assertEquals(6500f, kelvin.getValue("Cloudy 6500K"))
        assertEquals(7500f, kelvin.getValue("Shade 7500K"))
        assertEquals(2850f, kelvin.getValue("Tungsten 2850K"))
        assertEquals(3800f, kelvin.getValue("Fluorescent 3800K"))
        assertEquals(5500f, kelvin.getValue("Flash 5500K"))
    }

    @Test
    fun whiteBalancePresetEditsSetTemperatureAndTint() {
        for (preset in wbPresets.filter { it.temperature != null }) {
            val edits = wbPresetEdits(preset)
            assertNotNull(edits)
            assertEquals(setOf("temperature", "tint"), edits!!.keys)
            assertEquals(preset.temperature, edits.getValue("temperature"))
            assertEquals(preset.tint, edits.getValue("tint"))
            val temperature = AdjustmentFields.byName.getValue("temperature")
            val tint = AdjustmentFields.byName.getValue("tint")
            assertTrue(edits.getValue("temperature") in temperature.minimum..temperature.maximum)
            assertTrue(edits.getValue("tint") in tint.minimum..tint.maximum)
        }
    }

    @Test
    fun asShotAndAutoResetTemperatureAndTint() {
        for (label in listOf("As Shot", "Auto")) {
            val preset = wbPresets.single { it.label == label }
            assertNull(wbPresetEdits(preset))
        }
    }

    @Test
    fun railToolsGroupTheTabsAndMoreHoldsTheRest() {
        assertTrue(tabsFor(EditorGroup.Light).isEmpty())
        assertEquals(listOf("basic", "wb", "hsl", "bw"), tabsFor(EditorGroup.Color).map { it.id })
        assertEquals(listOf("basic", "grade"), tabsFor(EditorGroup.Effects).map { it.id })
        assertEquals(listOf("basic", "lens", "defringe"), tabsFor(EditorGroup.Detail).map { it.id })
        assertEquals(
            listOf("Tone Curve", "Film Look", "Geometry", "Mask", "Heal", "Presets"),
            extraToolsFor(raw = true).map { it.label },
        )
        assertFalse(
            "Repair spots are RAW-only, so a raster photo is not offered Heal",
            ExtraTool.Heal in extraToolsFor(raw = false),
        )
        assertEquals(RailTool.Crop, railToolFor(EditorGroup.Detail, CROP))
        assertEquals(RailTool.More, railToolFor(EditorGroup.Detail, "geometry"))
        assertEquals(RailTool.Color, railToolFor(EditorGroup.Color, "hsl"))
        assertEquals(BASIC, availableSubTool("heal", raw = false))
        assertEquals("heal", availableSubTool("heal", raw = true))
    }

    @Test
    fun onlyMaskAndHealArmTheCanvas() {
        assertEquals(CanvasTool.Heal, canvasToolFor(true, EditorGroup.Detail, "heal", raw = true))
        assertNull(canvasToolFor(true, EditorGroup.Detail, "heal", raw = false))
        assertEquals(CanvasTool.Mask, canvasToolFor(true, EditorGroup.Detail, "mask", raw = false))
        assertNull(canvasToolFor(false, EditorGroup.Detail, "mask", raw = true))
        for (tool in listOf(CROP, "mask", "heal")) assertTrue(fieldsForSubTool(EditorGroup.Detail, tool).isEmpty())
        assertEquals(geometryFieldNames, fieldsForSubTool(EditorGroup.Detail, "geometry").map { it.name })
    }

    @Test
    fun valuesThatGoBothWaysCarryTheirSign() {
        fun shown(field: String, value: Float) = displayValue(AdjustmentFields.byName.getValue(field), value)
        assertEquals("+0.35 EV", shown("exposure", .35f))
        assertEquals("+18", shown("shadows", 18f))
        assertEquals("-18", shown("shadows", -18f))
        assertEquals("0", shown("shadows", 0f))
        assertEquals("5178 K", shown("temperature", 5178f))
        assertEquals("40", shown("sharpen_amount", 40f))
    }
}
