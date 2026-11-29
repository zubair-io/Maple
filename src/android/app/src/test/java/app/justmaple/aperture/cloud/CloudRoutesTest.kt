package app.justmaple.aperture.cloud

import android.net.ConnectivityManager
import java.util.concurrent.CopyOnWriteArrayList
import java.util.concurrent.CountDownLatch
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicInteger
import org.junit.After
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [36])
class CloudRoutesTest {
    private val identity = RouteNode()
    private val local = RouteNode()
    private val created = mutableListOf<CloudRoutes>()

    @After
    fun stop() {
        created.forEach(CloudRoutes::close)
        identity.close()
        local.close()
    }

    private fun resolver(
        timing: CloudRouteTiming = CloudRouteTiming(debounceMillis = 50),
        fetch: (String, Int) -> String? = { url, timeout -> CloudRoutes.httpGet(url, timeout) },
    ) = CloudRoutes(timing, { true }, fetch).also(created::add)

    private fun advertiseLocal() {
        identity.report = identity.advertise(local)
        local.report = local.advertise(local)
    }

    private class Script(private val answers: Map<String, String?>) {
        val calls = CopyOnWriteArrayList<String>()

        fun fetch(url: String, timeoutMillis: Int): String? {
            calls += url
            return answers[url]
        }
    }

    private fun reportUrl(origin: String) = "$origin/api/network/local-address"

    @Test
    fun aServerThatEchoesItsOwnAddressBecomesTheRoute() {
        advertiseLocal()
        assertEquals(local.origin, resolver().effective(identity.origin))
        assertEquals(1, identity.reportRequests)
        assertEquals(1, local.reportRequests)
    }

    @Test
    fun aCandidateWhoseEchoNamesAnotherAddressIsRejected() {
        identity.report = identity.advertise(local)
        for (echo in
            listOf(
                local.advertise("127.0.0.1", local.port + 1, "http"),
                local.advertise("127.0.0.2", local.port, "http"),
                local.advertise("127.0.0.1", local.port, "https"),
                """{"available":false}""",
                "not json",
                null,
            )) {
            local.report = echo
            assertEquals(echo, identity.origin, resolver().effective(identity.origin))
        }
    }

    @Test
    fun anEchoThatListsTheAddressAmongSeveralStillConfirmsIt() {
        identity.report = identity.advertise(local)
        local.report =
            local.advertise("127.0.0.1", local.port, "http", """{"ip":"nas.example","port":8443,"scheme":"https"}""")
        assertEquals(local.origin, resolver().effective(identity.origin))
    }

    @Test
    fun hostsAreComparedWithoutBracketsAndCase() {
        val echoed = LocalEndpoint.of("[FE80::1]", 8443, "HTTPS")!!
        assertTrue(echoed.matches(LocalEndpoint.of("fe80::1", 8443, "https")!!))
        assertFalse(echoed.matches(LocalEndpoint.of("fe80::1", 8444, "https")!!))
        assertFalse(echoed.matches(LocalEndpoint.of("fe80::1", 8443, "http")!!))
        assertEquals("https://[fe80::1]:8443", echoed.origin)
        assertTrue(LocalEndpoint.of("Nas.Example", 443, "https")!!.matches(LocalEndpoint.of("nas.example", 443, "https")!!))
    }

    @Test
    fun reportParsingKeepsTheManagedAddressFirstAndDropsUnusableOnes() {
        val both =
            """{"available":true,"ip":"10.0.0.5","port":3000,"scheme":"http","https":{"ip":"nas.example","port":8443,"scheme":"https"}}"""
        assertEquals(
            listOf("https://nas.example:8443", "http://10.0.0.5:3000"),
            LocalAddressReport.candidates(both)!!.map { it.origin },
        )
        val insecureManaged = """{"available":true,"ip":"10.0.0.5","port":3000,"https":{"ip":"nas","port":8443,"scheme":"http"}}"""
        assertEquals(listOf("http://10.0.0.5:3000"), LocalAddressReport.candidates(insecureManaged)!!.map { it.origin })
        assertEquals(emptyList<LocalEndpoint>(), LocalAddressReport.candidates("""{"available":false,"ip":"10.0.0.5","port":1}"""))
        assertNull(LocalAddressReport.candidates("<html>"))
        for (unusable in listOf("a/b", "a@b", "a b", "a?b", "", "a#b")) {
            assertNull(unusable, LocalEndpoint.of(unusable, 80, "http"))
        }
        assertNull(LocalEndpoint.of("a", 0, "http"))
        assertNull(LocalEndpoint.of("a", 65536, "http"))
        assertNull(LocalEndpoint.of("a", 80, "ftp"))
    }

