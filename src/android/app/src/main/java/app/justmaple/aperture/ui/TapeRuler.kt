package app.justmaple.aperture.ui

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.relocation.BringIntoViewRequester
import androidx.compose.foundation.relocation.bringIntoViewRequester
import androidx.compose.foundation.selection.selectable
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.LayoutDirection
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.justmaple.aperture.MapleState
import app.justmaple.aperture.MapleViewModel
import app.justmaple.aperture.generated.AdjustmentField
import app.justmaple.aperture.generated.TransitTokens
import kotlin.math.ceil
import kotlin.math.floor
import kotlin.math.min

/** The full range is three ruler widths long, so a thumb can move it precisely. */
private const val TAPE_WIDTHS = 3f

private val EDGE_FADE = 32.dp

/** The phone's sliders: the fields' names and values in a strip, and one ruler for the picked field. */
@Composable
internal fun RulerSliders(
    model: MapleViewModel,
    state: MapleState,
    rail: RailEditorState,
    fields: List<AdjustmentField>,
) {
    val picked = fields.firstOrNull { it.name == rail.armed } ?: fields.firstOrNull() ?: return
    val fade = editorFade(rail)
    val value = state.values[picked.name] ?: picked.initial
    val changed = state.isChanged(picked)
    val names = rememberScrollState()
    Column(Modifier.fillMaxWidth(), horizontalAlignment = Alignment.CenterHorizontally) {
        Row(
            Modifier.fillMaxWidth()
                .fadingBy(fade)
                .fadingWhereItScrolls(names)
                .horizontalScroll(names)
                .padding(horizontal = 10.dp)
                .testTag("editor-tool-row"),
        ) {
            for (field in fields) key(field.name) { RulerName(state, field, field == picked) { rail.armed = field.name } }
        }
        Box(Modifier.fillMaxWidth().height(1.dp).background(MapleColors.ink.copy(alpha = .08f * fade.value)))
        Text(
            displayValue(picked, value),
            Modifier.padding(top = 8.dp).clearAndSetSemantics {},
            color = if (changed) MapleColors.changed else MapleColors.ink,
            fontFamily = FontFamily.Monospace,
            fontSize = 15.sp,
        )
        TapeRuler(
            picked,
            value,
            state.restingValue(picked),
            state.canEdit,
            { model.setField(picked.name, it) },
            model::commitGesture,
            { model.resetField(picked.name) },
            { rail.track(picked.name, it) },
        )
    }
}

/** Fades the row at an edge that hides more of it, so a cut-off name reads as one to scroll to. */
internal fun Modifier.fadingWhereItScrolls(scroll: ScrollState) =
    graphicsLayer { compositingStrategy = CompositingStrategy.Offscreen }
        .drawWithContent {
            drawContent()
            val start = min(EDGE_FADE.toPx(), scroll.value.toFloat())
            val end = min(EDGE_FADE.toPx(), (scroll.maxValue - scroll.value).toFloat())
            val (left, right) = if (layoutDirection == LayoutDirection.Ltr) start to end else end to start
            if (left > 0f)
                drawRect(
                    Brush.horizontalGradient(listOf(Color.Transparent, Color.Black), 0f, left),
                    size = Size(left, size.height),
                    blendMode = BlendMode.DstIn,
                )
            if (right > 0f)
                drawRect(
                    Brush.horizontalGradient(listOf(Color.Black, Color.Transparent), size.width - right, size.width),
                    topLeft = Offset(size.width - right, 0f),
                    size = Size(right, size.height),
                    blendMode = BlendMode.DstIn,
                )
        }

@Composable
private fun RulerName(state: MapleState, field: AdjustmentField, picked: Boolean, onPick: () -> Unit) {
    val value = displayValue(field, state.values[field.name] ?: field.initial)
    val view = remember { BringIntoViewRequester() }
    var size by remember { mutableStateOf(IntSize.Zero) }
    val clear = with(LocalDensity.current) { EDGE_FADE.toPx() }
    LaunchedEffect(picked, size) {
        if (picked && size != IntSize.Zero) view.bringIntoView(Rect(-clear, 0f, size.width + clear, size.height.toFloat()))
    }
    Column(
        Modifier.testTag("editor-tool-${field.name}")
            .bringIntoViewRequester(view)
            .onSizeChanged { size = it }
            .selectable(picked, role = Role.Tab, onClick = onPick)
            .clearAndSetSemantics {
                contentDescription = fieldLabel(field)
                stateDescription = value
                role = Role.Tab
                selected = picked
                onClick {
                    onPick()
                    true
                }
            }
            .padding(horizontal = 10.dp)
            .height(50.dp)
            .underlined(picked)
            .width(IntrinsicSize.Max),
        verticalArrangement = Arrangement.Center,
    ) {
        Text(
            fieldLabel(field),
            color = MapleColors.ink.copy(alpha = if (picked) 1f else TransitTokens.ink_2),
            fontFamily = Lato,
            fontSize = 13.sp,
            maxLines = 1,
        )
        Text(
            if (picked) "" else value,
            color =
                if (state.isChanged(field)) MapleColors.changed
                else MapleColors.ink.copy(alpha = TransitTokens.ink_3),
            fontFamily = FontFamily.Monospace,
            fontSize = 12.sp,
            maxLines = 1,
        )
    }
}

