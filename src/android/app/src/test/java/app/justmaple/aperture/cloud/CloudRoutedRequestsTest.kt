package app.justmaple.aperture.cloud

import java.io.ByteArrayOutputStream
import java.io.IOException
import org.json.JSONObject
import org.junit.After
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** Data requests take the LAN route; sign-in, refresh and logout stay on the registered server. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [36])
class CloudRoutedRequestsTest {
    private val identity = RouteNode()
    private val local = RouteNode()
    private val id = ROUTE_TEST_SERVER_ID
    private val sessions = RouteSessions(CloudServer(id, identity.origin, routeToken(1), "r1"))
    private val routes =
        CloudRoutes(CloudRouteTiming(debounceMillis = 60_000), { true }, { url, timeout -> CloudRoutes.httpGet(url, timeout) })
    private val http = CloudHttp(sessions, routes)
    private val folderPath = "/api/folder/lib/Trip?limit=500"

    init {
        identity.report = identity.advertise(local)
        local.report = local.advertise(local)
    }

    @After
    fun stop() {
        routes.close()
        identity.close()
        local.close()
    }

    @Test
    fun aFolderPageAndAThumbnailGoToTheLocalServerWithTheBearer() {
        val page = http.request(id, folderPath)
        assertEquals("from ${local.port}", page.text())

        val tile = ByteArrayOutputStream()
        http.download(id, "/api/thumb/abc", tile)
        assertEquals("from ${local.port}", tile.toString(Charsets.UTF_8))

        val bearer = "Bearer ${routeToken(1)}"
        assertEquals(listOf("GET $folderPath $bearer", "GET /api/thumb/abc $bearer"), local.dataRequests)
        assertEquals(emptyList<String>(), identity.dataRequests)
    }

    @Test
    fun withoutARouterEverythingStaysOnTheRegisteredServer() {
        val plain = CloudHttp(sessions)
        assertEquals("from ${identity.port}", plain.request(id, folderPath).text())
        assertEquals(0, identity.reportRequests)
        assertEquals(emptyList<String>(), local.dataRequests)
    }

    @Test
    fun aTokenRefreshGoesToTheRegisteredServerAndTheRetryBackToTheLocalOne() {
        local.answer = { _, _, authorization -> if (authorization == "Bearer ${routeToken(1)}") 401 else 200 }
        identity.bodyFor = { path ->
            if (path == "/api/auth/refresh")
                JSONObject().put("access_token", routeToken(2)).put("refresh_token", "r2").toString()
            else "from ${identity.port}"
        }

        assertEquals(200, http.request(id, folderPath).status)

        assertEquals(listOf("POST /api/auth/refresh -"), identity.dataRequests)
        assertEquals(
            listOf("GET $folderPath Bearer ${routeToken(1)}", "GET $folderPath Bearer ${routeToken(2)}"),
            local.dataRequests,
        )
        assertEquals("r2", sessions.servers().single().refresh)
    }

    @Test
    fun logoutGoesToTheRegisteredServerEvenWhileTheLocalRouteIsInUse() {
        http.request(id, folderPath)
        assertEquals(1, local.dataRequests.size)

        http.disconnect(id)

        assertEquals(listOf("POST /api/auth/logout -"), identity.dataRequests)
        assertEquals(1, local.dataRequests.size)
        assertTrue(sessions.servers().isEmpty())
    }

    @Test
    fun aLocalServerThatStopsAnsweringIsAskedOnceThenTheRegisteredServerIsUsed() {
        assertEquals("from ${local.port}", http.request(id, folderPath).text())
        local.close()

        assertEquals("from ${identity.port}", http.request(id, folderPath).text())
        assertEquals(listOf("GET $folderPath Bearer ${routeToken(1)}"), identity.dataRequests)

        assertEquals("from ${identity.port}", http.request(id, folderPath).text())
        assertEquals(2, identity.dataRequests.size)
        assertEquals(identity.origin, routes.effective(identity.origin))
        assertEquals("the failed route is dropped, not resolved again at once", 1, identity.reportRequests)
    }

    @Test
    fun aDownloadOverALocalRouteThatIsGoneFallsBackBeforeAnyByteIsRead() {
        http.request(id, folderPath)
        local.close()

        val output = ByteArrayOutputStream()
        http.download(id, "/api/image/x", output)

        assertEquals("from ${identity.port}", output.toString(Charsets.UTF_8))
    }

    @Test
    fun anHttpErrorFromTheLocalServerIsReportedAndNeverRetried() {
        local.answer = { _, _, _ -> 500 }

        assertEquals(500, http.request(id, folderPath).status)

        assertEquals(1, local.dataRequests.size)
        assertEquals(emptyList<String>(), identity.dataRequests)
        assertEquals(local.origin, routes.effective(identity.origin))
    }

    @Test
    fun aPostThatFailsOverTheLocalRouteIsSentExactlyOnceAndTheRouteIsDropped() {
        http.request(id, folderPath)
        local.dropConnections = true

        assertThrows(IOException::class.java) { http.request(id, "/api/pano/stitch", "POST", "{}", emptyMap()) }

        assertEquals(1, local.dataRequests.count { it.startsWith("POST /api/pano/stitch") })
        assertEquals(emptyList<String>(), identity.dataRequests)
        assertEquals(identity.origin, routes.effective(identity.origin))
    }
}
