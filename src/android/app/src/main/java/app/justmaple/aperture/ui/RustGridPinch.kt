package app.justmaple.aperture.ui

import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.input.pointer.AwaitPointerEventScope
import androidx.compose.ui.input.pointer.PointerEvent
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.pointerInput

/** What two fingers zoom; points are in dp, times in seconds. */
internal interface PinchTarget {
    /** False when there is nothing to zoom at that point. */
    fun pinchBegin(x: Float, y: Float): Boolean
    fun pinchMove(x: Float, y: Float, scale: Float, seconds: Double)
    fun pinchEnd(seconds: Double)
}

/**
 * Two fingers zoom the Rust grid (#6876). It hears of them before the scrolling and the taps do, so a second
 * finger turns a scroll into a pinch; what is left of the touch after that does nothing.
 */
internal fun Modifier.rustGridPinch(target: PinchTarget, density: Float): Modifier =
    pointerInput(target, density) {
        awaitEachGesture {
            awaitFirstDown(requireUnconsumed = false, pass = PointerEventPass.Initial)
            val (middle, spread) = awaitSecondFinger() ?: return@awaitEachGesture
            if (!target.pinchBegin(middle.x / density, middle.y / density)) return@awaitEachGesture
            var time = 0.0
            var isHeld = true
            try {
                while (true) {
                    val event = awaitPointerEvent(PointerEventPass.Initial)
                    event.changes.forEach { it.consume() }
                    isHeld = event.changes.any { it.pressed }
                    time = event.changes.first().uptimeMillis / 1000.0
                    val (at, apart) = fingers(event) ?: break
                    target.pinchMove(at.x / density, at.y / density, apart / spread, time)
                }
            } finally {
                target.pinchEnd(time)
            }
            while (isHeld) {
                val changes = awaitPointerEvent(PointerEventPass.Initial).changes
                changes.forEach { it.consume() }
                isHeld = changes.any { it.pressed }
            }
        }
    }

private suspend fun AwaitPointerEventScope.awaitSecondFinger(): Pair<Offset, Float>? {
    while (true) {
        val event = awaitPointerEvent(PointerEventPass.Initial)
        if (event.changes.none { it.pressed }) return null
        fingers(event)?.let { found ->
            event.changes.forEach { it.consume() }
            return found
        }
    }
}

/** The middle of the first two fingers and how far apart they are, in px. */
private fun fingers(event: PointerEvent): Pair<Offset, Float>? {
    val (first, second) = event.changes.filter { it.pressed }.take(2).takeIf { it.size == 2 } ?: return null
    val apart = (first.position - second.position).getDistance().coerceAtLeast(1f)
    return (first.position + second.position) / 2f to apart
}
