package app.justmaple.aperture.cloud

import android.content.Context
import android.net.ConnectivityManager
import android.net.Network
import java.io.ByteArrayOutputStream
import java.io.IOException
import java.io.InputStream
import java.net.HttpURLConnection
import java.net.URI
import java.net.URL
import java.util.concurrent.CompletableFuture
import java.util.concurrent.Executors
import java.util.concurrent.ScheduledFuture
import java.util.concurrent.TimeUnit
import java.util.concurrent.TimeoutException
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicInteger
import org.json.JSONException
import org.json.JSONObject

/** Picks the base URL a data request goes to; the registered URL stays the identity of the connection. */
internal interface CloudRouting {
    fun effective(origin: String): String

    /** A request over [route] failed before the server answered. */
    fun failed(origin: String, route: String)

    object Registered : CloudRouting {
        override fun effective(origin: String) = origin

        override fun failed(origin: String, route: String) = Unit
    }
}

/** One address a server advertises for its own network; host and scheme are compared in lower case. */
internal class LocalEndpoint private constructor(val host: String, val port: Int, val scheme: String) {
    val origin = "$scheme://${if (':' in host) "[$host]" else host}:$port"

    fun matches(other: LocalEndpoint) = host == other.host && port == other.port && scheme == other.scheme

    companion object {
        fun of(host: String, port: Int, scheme: String): LocalEndpoint? {
            val bare = host.trim('[', ']').lowercase()
            val kind = scheme.lowercase()
            val usable =
                (kind == "http" || kind == "https") &&
                    port in 1..65535 &&
                    bare.isNotEmpty() &&
                    host.none { it.isWhitespace() || it in "/@?#" }
            return if (usable) LocalEndpoint(bare, port, kind) else null
        }
    }
}

/** The public `GET /api/network/local-address` answer: the managed HTTPS address first, the legacy ip:port second. */
internal object LocalAddressReport {
    fun candidates(text: String): List<LocalEndpoint>? {
        val json =
            try {
                JSONObject(text)
            } catch (_: JSONException) {
                return null
            }
        if (!json.optBoolean("available", false)) return emptyList()
        val secure = json.optJSONObject("https")?.let(::endpoint)?.takeIf { it.scheme == "https" }
        return listOfNotNull(secure, endpoint(json))
    }

    private fun endpoint(json: JSONObject): LocalEndpoint? {
        val host = json.opt("ip") as? String ?: return null
        val port =
            (json.opt("port") as? Number)
                ?.takeIf { it is Int || it is Long }
                ?.toLong()
                ?.takeIf { it in 1..65535 }
                ?.toInt() ?: return null
        return LocalEndpoint.of(host, port, json.opt("scheme") as? String ?: "http")
    }
}

internal data class CloudRouteTiming(
    val waitMillis: Long = 5_000,
    val debounceMillis: Long = 1_000,
    val reportTimeoutMillis: Int = 3_000,
    val probeTimeoutMillis: Int = 1_500,
)

/**
 * Prefers a server's LAN address over its registered URL while this device is on the same network.
 * An HTTPS registration only accepts HTTPS candidates, so tokens and photos never leave TLS.
 * State is shared by every client in the process; any failure means the registered URL.
 */
