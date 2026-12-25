package net.sidenav.app.core

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import org.json.JSONArray
import org.json.JSONObject
import java.net.HttpURLConnection
import java.net.URL
import kotlin.math.abs
import kotlin.math.cos
import kotlin.math.sqrt

/** A jam or closure on a road of the region, as the bridge read it (`bridge/src/traffic.rs`). */
data class TrafficEvent(
    val id: String,
    val jam: Boolean,
    val title: String,
    val subtitle: String,
    /** Seconds lost (jams), 0 for closures. */
    val delayS: Double,
    /** Points about 100 m apart, in the direction of travel. */
    val line: List<LatLon>,
)

/** What the bridge made of the answers: the events in use and how many records it could not use. */
data class TrafficInfo(val events: List<TrafficEvent>, val records: Int, val outside: Int, val unmatched: Int)

/**
 * Live traffic from the Autobahn GmbH des Bundes (verkehr.autobahn.de): best effort, online only, "ohne Gewähr".
 * Only the region's motorways are asked for; nothing about the phone or its position is sent.
 */
object Traffic {
    const val CREDIT = "Verkehrsmeldungen: Autobahn GmbH des Bundes, ohne Gewähr"
    private const val BASE = "https://verkehr.autobahn.de/o/autobahn/"
    private const val MAX_BYTES = 8 shl 20

    /** How far an event's point may lie from the route, metres, and how much its direction may differ, degrees. */
    private const val NEAR_M = 30.0
    private const val HEADING_DEG = 60.0

    /**
     * Fetches the warnings and closures of [roads] ("A9", …) at once, each with [timeoutMs]: a JSON array of the
     * answers that came, for [Engine.setTraffic]; null when none came (offline).
     */
    suspend fun fetch(roads: List<String>, userAgent: String, timeoutMs: Int = 10_000): String? = coroutineScope {
        val answers = roads.flatMap { r -> listOf("warning", "closure").map { r to it } }.map { (road, service) ->
            async(Dispatchers.IO) {
                withTimeoutOrNull(timeoutMs + 2_000L) { runCatching { get("$BASE$road/services/$service", userAgent, timeoutMs) }.getOrNull() }
            }
        }.awaitAll().filterNotNull()
        if (answers.isEmpty()) null else answers.joinToString(",", "[", "]")
    }

    /** One answer: a JSON object, else null (no content, an error page). */
    private suspend fun get(url: String, userAgent: String, timeoutMs: Int): String? = withContext(Dispatchers.IO) {
        val c = URL(url).openConnection() as HttpURLConnection
        c.connectTimeout = timeoutMs
        c.readTimeout = timeoutMs
        c.setRequestProperty("User-Agent", userAgent)
        c.setRequestProperty("Accept", "application/json")
        try {
            if (c.responseCode != 200) return@withContext null
            val text = c.inputStream.use { input ->
                val out = java.io.ByteArrayOutputStream()
                val buf = ByteArray(16384)
                while (true) {
                    val n = input.read(buf)
                    if (n < 0) break
                    out.write(buf, 0, n)
                    if (out.size() > MAX_BYTES) return@withContext null
                }
                out.toString("UTF-8")
            }
            text.takeIf { runCatching { JSONObject(it) }.isSuccess }
        } finally {
            c.disconnect()
        }
    }

    /** The bridge's answer (`Engine::set_traffic`); null when it could not read the answers. */
    fun parse(json: String): TrafficInfo? {
        val o = JSONObject(json)
        if (!o.getBoolean("ok")) return null
        val a = o.getJSONArray("events")
        return TrafficInfo(
            events = (0 until a.length()).map { i ->
                val e = a.getJSONObject(i)
                val line = e.getJSONArray("line")
                TrafficEvent(
                    id = e.getString("id"),
                    jam = e.getString("kind") == "jam",
                    title = e.getString("title"),
                    subtitle = e.getString("subtitle"),
                    delayS = e.getDouble("delay_s"),
                    line = (0 until line.length()).map { j -> line.getJSONArray(j).let { LatLon(it.getDouble(0), it.getDouble(1)) } },
                )
            },
            records = o.getInt("records"),
            outside = o.getInt("outside"),
            unmatched = o.getInt("unmatched"),
        )
    }

    /** The motorway list from the bridge (`Engine::motorways`). */
    fun roads(json: String): List<String> = JSONArray(json).let { a -> (0 until a.length()).map { a.getString(it) } }

    /**
     * Whether [e] lies on [route] from [fromM] metres on: one of its points within [NEAR_M] of the route, the route
     * running the same way there (so the other carriageway does not count).
     */
    fun onRoute(e: TrafficEvent, route: List<LatLon>, fromM: Double = 0.0): Boolean {
        if (e.line.size < 2 || route.size < 2) return false
        val start = DoubleArray(route.size) // metres from the route's start to each point
        for (i in 1 until route.size) start[i] = start[i - 1] + Format.metres(route[i - 1], route[i])
        return e.line.indices.any { i ->
            val p = e.line[i]
            val h = if (i + 1 < e.line.size) Format.bearing(p, e.line[i + 1]) else Format.bearing(e.line[i - 1], p)
            (1 until route.size).any { j ->
                val (a, b) = route[j - 1] to route[j]
                if (start[j] < fromM || angle(Format.bearing(a, b), h) > HEADING_DEG) return@any false
                val (d, k) = project(p, a, b)
                d <= NEAR_M && start[j - 1] + k * (start[j] - start[j - 1]) >= fromM
            }
        }
    }

    /** Below this many seconds of jams on a route the overview shows no jam, neither as text nor on the map. */
    const val SHOWN_S = 30.0

    /**
     * The lines of the jams to draw on the overview of [route]: those on it, but only when its jam time [trafficS]
     * is shown as well ("inkl. … Stau"), so the map and the text agree.
     */
    fun jamsShown(events: List<TrafficEvent>, route: List<LatLon>, trafficS: Double): List<List<LatLon>> =
        if (trafficS < SHOWN_S) emptyList() else events.filter { it.jam && onRoute(it, route) }.map { it.line }

    /**
     * A jam or closure on the rest of the route that [before] did not have (a closure first): time for a new route.
     * Null when there is none.
     */
    fun newOnRoute(before: List<TrafficEvent>, now: List<TrafficEvent>, route: List<LatLon>, fromM: Double): TrafficEvent? {
        val old = before.map { it.id }.toSet()
        return now.filter { it.id !in old && onRoute(it, route, fromM) }.minByOrNull { if (it.jam) 1 else 0 }
    }

    /** Metres from [p] to the segment [a]–[b] and where along it (0…1) it is nearest (local flat projection). */
    private fun project(p: LatLon, a: LatLon, b: LatLon): Pair<Double, Double> {
        val kx = 111_320.0 * cos(Math.toRadians(p.lat))
        val ky = 110_540.0
        val (ax, ay) = (a.lon - p.lon) * kx to (a.lat - p.lat) * ky
        val (bx, by) = (b.lon - p.lon) * kx to (b.lat - p.lat) * ky
        val (dx, dy) = bx - ax to by - ay
        val l2 = dx * dx + dy * dy
        val t = if (l2 == 0.0) 0.0 else (-(ax * dx + ay * dy) / l2).coerceIn(0.0, 1.0)
        val (x, y) = ax + t * dx to ay + t * dy
        return sqrt(x * x + y * y) to t
    }

    private fun angle(a: Double, b: Double): Double = abs(((a - b + 540) % 360) - 180)
}
