package net.sidenav.app.core

import org.json.JSONArray
import org.json.JSONObject

data class LatLon(val lat: Double, val lon: Double)

enum class Side(val wire: String) {
    RIGHT("right"), LEFT("left"), ANY("any");

    companion object {
        fun of(s: String?): Side? = entries.firstOrNull { it.wire == s }
    }
}

enum class Optimize(val wire: String) { TIME("time"), DISTANCE("distance") }

enum class PlaceKind { ADDRESS, STREET, LOCALITY, POI }

data class Place(
    val kind: PlaceKind,
    val label: String,
    val point: LatLon,
    val name: String,
    val street: String?,
    val housenumber: String?,
    val postcode: String?,
    val city: String?,
    val osmTag: String,
    /** The street the route must end on; null for towns and villages. */
    val targetStreet: String?,
    /** False when the point is only somewhere on the street or a town's centre: routed with [Side.ANY]. */
    val sideMatters: Boolean = kind == PlaceKind.ADDRESS || kind == PlaceKind.POI,
    /** Set when this stands in for what was typed: "Hausnummer 37 nicht gefunden – Straße". */
    val hint: String? = null,
) {
    /** The side to ask the router for: the one picked, unless the point has no side. */
    fun sideFor(picked: Side): Side = if (sideMatters) picked else Side.ANY
}

data class Step(
    val kind: String,
    val modifier: String?,
    val road: String,
    val exit: Int?,
    val location: LatLon,
    val atM: Double,
    val distanceM: Double,
    /** German instruction, as shown. */
    val text: String,
    /** German phrase to speak, lower case, without timing ("links abbiegen auf die Plinganserstraße, B elf"). */
    val say: String = "",
    /** The same without the road, for "Danach …". */
    val sayShort: String = "",
    /** Lanes on the approach, left to right; null where the map has no lane arrows. */
    val lanes: List<Lane>? = null,
    /** Lane advice spoken with the announcement before the manoeuvre ("die linke Spur benutzen"); empty without. */
    val sayLanes: String = "",
    /** Motorway exit number ("26") on exits and at interchanges; null without (or from older maps). */
    val exitRef: String? = null,
    /** The junction's name ("Landsberg-Ost", "Dreieck München-Süd-West"). */
    val junction: String? = null,
    /** Signposted destinations of the way taken ("Lindau", "Memmingen"). */
    val destinations: List<String> = emptyList(),
    /** Signposted road numbers ("A 99"). */
    val destinationRefs: List<String> = emptyList(),
    /** The destinations to show: [destinations] without those repeating the junction's or road's name, with symbols. */
    val signs: List<Sign> = emptyList(),
)

/** A signposted destination as shown, with the sign's `destination:symbol` ("airport"; null without). */
data class Sign(val name: String, val symbol: String? = null)

/**
 * One lane before a manoeuvre: its arrows as OSM names ("left", "through", "slight_right", …; "none" without
 * arrows), whether to take it, the arrow that fits ([use], only on lanes to take) and whether cars may use it.
 */
data class Lane(val dirs: List<String>, val ok: Boolean, val use: String? = null, val car: Boolean = true)

data class Route(
    val distanceM: Double,
    val durationS: Double,
    val geometry: List<LatLon>,
    val steps: List<Step>,
    /** The side the destination is actually on when arriving; null at the end of a dead end. */
    val arriveSide: Side?,
    val requestedSide: Side,
    val sideSatisfied: Boolean,
    val targetStreetFound: Boolean?,
    /** Posted speed limits along the route, as change points (see [SpeedLimit]). */
    val limits: List<LimitChange> = emptyList(),
    /** The street along the route, as change points (see [StreetName]); empty from an older bridge. */
    val names: List<NameChange> = emptyList(),
    /** Seconds of [durationS] lost in jams on the route (live traffic). */
    val trafficS: Double = 0.0,
)

sealed interface RouteResult {
    data class Ok(val route: Route) : RouteResult
    data class Failed(val code: String, val message: String) : RouteResult
}

data class RouteRequest(
    val from: LatLon,
    val to: LatLon,
    val side: Side,
    val targetStreet: String?,
    val optimize: Optimize,
    /** Compass direction the car is facing, when known (GPS bearing while moving). */
    val heading: Double? = null,
) {
    fun toJson(): String = JSONObject().apply {
        put("from", JSONArray().put(from.lat).put(from.lon))
        put("to", JSONArray().put(to.lat).put(to.lon))
        put("side", side.wire)
        put("target_street", targetStreet ?: JSONObject.NULL)
        put("optimize", optimize.wire)
        put("heading", heading ?: JSONObject.NULL)
    }.toString()
}

/** Parsing of the bridge's JSON. Plain functions, so the JVM unit tests can run them. */
object Json {
    fun places(json: String): List<Place> {
        val a = JSONArray(json)
        return (0 until a.length()).map { place(a.getJSONObject(it)) }
    }