internal class CloudRoutes(
    private val timing: CloudRouteTiming = CloudRouteTiming(),
    private val eligible: (String) -> Boolean = { !isOnThisDevice(it) },
    private val fetch: (url: String, timeoutMillis: Int) -> String? = { url, timeout -> httpGet(url, timeout) },
) : CloudRouting, AutoCloseable {
    private class Server {
        var route: LocalEndpoint? = null
        var settled = false
        var resolving: CompletableFuture<LocalEndpoint?>? = null
        var networkChangedWhileResolving = false
    }

    internal val rechecks = AtomicInteger()
    private val lock = Any()
    private val servers = HashMap<String, Server>()
    private var debounced: ScheduledFuture<*>? = null
    private val executor =
        Executors.newScheduledThreadPool(2) { task ->
            Thread(task, "maple-cloud-routes").apply { isDaemon = true }
        }

    override fun effective(origin: String): String {
        if (!eligible(origin)) return origin
        val pending =
            synchronized(lock) {
                val server = servers.getOrPut(origin, ::Server)
                server.route?.let { return it.origin }
                if (server.settled) return origin
                server.resolving ?: start(origin, server)
            }
        return try {
            pending.get(timing.waitMillis, TimeUnit.MILLISECONDS)?.origin ?: origin
        } catch (_: TimeoutException) {
            synchronized(lock) { servers[origin]?.settled = true }
            origin
        } catch (_: InterruptedException) {
            Thread.currentThread().interrupt()
            origin
        }
    }

    override fun failed(origin: String, route: String) {
        synchronized(lock) {
            val server = servers[origin]?.takeIf { it.route?.origin == route } ?: return
            server.route = null
        }
        networkChanged()
    }

    fun networkChanged() {
        synchronized(lock) {
            debounced?.cancel(false)
            debounced =
                executor.schedule(
                    Runnable { knownOrigins().forEach(::recheck) },
                    timing.debounceMillis,
                    TimeUnit.MILLISECONDS,
                )
        }
    }

    override fun close() {
        executor.shutdownNow()
    }

    private fun knownOrigins() = synchronized(lock) { servers.keys.toList() }

    // A route that still answers is kept; only a dead one is dropped for a full resolve.
    private fun recheck(origin: String) {
        try {
            val working = synchronized(lock) { servers[origin]?.route }
            if (working != null && confirms(working)) return
            synchronized(lock) {
                val server = servers[origin] ?: return
                if (server.resolving != null) {
                    server.networkChangedWhileResolving = true
                    return
                }
                if (server.route != working) return
                server.route = null
                server.settled = true
                start(origin, server)
            }
        } finally {
            rechecks.incrementAndGet()
        }
    }

    private fun start(origin: String, server: Server): CompletableFuture<LocalEndpoint?> {
        val future = CompletableFuture<LocalEndpoint?>()
        server.resolving = future
        executor.execute {
            try {
                resolveUntilCurrent(origin, server, future)
            } catch (_: Throwable) {
                publish(server, future, null)
            }
        }
        return future
    }

    // The stale check and the publication share one lock hold, so a network change cannot fall between them.
    private tailrec fun resolveUntilCurrent(
        origin: String,
        server: Server,
        future: CompletableFuture<LocalEndpoint?>,
    ) {
        val winner = resolve(origin)
        val stale =
            synchronized(lock) {
                if (server.networkChangedWhileResolving) {
                    server.networkChangedWhileResolving = false
                    true
                } else {
                    settle(server, winner)
                    false
                }
            }
        if (stale) resolveUntilCurrent(origin, server, future) else future.complete(winner)
    }

    private fun publish(server: Server, future: CompletableFuture<LocalEndpoint?>, winner: LocalEndpoint?) {
        synchronized(lock) { settle(server, winner) }
        future.complete(winner)
    }

    private fun settle(server: Server, winner: LocalEndpoint?) {
        server.route = winner
        server.settled = true
        server.resolving = null
    }

    private fun resolve(origin: String): LocalEndpoint? {
        val report = report(origin, timing.reportTimeoutMillis) ?: return null
        val secureOnly = origin.startsWith("https://", ignoreCase = true)
        return report.filter { !secureOnly || it.scheme == "https" }.firstOrNull(::confirms)
    }

    // Only a server that echoes the same address back proves the candidate is this Maple server.
    private fun confirms(endpoint: LocalEndpoint): Boolean =
        report(endpoint.origin, timing.probeTimeoutMillis)?.any(endpoint::matches) == true

    private fun report(origin: String, timeoutMillis: Int): List<LocalEndpoint>? =
        fetch("$origin/api/network/local-address", timeoutMillis)?.let(LocalAddressReport::candidates)

    // A server is resolved on its first request, so the callback's first report of the network already in use is no change.
    internal fun watchNetwork(context: Context) {
        val manager = context.getSystemService(ConnectivityManager::class.java) ?: return
        val initial = AtomicBoolean(manager.activeNetwork != null)
        manager.registerDefaultNetworkCallback(
            object : ConnectivityManager.NetworkCallback() {
                override fun onAvailable(network: Network) {
                    if (!initial.getAndSet(false)) networkChanged()
                }

                override fun onLost(network: Network) = networkChanged()
            }
        )
    }

    companion object {
        private const val REPORT_LIMIT = 64 * 1024
        private val LOOPBACK_V4 = Regex("127(\\.\\d{1,3}){3}")

        @Volatile private var instance: CloudRoutes? = null

        /** The one resolver of this process, re-checked whenever the default network changes. */
        fun shared(context: Context): CloudRoutes =
            instance
                ?: synchronized(this) {
                    instance
                        ?: CloudRoutes().also {
                            it.watchNetwork(context.applicationContext)
                            instance = it
                        }
                }

        fun httpGet(url: String, timeoutMillis: Int): String? =
            try {
                val connection = URL(url).openConnection() as HttpURLConnection
                try {
                    connection.instanceFollowRedirects = false
                    connection.connectTimeout = timeoutMillis
                    connection.readTimeout = timeoutMillis
                    if (connection.responseCode == 200) connection.inputStream.use(::boundedText) else null
                } finally {
                    connection.disconnect()
                }
            } catch (_: IOException) {
                null
            }

        private fun boundedText(input: InputStream): String? {
            val output = ByteArrayOutputStream()
            val buffer = ByteArray(4096)
            while (true) {
                val count = input.read(buffer)
                if (count < 0) break
                if (output.size() + count > REPORT_LIMIT) return null
                output.write(buffer, 0, count)
            }
            return String(output.toByteArray(), Charsets.UTF_8)
        }

        // A server on this device or behind the emulator's host alias has no LAN address worth preferring.
        private fun isOnThisDevice(origin: String): Boolean {
            val host = runCatching { URI(origin).host }.getOrNull()?.lowercase() ?: return false
            return host == "localhost" || host == "[::1]" || host == "10.0.2.2" || LOOPBACK_V4.matches(host)
        }
    }
}
