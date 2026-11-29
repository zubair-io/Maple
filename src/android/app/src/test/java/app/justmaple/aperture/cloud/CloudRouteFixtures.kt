package app.justmaple.aperture.cloud

import android.util.Base64
import com.sun.net.httpserver.HttpServer
import java.net.InetSocketAddress
import java.util.concurrent.CopyOnWriteArrayList
import java.util.concurrent.CountDownLatch
import java.util.concurrent.atomic.AtomicInteger

internal const val ROUTE_TEST_SERVER_ID = "0f3c2c1e-4a5b-4c6d-8e9f-0a1b2c3d4e5f"

/** An in-process Maple server: it answers the LAN report, counts how often, and logs every other request. */
internal class RouteNode : AutoCloseable {
    private val server = HttpServer.create(InetSocketAddress("127.0.0.1", 0), 0)
    val port = server.address.port
    val origin = "http://127.0.0.1:$port"
    private val log = CopyOnWriteArrayList<String>()
    private val reports = AtomicInteger()
    private val answered = AtomicInteger()

    /** Null answers the report with a 404. */
    @Volatile var report: String? = null
    @Volatile var reportGate: CountDownLatch? = null
    @Volatile var answer: (method: String, path: String, authorization: String) -> Int = { _, _, _ -> 200 }
    @Volatile var bodyFor: (path: String) -> String = { "from $port" }
    @Volatile var dropConnections = false

    val reportRequests get() = reports.get()

    /** Report requests whose answer has been written, so the answer a test changes next is not racing a read. */
    val answeredReports get() = answered.get()
    val dataRequests get() = log.toList()

    init {
        server.createContext("/") { exchange ->
            exchange.requestBody.use { it.readBytes() }
            val path = exchange.requestURI.path
            if (path == "/api/network/local-address") {
                reports.incrementAndGet()
                reportGate?.await()
                val text = report
                val bytes = (text ?: "{}").toByteArray()
                exchange.sendResponseHeaders(if (text == null) 404 else 200, bytes.size.toLong())
                exchange.responseBody.use { it.write(bytes) }
                answered.incrementAndGet()
            } else {
                val authorization = exchange.requestHeaders.getFirst("Authorization") ?: "-"
                log += "${exchange.requestMethod} ${exchange.requestURI} $authorization"
                if (dropConnections) {
                    exchange.close()
                    return@createContext
                }
                val status = answer(exchange.requestMethod, path, authorization)
                val bytes = bodyFor(path).toByteArray()
                exchange.sendResponseHeaders(status, bytes.size.toLong())
                exchange.responseBody.use { it.write(bytes) }
            }
        }
        server.start()
    }

    /** What this node says about where it can be reached: its own address, optionally a managed HTTPS one first. */
    fun advertise(target: RouteNode, https: String? = null): String =
        advertise("127.0.0.1", target.port, "http", https)

    fun advertise(ip: String, port: Int, scheme: String, https: String? = null): String =
        buildString {
            append("""{"available":true,"ip":"$ip","port":$port,"scheme":"$scheme"""")
            if (https != null) append(""","https":$https""")
            append("}")
        }

    override fun close() {
        reportGate?.countDown()
        server.stop(0)
    }
}

internal class RouteSessions(initial: CloudServer) : CloudSessions {
    private var current = listOf(initial)

    @Synchronized override fun servers() = current

    @Synchronized
    override fun save(server: CloudServer) {
        current = current.filter { it.id != server.id } + server
    }

    @Synchronized
    override fun remove(id: String) {
        current = current.filter { it.id != id }
    }
}

internal fun routeToken(version: Int): String {
    fun part(json: String) = Base64.encodeToString(json.toByteArray(), Base64.URL_SAFE or Base64.NO_WRAP or Base64.NO_PADDING)
    return "${part("{\"alg\":\"HS256\"}")}.${part("{\"sub\":\"ann\",\"v\":$version}")}.signature"
}

internal fun awaitUntil(timeoutMillis: Long = 5_000, condition: () -> Boolean) {
    val deadline = System.nanoTime() + timeoutMillis * 1_000_000
    while (!condition()) {
        check(System.nanoTime() < deadline) { "Condition not reached in $timeoutMillis ms" }
        Thread.sleep(10)
    }
}