    @Test
    fun anHttpsRegistrationNeverTakesAnHttpCandidate() {
        val origin = "https://maple.example"
        val legacyOnly = """{"available":true,"ip":"10.0.0.5","port":3000,"scheme":"http"}"""
        val offeredOnlyHttp =
            Script(mapOf(reportUrl(origin) to legacyOnly, reportUrl("http://10.0.0.5:3000") to legacyOnly))
        assertEquals(origin, resolver(fetch = offeredOnlyHttp::fetch).effective(origin))
        assertEquals(listOf(reportUrl(origin)), offeredOnlyHttp.calls)

        val managed = """"https":{"ip":"nas.example","port":8443,"scheme":"https"}"""
        val withManaged = """{"available":true,"ip":"10.0.0.5","port":3000,"scheme":"http",$managed}"""
        val secure =
            Script(mapOf(reportUrl(origin) to withManaged, reportUrl("https://nas.example:8443") to withManaged))
        assertEquals("https://nas.example:8443", resolver(fetch = secure::fetch).effective(origin))
    }

    @Test
    fun anHttpRegistrationMayUseTheLegacyAddress() {
        val origin = "http://maple.lan:3000"
        val legacyOnly = """{"available":true,"ip":"10.0.0.5","port":3000,"scheme":"http"}"""
        val script = Script(mapOf(reportUrl(origin) to legacyOnly, reportUrl("http://10.0.0.5:3000") to legacyOnly))
        assertEquals("http://10.0.0.5:3000", resolver(fetch = script::fetch).effective(origin))
    }

    @Test
    fun candidatesAreProbedInOrderAndTheSecondOnlyWhenTheFirstDoesNotAnswer() {
        val origin = "http://maple.lan:3000"
        val managed = """{"ip":"nas.example","port":8443,"scheme":"https"}"""
        val both = """{"available":true,"ip":"10.0.0.5","port":3000,"scheme":"http","https":$managed}"""
        val managedUrl = reportUrl("https://nas.example:8443")
        val legacyUrl = reportUrl("http://10.0.0.5:3000")

        val firstAnswers = Script(mapOf(reportUrl(origin) to both, managedUrl to both, legacyUrl to both))
        assertEquals("https://nas.example:8443", resolver(fetch = firstAnswers::fetch).effective(origin))
        assertEquals(listOf(reportUrl(origin), managedUrl), firstAnswers.calls)

        val firstSilent = Script(mapOf(reportUrl(origin) to both, legacyUrl to both))
        assertEquals("http://10.0.0.5:3000", resolver(fetch = firstSilent::fetch).effective(origin))
        assertEquals(listOf(reportUrl(origin), managedUrl, legacyUrl), firstSilent.calls)
    }

    @Test
    fun theReportAndEachProbeUseTheirOwnTimeouts() {
        val origin = "http://maple.lan:3000"
        val timeouts = CopyOnWriteArrayList<Pair<String, Int>>()
        val legacy = """{"available":true,"ip":"10.0.0.5","port":3000,"scheme":"http"}"""
        resolver { url, timeout ->
            timeouts += url to timeout
            legacy
        }.effective(origin)
        assertEquals(listOf(reportUrl(origin) to 3_000, reportUrl("http://10.0.0.5:3000") to 1_500), timeouts)
    }

