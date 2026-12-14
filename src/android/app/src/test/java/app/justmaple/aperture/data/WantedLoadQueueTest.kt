package app.justmaple.aperture.data

import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.async
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.yield
import org.junit.Assert.assertEquals
import org.junit.Test

class WantedLoadQueueTest {
    private class Gated(val queue: WantedLoadQueue) {
        val started = mutableListOf<String>()
        val gates = mutableMapOf<String, CompletableDeferred<Unit>>()

        suspend fun load(key: String) =
            queue.run(key) {
                synchronized(started) { started += key }
                gates.getOrPut(key) { CompletableDeferred() }.await()
            }
    }

    private suspend fun settle() = repeat(5) { yield() }

    @Test
    fun aFreeSlotGoesToTheBestRankedWaitingLoad() = runBlocking {
        val gated = Gated(WantedLoadQueue(1))
        listOf("busy", "behind", "onscreen", "ahead").forEach { key ->
            gated.gates[key] = CompletableDeferred()
            launch(start = CoroutineStart.UNDISPATCHED) { gated.load(key) }
        }
        gated.queue.setWanted(listOf("onscreen", "ahead", "behind"))

        listOf("busy", "onscreen", "ahead").forEach { key ->
            gated.gates.getValue(key).complete(Unit)
            settle()
        }
        gated.gates.getValue("behind").complete(Unit)

        assertEquals(listOf("busy", "onscreen", "ahead", "behind"), gated.started)
    }

    @Test
    fun unrankedLoadsFollowRankedOnesInArrivalOrder() = runBlocking {
        val gated = Gated(WantedLoadQueue(1))
        listOf("busy", "film-a", "film-b", "grid").forEach { key ->
            gated.gates[key] = CompletableDeferred()
            launch(start = CoroutineStart.UNDISPATCHED) { gated.load(key) }
        }
        gated.queue.setWanted(listOf("grid"))

        listOf("busy", "grid", "film-a", "film-b").forEach { key ->
            gated.gates.getValue(key).complete(Unit)
            settle()
        }

        assertEquals(listOf("busy", "grid", "film-a", "film-b"), gated.started)
    }

    @Test
    fun aCancelledWaiterLeavesWithoutRunningAndFreesNothing() = runBlocking {
        val gated = Gated(WantedLoadQueue(1))
        gated.gates["busy"] = CompletableDeferred()
        launch(start = CoroutineStart.UNDISPATCHED) { gated.load("busy") }
        val scrolledAway = launch(start = CoroutineStart.UNDISPATCHED) { gated.load("gone") }
        launch(start = CoroutineStart.UNDISPATCHED) { gated.load("next") }
        assertEquals(2, gated.queue.queued)

        scrolledAway.cancel()
        settle()
        assertEquals(1, gated.queue.queued)
        assertEquals(1, gated.queue.active)

        gated.gates.getValue("busy").complete(Unit)
        settle()
        gated.gates.getValue("next").complete(Unit)
        settle()

        assertEquals(listOf("busy", "next"), gated.started)
        assertEquals(0, gated.queue.active)
    }

    @Test
    fun neverRunsMoreThanItsPermits() = runBlocking {
        val queue = WantedLoadQueue(3)
        val running = java.util.concurrent.atomic.AtomicInteger()
        val peak = java.util.concurrent.atomic.AtomicInteger()
        val loads =
            (0 until 30).map { index ->
                async(kotlinx.coroutines.Dispatchers.Default) {
                    queue.run("k$index") {
                        peak.accumulateAndGet(running.incrementAndGet(), ::maxOf)
                        kotlinx.coroutines.delay(2)
                        running.decrementAndGet()
                    }
                }
            }
        loads.forEach { it.await() }

        assertEquals(true, peak.get() <= 3)
        assertEquals(0, queue.active)
        assertEquals(0, queue.queued)
    }

    @Test
    fun aFailingLoadReleasesItsSlot() = runBlocking {
        val queue = WantedLoadQueue(1)
        runCatching { queue.run("bad") { error("decoder failed") } }
        assertEquals("ok", queue.run("good") { "ok" })
        assertEquals(0, queue.active)
    }
}