/**
 * The value stays under the red needle while the ruler slides below it. Holding still before
 * dragging moves it four times finer, and a double tap resets it.
 */
@Composable
internal fun TapeRuler(
    field: AdjustmentField,
    value: Float,
    resting: Float,
    enabled: Boolean,
    onChange: (Float) -> Unit,
    onCommit: () -> Unit,
    onReset: () -> Unit,
    onActive: (Boolean) -> Unit = {},
) {
    val change by rememberUpdatedState(onChange)
    val commit by rememberUpdatedState(onCommit)
    val reset by rememberUpdatedState(onReset)
    val active by rememberUpdatedState(onActive)
    val current by rememberUpdatedState(value)
    var fine by remember { mutableStateOf(false) }
    var gestureValue by remember { mutableFloatStateOf(value) }
    val span = field.maximum - field.minimum
    Canvas(
        Modifier.fillMaxWidth()
            .height(48.dp)
            .testTag("editor-drag-bar")
            .semantics {
                contentDescription = fieldLabel(field)
                progressBarRangeInfo = ProgressBarRangeInfo(value, field.minimum..field.maximum)
                if (!enabled) disabled()
                setProgress { next ->
                    if (enabled) {
                        change(next.coerceIn(field.minimum, field.maximum))
                        commit()
                    }
                    enabled
                }
                customActions =
                    listOf(
                        CustomAccessibilityAction("Reset") {
                            reset()
                            true
                        }
                    )
            }
            .pointerInput(field.name, enabled) {
                if (!enabled) return@pointerInput
                detectTapGestures(
                    onDoubleTap = { reset() },
                    onLongPress = { fine = true },
                    onPress = {
                        tryAwaitRelease()
                        fine = false
                    },
                )
            }
            .pointerInput(field.name, enabled) {
                if (!enabled) return@pointerInput
                fun end() {
                    active(false)
                    commit()
                }
                detectHorizontalDragGestures(
                    onDragStart = {
                        gestureValue = current
                        active(true)
                    },
                    onDragEnd = ::end,
                    onDragCancel = ::end,
                ) { event, distance ->
                    event.consume()
                    val moved = distance / (size.width * TAPE_WIDTHS) * span * if (fine) .25f else 1f
                    gestureValue = (gestureValue - moved).coerceIn(field.minimum, field.maximum)
                    change(gestureValue)
                }
            }
    ) {
        val alpha = if (enabled) 1f else .35f
        val length = size.width * TAPE_WIDTHS
        val gap = 10.dp.toPx()
        val foot = size.height - 8.dp.toPx()
        val center = size.width / 2
        fun x(at: Float) = center + (at - value) / span * length
        val start = x(field.minimum)
        val end = x(field.maximum)
        val origin = x(resting)
        val first = ceil((maxOf(start, 0f) - origin) / gap).toInt()
        val last = floor((minOf(end, size.width) - origin) / gap).toInt()
        for (tick in first..last) {
            val at = origin + tick * gap
            val tall = tick % 5 == 0
            drawLine(
                MapleColors.ink.copy(alpha = alpha * if (tick == 0) 1f else TransitTokens.ink_3),
                Offset(at, foot - (if (tall) 20.dp else 10.dp).toPx()),
                Offset(at, foot),
                (if (tick == 0) 2.dp else 1.dp).toPx(),
            )
        }
        drawLine(
            (if (fine) MapleColors.changed else MapleColors.active).copy(alpha = alpha),
            Offset(center, 4.dp.toPx()),
            Offset(center, size.height - 4.dp.toPx()),
            2.dp.toPx(),
        )
    }
}