    @Test
    fun concurrentFirstRequestsShareOneReportFetchAndOneProbe() {
        advertiseLocal()
        val gate = CountDownLatch(1)
        identity.reportGate = gate
        val routes = resolver()
        val pool = Executors.newFixedThreadPool(4)
        try {
            val answers = (1..4).map { pool.submit<String> { routes.effective(identity.origin) } }
            awaitUntil { identity.reportRequests == 1 }
            Thread.sleep(250)
            gate.countDown()
            assertEquals(List(4) { local.origin }, answers.map { it.get(5, TimeUnit.SECONDS) })
        } finally {
            pool.shutdownNow()
        }
        assertEquals(1, identity.reportRequests)
        assertEquals(1, local.reportRequests)
    }

    @Test
    fun aRecheckKeepsAWorkingRouteAndDropsOnlyOneThatStopsAnswering() {
        advertiseLocal()
        val routes = resolver()
        assertEquals(local.origin, routes.effective(identity.origin))

        routes.networkChanged()
        awaitUntil { local.reportRequests == 2 }
        Thread.sleep(250)
        assertEquals("a working route is confirmed, not resolved again", 1, identity.reportRequests)
        assertEquals(local.origin, routes.effective(identity.origin))

        local.report = null
        routes.networkChanged()
        awaitUntil { identity.answeredReports == 2 && local.answeredReports == 4 }
        awaitUntil { routes.effective(identity.origin) == identity.origin }

        local.report = local.advertise(local)
        routes.networkChanged()
        awaitUntil { routes.effective(identity.origin) == local.origin }
        assertEquals(3, identity.reportRequests)
    }

    @Test
    fun aRecheckFindsARouteForAServerThatHadNone() {
        identity.report = null
        val routes = resolver()
        assertEquals(identity.origin, routes.effective(identity.origin))
        advertiseLocal()
        routes.networkChanged()
        awaitUntil { routes.effective(identity.origin) == local.origin }
    }

    @Test
    fun withoutAReportTheRegisteredAddressIsUsedAndTheFailureIsRemembered() {
        identity.report = null
        val routes = resolver()
        assertEquals(identity.origin, routes.effective(identity.origin))
        assertEquals(identity.origin, routes.effective(identity.origin))
        assertEquals(1, identity.reportRequests)
        assertEquals(0, local.reportRequests)
    }

    @Test
    fun theFirstRequestWaitsOnlyForTheBoundAndLaterOnesDoNotWaitAgain() {
        advertiseLocal()
        val gate = CountDownLatch(1)
        identity.reportGate = gate
        val wait = 5_000L
        val routes = resolver(CloudRouteTiming(waitMillis = wait, debounceMillis = 50, reportTimeoutMillis = 60_000))

        val first = timed { routes.effective(identity.origin) }
        assertEquals(identity.origin, first.second)
        assertTrue("waited ${first.first} ms", first.first in wait..30_000)

        // A caller that waited again would take the full bound; one that does not takes next to nothing.
        val second = timed { routes.effective(identity.origin) }
        assertEquals(identity.origin, second.second)
        assertTrue("waited ${second.first} ms", second.first < wait / 2)
        assertEquals(1, identity.reportRequests)

        gate.countDown()
        awaitUntil { routes.effective(identity.origin) == local.origin }
    }

    @Test
    fun aRegisteredServerOnThisDeviceIsNeverRouted() {
        val reports = CopyOnWriteArrayList<String>()
        val real =
            CloudRoutes(
                fetch = { url, _ ->
                    reports += url
                    null
                }
            ).also(created::add)
        val onThisDevice =
            listOf("localhost", "127.0.0.1", "127.0.0.2", "[::1]", "10.0.2.2").map { "http://$it:3000" }
        for (origin in onThisDevice) assertEquals(origin, real.effective(origin))
        assertEquals(emptyList<String>(), reports.toList())

        assertEquals("http://maple.lan:3000", real.effective("http://maple.lan:3000"))
        assertEquals(listOf(reportUrl("http://maple.lan:3000")), reports.toList())
    }

