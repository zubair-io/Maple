package app.justmaple.aperture.ui

import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.selection.selectable
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.ExpandMore
import androidx.compose.material.icons.outlined.Replay
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.*
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.justmaple.aperture.MapleState
import app.justmaple.aperture.MapleViewModel
import app.justmaple.aperture.data.XmpDocument
import app.justmaple.aperture.generated.AdjustmentField
import app.justmaple.aperture.generated.FilmCatalog
import app.justmaple.aperture.generated.TransitTokens

private val INSET = Modifier.padding(horizontal = 18.dp, vertical = 4.dp)

/** The open tool's controls. Its background belongs to whoever places it. */
@Composable
internal fun EditorPanel(
    model: MapleViewModel,
    state: MapleState,
    rail: RailEditorState,
    layout: RailLayout,
    maxHeight: Dp,
    modifier: Modifier = Modifier,
) {
    val subTool = availableSubTool(rail.subTool, raw = state.values["_raw"] == 1f)
    val tabs = tabsFor(rail.group)
    val inGroup = subTool == BASIC || tabs.any { it.id == subTool }
    val title = if (inGroup) rail.group.label else extraToolFor(rail.group, subTool)?.label ?: RailTool.Crop.label
    val fade = editorFade(rail)
    Column(
        modifier.heightIn(max = maxHeight).testTag("adjustments-panel").semantics { contentDescription = title },
    ) {
        if (!layout.usesRuler || !inGroup) PanelHeader(model, state, rail, title, inGroup, Modifier.fadingBy(fade))
        if (inGroup && tabs.isNotEmpty()) PanelTabs(tabs, subTool, Modifier.fadingBy(fade)) { rail.open(rail.group, it) }
        key(rail.group, subTool) {
            Column(
                Modifier.weight(1f, fill = false)
                    .verticalScroll(rememberScrollState())
                    .padding(bottom = if (layout.usesRuler && subTool == BASIC) 0.dp else 10.dp)
                    .testTag(if (subTool == "mask" || subTool == "heal") "editor-$subTool-scroll" else "adjustment-sliders"),
            ) {
                PanelBody(model, state, rail, subTool, layout)
            }
        }
    }
}

@Composable
private fun PanelHeader(
    model: MapleViewModel,
    state: MapleState,
    rail: RailEditorState,
    title: String,
    inGroup: Boolean,
    modifier: Modifier,
) {
    Row(modifier.fillMaxWidth().padding(start = 18.dp, end = 8.dp), verticalAlignment = Alignment.CenterVertically) {
        Text(
            title,
            Modifier.weight(1f).semantics { heading() }.testTag("editor-panel-title"),
            color = MapleColors.ink,
            fontFamily = Lato,
            fontSize = 18.sp,
        )
        if (inGroup && state.isGroupChanged(rail.group))
            MuiIconButton("Reset $title", Icons.Outlined.Replay, enabled = state.canEdit) { model.resetGroup(rail.group) }
        MuiIconButton("Hide adjustments", Icons.Outlined.ExpandMore) { rail.panelOpen = false }
    }
}

/** Whether [MapleViewModel.resetGroup] would change anything. */
private fun MapleState.isGroupChanged(group: EditorGroup): Boolean =
    (group.fields + group.extraResetFields).any { isChanged(it) } ||
        group.resetAttributes.any { !document.attribute(it).isNullOrEmpty() } ||
        (group == EditorGroup.Light && ToneCurveFamily.entries.any { family -> family.curves.any { document.curve(it).isNotEmpty() } })

@Composable
private fun PanelTabs(tabs: List<EditorSubTool>, open: String, modifier: Modifier, onOpen: (String) -> Unit) {
    Row(
        modifier.fillMaxWidth()
            .horizontalScroll(rememberScrollState())
            .padding(horizontal = 18.dp)
            .testTag("sub-tool-selector"),
        horizontalArrangement = Arrangement.spacedBy(18.dp),
    ) {
        for (tab in tabs) Box(
            Modifier.height(44.dp)
                .selectable(tab.id == open, role = Role.Tab) { onOpen(tab.id) }
                .testTag("sub-tool-${tab.id}"),
            contentAlignment = Alignment.Center,
        ) {
            Text(
                tab.label,
                Modifier.padding(vertical = 6.dp).underlined(tab.id == open).padding(vertical = 4.dp),
                color = MapleColors.ink.copy(alpha = if (tab.id == open) 1f else TransitTokens.ink_3),
                fontFamily = Lato,
                fontSize = 14.sp,
                maxLines = 1,
            )
        }
    }
}

