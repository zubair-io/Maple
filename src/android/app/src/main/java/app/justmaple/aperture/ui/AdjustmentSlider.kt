package app.justmaple.aperture.ui

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.focusable
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.*
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.input.key.*
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.justmaple.aperture.generated.AdjustmentField
import app.justmaple.aperture.generated.TransitTokens

private val KNOB = 8.dp

/**
 * Transit's slider: a thin line, amber from [resting] to [value], and a light round knob. Dragging
 * sideways scrubs; a vertical drag scrolls the panel instead.
 */
@Composable
internal fun LineSlider(
    value: Float,
    range: ClosedFloatingPointRange<Float>,
    resting: Float,
    description: String,
    enabled: Boolean,
    onChange: (Float) -> Unit,
    onCommit: () -> Unit,
    modifier: Modifier = Modifier,
    onActive: (Boolean) -> Unit = {},
) {
    val change by rememberUpdatedState(onChange)
    val commit by rememberUpdatedState(onCommit)
    val active by rememberUpdatedState(onActive)
    val current by rememberUpdatedState(value)
    val span = range.endInclusive - range.start
    fun set(next: Float) = change(next.coerceIn(range))
    Canvas(
        modifier.fillMaxWidth()
            .height(36.dp)
            .semantics {
                contentDescription = description
                progressBarRangeInfo = ProgressBarRangeInfo(value, range)
                if (!enabled) disabled()
                setProgress { next ->
                    if (enabled) {
                        set(next)
                        commit()
                    }
                    enabled
                }
            }
            .onKeyEvent {
                val direction =
                    when (it.key) {
                        Key.DirectionLeft -> -1
                        Key.DirectionRight -> 1
                        else -> 0
                    }
                if (!enabled || it.type != KeyEventType.KeyDown || direction == 0) return@onKeyEvent false
                set(current + span / 100f * direction)
                commit()
                true
            }
            .focusable(enabled)
            .pointerInput(description, enabled, range) {
                if (!enabled) return@pointerInput
                val knob = KNOB.toPx()
                fun scrub(point: Offset) = set(range.start + (point.x - knob) / (size.width - knob * 2) * span)
                detectTapGestures {
                    scrub(it)
                    commit()
                }
            }
            .pointerInput(description, enabled, range) {
                if (!enabled) return@pointerInput
                val knob = KNOB.toPx()
                fun scrub(point: Offset) = set(range.start + (point.x - knob) / (size.width - knob * 2) * span)
                fun end() {
                    active(false)
                    commit()
                }
                detectHorizontalDragGestures(
                    onDragStart = {
                        active(true)
                        scrub(it)
                    },
                    onDragEnd = ::end,
                    onDragCancel = ::end,
                ) { event, _ ->
                    event.consume()
                    scrub(event.position)
                }
            }
    ) {
        val alpha = if (enabled) 1f else .35f
        val knob = KNOB.toPx()
        val line = 2.dp.toPx()
        fun at(value: Float) =
            Offset(knob + ((value - range.start) / span).coerceIn(0f, 1f) * (size.width - knob * 2), size.height / 2)
        drawLine(
            MapleColors.ink.copy(alpha = TransitTokens.ink_4 * alpha),
            Offset(0f, size.height / 2),
            Offset(size.width, size.height / 2),
            line,
        )
        drawLine(MapleColors.changed.copy(alpha = alpha), at(resting), at(value), line)
        drawCircle(MapleColors.ink.copy(alpha = alpha), knob, at(value))
    }
}

@Composable
internal fun AdjustmentSlider(
    field: AdjustmentField,
    value: Float,
    enabled: Boolean,
    onChange: (Float) -> Unit,
    onCommit: () -> Unit,
    description: String = "${fieldLabel(field)} adjustment",
    resting: Float = field.initial,
    onActive: (Boolean) -> Unit = {},
) =
    LineSlider(
        value, field.minimum..field.maximum, resting, description, enabled, onChange, onCommit, onActive = onActive,
    )

/** A slider's name and value over its line; a changed value turns amber. */
@Composable
internal fun SliderHeading(label: String, value: String, changed: Boolean) {
    Row(Modifier.fillMaxWidth().padding(top = 4.dp), verticalAlignment = Alignment.CenterVertically) {
        Text(label, Modifier.weight(1f), color = MapleColors.ink, fontFamily = Lato, fontSize = 15.sp, maxLines = 1)
        Text(
            value,
            color = if (changed) MapleColors.changed else MapleColors.ink.copy(alpha = TransitTokens.ink_3),
            fontFamily = FontFamily.Monospace,
            fontSize = 13.sp,
            maxLines = 1,
        )
    }
}