    @Test
    fun aNetworkChangeDuringAResolveMakesItsAnswerStaleAndOnlyTheLastResolveIsPublished() {
        val origin = "http://maple.lan:3000"
        val first = """{"available":true,"ip":"10.0.0.5","port":3000,"scheme":"http"}"""
        val second = """{"available":true,"ip":"10.0.0.6","port":3000,"scheme":"http"}"""
        val probing = CountDownLatch(1)
        val release = CountDownLatch(1)
        val reports = AtomicInteger()
        val routes =
            resolver(fetch = { url, _ ->
                when {
                    url == reportUrl(origin) -> if (reports.incrementAndGet() == 1) first else second
                    url == reportUrl("http://10.0.0.5:3000") -> {
                        probing.countDown()
                        release.await()
                        null
                    }
                    url == reportUrl("http://10.0.0.6:3000") -> second
                    else -> null
                }
            })
        val pool = Executors.newSingleThreadExecutor()
        try {
            val answer = pool.submit<String> { routes.effective(origin) }
            assertTrue(probing.await(5, TimeUnit.SECONDS))
            routes.networkChanged()
            awaitUntil { routes.rechecks.get() >= 1 }
            release.countDown()
            assertEquals("http://10.0.0.6:3000", answer.get(10, TimeUnit.SECONDS))
        } finally {
            release.countDown()
            pool.shutdownNow()
        }
        assertEquals(2, reports.get())
        assertEquals("http://10.0.0.6:3000", routes.effective(origin))
    }

    @Test
    fun aResolveThatDiesWithAnErrorStillSettlesSoALaterRecheckCanResolve() {
        val origin = "http://maple.lan:3000"
        val advertised = """{"available":true,"ip":"10.0.0.5","port":3000,"scheme":"http"}"""
        val reports = AtomicInteger()
        val routes =
            resolver(fetch = { url, _ ->
                if (url == reportUrl(origin) && reports.incrementAndGet() == 1) throw AssertionError("fetch died")
                advertised
            })
        assertEquals(origin, routes.effective(origin))
        routes.networkChanged()
        awaitUntil { routes.effective(origin) == "http://10.0.0.5:3000" }
        assertEquals(2, reports.get())
    }

    @Test
    fun theNetworkCallbacksFirstReportOfTheNetworkInUseIsNotAChange() {
        val origin = "http://maple.lan:3000"
        val advertised = """{"available":true,"ip":"10.0.0.5","port":3000,"scheme":"http"}"""
        val routes = resolver(fetch = { _, _ -> advertised })
        assertEquals("http://10.0.0.5:3000", routes.effective(origin))
        val context = RuntimeEnvironment.getApplication()
        val manager = context.getSystemService(ConnectivityManager::class.java)
        val network = manager.activeNetwork!!
        routes.watchNetwork(context)
        val callback = shadowOf(manager).networkCallbacks.last()

        callback.onAvailable(network)
        Thread.sleep(300)
        assertEquals(0, routes.rechecks.get())

        callback.onAvailable(network)
        awaitUntil { routes.rechecks.get() == 1 }
        callback.onLost(network)
        awaitUntil { routes.rechecks.get() == 2 }
    }

    @Test
    fun aPortIsAcceptedOnlyAsAnIntegerInTheValidRange() {
        fun candidates(port: String) =
            LocalAddressReport.candidates("""{"available":true,"ip":"10.0.0.5","port":$port,"scheme":"http"}""")!!
                .map { it.origin }
        assertEquals(listOf("http://10.0.0.5:3000"), candidates("3000"))
        assertEquals(emptyList<String>(), candidates("4294967376"))
        assertEquals(emptyList<String>(), candidates("80.9"))
        assertEquals(emptyList<String>(), candidates("0"))
        assertEquals(emptyList<String>(), candidates("65536"))
        assertEquals(emptyList<String>(), candidates("\"3000\""))
    }

    private fun <T> timed(block: () -> T): Pair<Long, T> {
        val started = System.nanoTime()
        val value = block()
        return (System.nanoTime() - started) / 1_000_000 to value
    }
}