    fun place(o: JSONObject): Place {
        val p = Place(
            kind = when (o.getString("kind")) {
                "address" -> PlaceKind.ADDRESS
                "street" -> PlaceKind.STREET
                "locality" -> PlaceKind.LOCALITY
                else -> PlaceKind.POI
            },
            label = o.getString("label"),
            point = LatLon(o.getDouble("lat"), o.getDouble("lon")),
            name = o.getString("name"),
            street = o.str("street"),
            housenumber = o.str("housenumber"),
            postcode = o.str("postcode"),
            city = o.str("city"),
            osmTag = o.getString("osm_tag"),
            targetStreet = o.str("target_street"),
            hint = if (o.has("hint")) o.str("hint") else null,
        )
        // destinations saved before "side_matters" existed keep the default, from the kind
        return if (o.has("side_matters")) p.copy(sideMatters = o.getBoolean("side_matters")) else p
    }

    fun routeResult(json: String): RouteResult {
        val o = JSONObject(json)
        if (!o.getBoolean("ok")) return RouteResult.Failed(o.getString("error"), o.optString("message"))
        val r = o.getJSONObject("route")
        val geo = r.getJSONArray("geometry")
        val steps = r.getJSONArray("steps")
        val limits = r.getJSONArray("limits")
        val names = r.optJSONArray("names") ?: JSONArray()
        return RouteResult.Ok(
            Route(
                distanceM = r.getDouble("distance_m"),
                durationS = r.getDouble("duration_s"),
                geometry = (0 until geo.length()).map { latLon(geo.getJSONObject(it)) },
                steps = (0 until steps.length()).map { step(steps.getJSONObject(it)) },
                arriveSide = Side.of(r.str("arrive_side")),
                requestedSide = Side.of(r.str("requested_side")) ?: Side.ANY,
                sideSatisfied = r.getBoolean("side_satisfied"),
                targetStreetFound = if (r.isNull("target_street_found")) null else r.getBoolean("target_street_found"),
                limits = (0 until limits.length()).map { i ->
                    limits.getJSONArray(i).let { LimitChange(it.getDouble(0), it.getInt(1)) }
                },
                names = (0 until names.length()).map { i ->
                    names.getJSONArray(i).let { NameChange(it.getDouble(0), it.getString(1)) }
                },
                trafficS = r.optDouble("traffic_s", 0.0),
            )
        )
    }

    fun correctionsCheck(json: String): CorrectionsCheck {
        val o = JSONObject(json)
        if (!o.getBoolean("ok")) return CorrectionsCheck(o.getString("message"), 0, emptyList())
        val a = o.getJSONArray("unmatched")
        return CorrectionsCheck(
            error = null,
            count = o.getInt("count"),
            unmatched = (0 until a.length()).map { i ->
                val u = a.getJSONObject(i)
                val at = u.getJSONArray("at")
                Unmatched(u.getInt("index"), u.getString("kind"), LatLon(at.getDouble(0), at.getDouble(1)), u.str("note"))
            },
        )
    }

    private fun step(o: JSONObject) = Step(
        kind = o.getString("kind"),
        modifier = o.str("modifier"),
        road = o.getString("road"),
        exit = if (o.isNull("exit")) null else o.getInt("exit"),
        location = latLon(o.getJSONObject("location")),
        atM = o.getDouble("at_m"),
        distanceM = o.getDouble("distance_m"),
        text = o.getString("text"),
        say = o.optString("say"),
        sayShort = o.optString("say_short"),
        lanes = o.optJSONArray("lanes")?.let { a -> (0 until a.length()).map { lane(a.getJSONObject(it)) } },
        sayLanes = o.optString("say_lanes"),
        exitRef = o.optString("exit_ref").ifEmpty { null },
        junction = o.optString("junction").ifEmpty { null },
        destinations = strings(o.optJSONArray("destinations")),
        destinationRefs = strings(o.optJSONArray("destination_refs")),
        signs = o.optJSONArray("signs")?.let { a ->
            (0 until a.length()).map { a.getJSONObject(it).let { x -> Sign(x.getString("name"), x.str("symbol")) } }
        } ?: emptyList(),
    )

    private fun strings(a: JSONArray?): List<String> = if (a == null) emptyList() else (0 until a.length()).map { a.getString(it) }

    private fun lane(o: JSONObject): Lane {
        val d = o.getJSONArray("dirs")
        return Lane(
            dirs = (0 until d.length()).map { d.getString(it) },
            ok = o.getBoolean("ok"),
            use = o.str("use"),
            car = o.optBoolean("car", true),
        )
    }

    private fun latLon(o: JSONObject) = LatLon(o.getDouble("lat"), o.getDouble("lon"))

    /** A string field, or null when missing or JSON null (optString would give "null"). */
    private fun JSONObject.str(k: String): String? = if (isNull(k)) null else getString(k)
}