@Composable
private fun PanelBody(
    model: MapleViewModel,
    state: MapleState,
    rail: RailEditorState,
    subTool: String,
    layout: RailLayout,
) {
    var band by rememberSaveable { mutableStateOf(HslBand.Red) }
    var curveFamily by rememberSaveable { mutableStateOf(ToneCurveFamily.Scene) }
    val hasFilm = !state.document.attribute("papp:FilmLook").isNullOrEmpty()
    when (subTool) {
        "curve" -> ToneCurvePanel(model, state, curveFamily, { curveFamily = it }, INSET, plotSize = if (layout.usesRuler) 160.dp else 200.dp)
        "wb" -> WbPresetChips(wbPresets, model::applyWbPreset, state, INSET)
        "hsl" -> HslBandChips(band, { band = it }, INSET)
        "bw" -> BlackWhiteSwitch(model, state)
        "film" -> FilmLookMenu(model, state)
        "presets" -> BuiltInPresetsRow(model, state, INSET)
        "mask" -> MaskPanel(model, state, INSET)
        "heal" -> HealPanel(model, state, INSET)
        CROP -> CropControlsSection(model, state, INSET)
    }
    val fields =
        when (subTool) {
            "hsl" -> hslBandFields(band)
            "curve" -> toneCurveSliders(curveFamily)
            "bw" -> if (state.isMonochrome) fieldsForSubTool(rail.group, subTool) else emptyList()
            else -> fieldsForSubTool(rail.group, subTool)
        }.filter(state::supportsField)
    if (layout.usesRuler && subTool == BASIC) RulerSliders(model, state, rail, fields)
    else SliderGrid(fields, columns = if (layout == RailLayout.Stacked) 2 else 1) { field, slot ->
        PanelSlider(model, state, rail, field, enabled = state.canEdit && (field.name != "film_strength" || hasFilm), slot)
    }
}

@Composable
private fun SliderGrid(
    fields: List<AdjustmentField>,
    columns: Int,
    slider: @Composable (AdjustmentField, Modifier) -> Unit,
) {
    for (line in fields.chunked(columns)) Row(
        Modifier.fillMaxWidth().padding(horizontal = 18.dp),
        horizontalArrangement = Arrangement.spacedBy(26.dp),
    ) {
        for (field in line) key(field.name) { slider(field, Modifier.weight(1f)) }
        if (line.size < columns) Spacer(Modifier.weight(1f))
    }
}

@Composable
private fun PanelSlider(
    model: MapleViewModel,
    state: MapleState,
    rail: RailEditorState,
    field: AdjustmentField,
    enabled: Boolean,
    modifier: Modifier,
) {
    val value = state.values[field.name] ?: field.initial
    val fade = editorFade(rail)
    val held = rail.dragged == field.name
    Column(
        modifier
            .graphicsLayer { alpha = if (held) 1f else fade.value }
            .drawBehind {
                if (!held) return@drawBehind
                val margin = 11.dp.toPx()
                drawRect(MapleColors.base.copy(alpha = .86f), Offset(-margin, 0f), Size(size.width + margin * 2, size.height))
            }
    ) {
        SliderHeading(fieldLabel(field), displayValue(field, value), state.isChanged(field))
        AdjustmentSlider(
            field,
            value,
            enabled,
            { model.setField(field.name, it) },
            model::commitGesture,
            resting = state.restingValue(field),
            onActive = { rail.track(field.name, it) },
        )
    }
}

@Composable
private fun BlackWhiteSwitch(model: MapleViewModel, state: MapleState) {
    Row(INSET, verticalAlignment = Alignment.CenterVertically) {
        Text("Black & white", Modifier.weight(1f), color = MapleColors.ink, fontFamily = Lato, fontSize = 15.sp)
        Switch(
            state.isMonochrome,
            { model.attribute("crs:ConvertToGrayscale", if (it) "True" else null) },
            Modifier.semantics { contentDescription = "Black & white" },
            enabled = state.canEdit,
        )
    }
}

@Composable
private fun FilmLookMenu(model: MapleViewModel, state: MapleState) {
    var open by remember { mutableStateOf(false) }
    val filmId = state.document.attribute("papp:FilmLook").orEmpty()
    val pick: (String?) -> Unit = {
        model.attribute("papp:FilmLook", it)
        open = false
    }
    Box(Modifier.padding(horizontal = 6.dp)) {
        TextButton({ open = true }, enabled = state.canEdit) {
            Text("Film · ${FilmCatalog.all.find { it.id == filmId }?.label ?: filmId.ifEmpty { "None" }}")
        }
        DropdownMenu(open, { open = false }, Modifier.heightIn(max = 320.dp)) {
            DropdownMenuItem(text = { Text("None") }, onClick = { pick(null) })
            for (film in FilmCatalog.all) DropdownMenuItem(text = { Text(film.label) }, onClick = { pick(film.id) })
        }
    }
}

/** Settings that go both ways carry their sign, as on Apple. */
internal fun displayValue(field: AdjustmentField, value: Float): String {
    val text =
        when (field.name) {
            "temperature" -> "${value.toInt()} K"
            "exposure" -> "${XmpDocument.format(value)} EV"
            else -> XmpDocument.formatField(field, value)
        }
    val rounded = text.substringBefore(' ').toFloatOrNull() ?: 0f
    return if (field.minimum < 0f && rounded > 0f && !text.startsWith('+')) "+$text" else text
}
