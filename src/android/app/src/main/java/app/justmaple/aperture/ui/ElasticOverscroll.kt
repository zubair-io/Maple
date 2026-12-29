package app.justmaple.aperture.ui

import androidx.compose.animation.core.AnimationState
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animateTo
import androidx.compose.animation.core.spring
import androidx.compose.foundation.OverscrollEffect
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.input.nestedscroll.NestedScrollSource
import androidx.compose.ui.unit.Velocity
import kotlin.math.abs
import kotlinx.coroutines.Job
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.launch

/**
 * Vertical scrolling that stretches past either end and springs back, as the Rust grid does on Apple.
 * [show] gets how far the finger has pulled past an end in px, positive past the top; whoever draws
 * it adds the resistance.
 */
internal class ElasticOverscroll(private val show: (Float) -> Unit) : OverscrollEffect {
    private var settling: Job? = null
    private var pull = 0f
        set(value) {
            field = value
            show(value)
        }

    override val isInProgress: Boolean get() = pull != 0f

    override fun applyToScroll(
        delta: Offset,
        source: NestedScrollSource,
        performScroll: (Offset) -> Offset,
    ): Offset {
        if (source != NestedScrollSource.UserInput) return performScroll(delta)
        settling?.cancel()
        val pulled = pull + delta.y
        if (pull != 0f && pulled * pull > 0f) {
            pull = pulled
            return delta
        }
        // Coming back past the end, the rest of the drag scrolls the photos.
        val rest = Offset(delta.x, pulled)
        val left = pulled - performScroll(rest).y
        val stretched = if (abs(left) > ROUNDING_PX) left else 0f
        if (stretched != pull) pull = stretched
        return delta
    }

    override suspend fun applyToFling(
        velocity: Velocity,
        performFling: suspend (Velocity) -> Velocity,
    ) = coroutineScope {
        settling?.cancel()
        settling = launch {
            val released = if (pull != 0f) springBack(velocity.y) else velocity.y
            val left = released - performFling(Velocity(velocity.x, released)).y
            if (abs(left) > 1f) springBack(left)
        }
    }

    /** Returns the speed left when a flick carries it over the end, into the photos. */
    private suspend fun springBack(velocity: Float): Float {
        val side = if (pull != 0f) pull else velocity
        var carried = 0f
        AnimationState(pull, velocity).animateTo(0f, SPRING) {
            if (value * side < 0f) {
                carried = this.velocity
                cancelAnimation()
            } else {
                pull = value
            }
        }
        pull = 0f
        return carried
    }

    private companion object {
        const val ROUNDING_PX = 0.5f
        val SPRING = spring(Spring.DampingRatioNoBouncy, Spring.StiffnessLow, visibilityThreshold = 0.5f)
    }
}
