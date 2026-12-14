package app.justmaple.aperture.data

import kotlinx.coroutines.CancellableContinuation
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlin.coroutines.resume

/**
 * Bounded tile loading, visible first (#6466). The grid reports what it wants after every scroll: the
 * tiles on screen, then a page ahead, then a page behind. A free slot goes to the best-ranked waiting
 * load; loads nobody ranked (the filmstrip, the editor) follow in arrival order. A tile that scrolls away
 * cancels its own load, which leaves the queue before it starts.
 */
internal class WantedLoadQueue(private val permits: Int) {
    private class Waiter(val key: String, val order: Long, val continuation: CancellableContinuation<Unit>) {
        var handedOff = false
    }

    private val lock = Any()
    private val waiting = mutableListOf<Waiter>()
    private var running = 0
    private var arrivals = 0L
    private var rank: Map<String, Int> = emptyMap()

    val active: Int
        get() = synchronized(lock) { running }

    val queued: Int
        get() = synchronized(lock) { waiting.size }

    fun setWanted(keys: List<String>) {
        val next = HashMap<String, Int>(keys.size * 2)
        keys.forEachIndexed { index, key -> next.putIfAbsent(key, index) }
        synchronized(lock) { rank = next }
    }

    suspend fun <T> run(key: String, block: suspend () -> T): T {
        acquire(key)
        try {
            return block()
        } finally {
            release()
        }
    }

    private suspend fun acquire(key: String) {
        val immediate =
            synchronized(lock) {
                if (running < permits && waiting.isEmpty()) {
                    running += 1
                    true
                } else false
            }
        if (immediate) return
        var registered: Waiter? = null
        try {
            suspendCancellableCoroutine<Unit> { continuation ->
                val waiter = synchronized(lock) { Waiter(key, arrivals++, continuation).also(waiting::add) }
                registered = waiter
                continuation.invokeOnCancellation { synchronized(lock) { waiting.remove(waiter) } }
                handOff()
            }
        } catch (cancelled: CancellationException) {
            // A permit handed over as the waiter was cancelled is dropped by prompt cancellation; give it back.
            val heldPermit = registered?.let { waiter -> synchronized(lock) { !waiting.remove(waiter) && waiter.handedOff } }
            if (heldPermit == true) release()
            throw cancelled
        }
    }

    private fun release() {
        synchronized(lock) { running -= 1 }
        handOff()
    }

    private fun handOff() {
        val next =
            synchronized(lock) {
                if (running >= permits || waiting.isEmpty()) return
                val best =
                    waiting.minWith(compareBy<Waiter>({ rank[it.key] ?: Int.MAX_VALUE }, { it.order }))
                waiting.remove(best)
                best.handedOff = true
                running += 1
                best
            }
        next.continuation.resume(Unit)
    }
}
