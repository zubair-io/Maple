package app.justmaple.aperture.ui

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.*
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.drawOutline
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.painter.Painter
import androidx.compose.ui.graphics.vector.rememberVectorPainter
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.justmaple.aperture.*
import app.justmaple.aperture.R
import app.justmaple.aperture.data.PointCurve

private val PlateShape = RoundedCornerShape(5.dp)

/** One when idle, nought while a slider is dragged. */
@Composable
internal fun editorFade(rail: RailEditorState): State<Float> =
    animateFloatAsState(if (rail.dragged == null) 1f else 0f, tween(160), label = "editor-fade")

internal fun Modifier.fadingBy(fade: State<Float>) = graphicsLayer { alpha = fade.value }

/** The dark plate behind floating controls. It fades on its own, so a dragged slider stays visible on it. */
internal fun Modifier.editorPlate(fade: State<Float>, shape: Shape = PlateShape) =
    drawBehind {
        val outline = shape.createOutline(size, layoutDirection, this)
        drawOutline(outline, MapleColors.plate, alpha = fade.value)
    }.pointerInput(Unit) {}

/** The opaque ground of a phone's controls, which the photo ends beside. */
internal fun Modifier.editorSheet() = background(MapleColors.base).pointerInput(Unit) {}

internal fun Modifier.underlined(on: Boolean) =
    drawBehind {
        if (on) {
            val y = size.height - 1.dp.toPx()
            drawLine(MapleColors.active, Offset(0f, y), Offset(size.width, y), 2.dp.toPx())
        }
    }

/** Whether anything a rail entry leads to differs from the untouched photo. */
@Composable
private fun rememberEditedTools(model: MapleViewModel, state: MapleState): Set<RailTool> {
    // The local lists live outside the scalar settings, so a slider tick never reads them again.
    val hasLocalEdits =
        remember(model, state.document.original, state.document.edits) {
            runCatching { model.maskLayers(state.document).isNotEmpty() }.getOrDefault(false) ||
                runCatching { model.repairSpots(state.document).isNotEmpty() }.getOrDefault(false)
        }
    return remember(state.values, state.document, hasLocalEdits) {
        RailTool.entries.filter { state.isEdited(it, hasLocalEdits) }.toSet()
    }
}

private fun MapleState.isEdited(tool: RailTool, hasLocalEdits: Boolean): Boolean =
    when (tool) {
        RailTool.Crop -> !document.cropRect().isIdentity
        RailTool.More ->
            hasLocalEdits ||
                !document.attribute("papp:FilmLook").isNullOrEmpty() ||
                PointCurve.entries.any { document.curve(it).isNotEmpty() } ||
                (toneCurveFields + geometryFields).any { isChanged(it) }
        else -> {
            val group = requireNotNull(tool.group)
            val tabs = tabsFor(group).map { it.id }.ifEmpty { listOf(BASIC) }
            tabs.any { tab -> fieldsForSubTool(group, tab).any { it.name != "film_strength" && isChanged(it) } } ||
                (group == EditorGroup.Color && (isMonochrome || HslBand.entries.flatMap(::hslBandFields).any { isChanged(it) }))
        }
    }

internal val MapleState.isMonochrome: Boolean
    get() = document.attribute("crs:ConvertToGrayscale").let { it == "1" || it.equals("True", ignoreCase = true) }

@Composable
private fun railGlyph(tool: RailTool): Painter =
    when (tool) {
        RailTool.Light -> rememberVectorPainter(Icons.Outlined.LightMode)
        RailTool.Color -> rememberVectorPainter(Icons.Outlined.WaterDrop)
        RailTool.Effects -> painterResource(R.drawable.editor_effects)
        RailTool.Detail -> rememberVectorPainter(Icons.Outlined.GpsNotFixed)
        RailTool.Crop -> rememberVectorPainter(Icons.Outlined.Crop)
        RailTool.More -> rememberVectorPainter(Icons.Outlined.MoreHoriz)
    }

/** The six tools, as a column at the side or a row along the bottom. */
@Composable
internal fun EditorRail(
    model: MapleViewModel,
    state: MapleState,
    rail: RailEditorState,
    row: Boolean,
    modifier: Modifier = Modifier,
    onPicked: () -> Unit = {},
) {
    val edited = rememberEditedTools(model, state)
    val fade = editorFade(rail)
    val items: @Composable (Modifier) -> Unit = { item ->
        for (tool in RailTool.entries) RailItem(state, rail, tool, tool in edited, item, onPicked)
    }
    if (row)
        Row(modifier.fadingBy(fade).padding(RAIL_PADDING).testTag("editor-tool-dock")) { items(Modifier.weight(1f)) }
    else
        Column(modifier.fadingBy(fade).verticalScroll(rememberScrollState()).padding(RAIL_PADDING).testTag("editor-tool-dock")) {
            items(Modifier.fillMaxWidth())
        }
}

@Composable
private fun RailItem(
    state: MapleState,
    rail: RailEditorState,
    tool: RailTool,
    edited: Boolean,
    modifier: Modifier,
    onPicked: () -> Unit,
) {
    val open = rail.tool == tool
    var menu by remember { mutableStateOf(false) }
    Box(modifier) {
        Column(
            Modifier.fillMaxWidth()
                .height(RAIL_ITEM_HEIGHT)
                .selectable(open, role = Role.Tab) {
                    if (tool == RailTool.More) menu = true
                    else {
                        rail.pick(tool)
                        onPicked()
                    }
                }
                .semantics(mergeDescendants = true) {
                    contentDescription = if (tool == RailTool.More) "More tools" else tool.label
                    if (edited) stateDescription = "Edited"
                }
                .testTag("editor-rail-${tool.name.lowercase()}"),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.Center,
        ) {
            Icon(railGlyph(tool), null, Modifier.size(20.dp), tint = if (open) MapleColors.active else MapleColors.ink)
            Text(
                tool.label,
                Modifier.padding(top = 3.dp).clearAndSetSemantics {},
                color = MapleColors.ink,
                fontFamily = Lato,
                fontWeight = if (open) FontWeight.Bold else FontWeight.Normal,
                fontSize = 12.sp,
                lineHeight = 15.sp,
                maxLines = 1,
            )
        }
        if (open)
            Box(
                Modifier.align(Alignment.BottomCenter)
                    .padding(horizontal = 14.dp)
                    .padding(bottom = 2.dp)
                    .fillMaxWidth()
                    .height(2.dp)
                    .background(MapleColors.active)
            )
        if (edited)
            Box(
                Modifier.align(Alignment.TopEnd)
                    .padding(top = 8.dp, end = 6.dp)
                    .size(5.dp)
                    .background(MapleColors.changed, CircleShape)
            )
        if (tool == RailTool.More)
            DropdownMenu(menu, { menu = false }) {
                for (extra in extraToolsFor(raw = state.values["_raw"] == 1f)) DropdownMenuItem(
                    text = { Text(extra.label, fontFamily = Lato, fontSize = 15.sp) },
                    modifier =
                        Modifier.semantics { selected = extraToolFor(rail.group, rail.subTool) == extra }
                            .testTag("editor-tool-${extra.id}"),
                    onClick = {
                        menu = false
                        rail.open(extra.group, extra.id)
                        onPicked()
                    },
                )
            }
    }
}
