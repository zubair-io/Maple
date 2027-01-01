package app.justmaple.aperture.ui

import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.UnconfinedTestDispatcher
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Test

@OptIn(ExperimentalCoroutinesApi::class)
class GridLoadsTest {
    private val delivered = mutableListOf<String>()

    @Test
    fun aLoadFollowsItsPhotoAndOneWhosePhotoLeftStops() = runTest(UnconfinedTestDispatcher()) {
        val loads = GridLoads()
        val decoded = CompletableDeferred<Unit>()
        for (name in listOf("a", "b", "c").withIndex())
            loads.start(this, name.index) { decoded.await(); delivered += "${name.value}:${it.id}" }

        loads.renumber(mapOf(0 to 2, 2 to 0))
        decoded.complete(Unit)

        assertEquals(setOf("a:2", "c:0"), delivered.toSet())
    }

    @Test
    fun askingAgainReplacesTheLoad() = runTest(UnconfinedTestDispatcher()) {
        val loads = GridLoads()
        val decoded = CompletableDeferred<Unit>()
        for (round in 1..2) loads.start(this, 0) { decoded.await(); delivered += "round $round" }
        decoded.complete(Unit)

        assertEquals(listOf("round 2"), delivered)
    }
}
