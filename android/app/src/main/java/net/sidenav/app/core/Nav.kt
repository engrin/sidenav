package net.sidenav.app.core

import java.util.Locale
import kotlin.math.abs
import kotlin.math.atan2
import kotlin.math.cos
import kotlin.math.max
import kotlin.math.min
import kotlin.math.roundToInt
import kotlin.math.sqrt

/** One position from GPS or the simulation. [speed] in m/s, [bearing] in compass degrees (null when standing). */
data class Fix(val at: LatLon, val speed: Double, val bearing: Double?, val accuracy: Double)

/** Where the driver is on the route, after one [Fix]. */
data class NavState(
    /** Metres driven along the route. */
    val along: Double,
    /** The position snapped onto the route, and the route's direction there (for the map). */
    val snapped: LatLon,
    val bearing: Double,
    /** Several fixes in a row away from the route: compute a new one. */
    val offRoute: Boolean,
    /** Index of the next step in [Route.steps] (the arrival at the end). */
    val next: Int,
    val toNext: Double,
    /** The step after [next] when it follows within seconds ("Danach …"), else null. */
    val then: Int?,
    val remainingM: Double,
    val remainingS: Double,
    val arrived: Boolean,
    val speed: Double,
    /** No GPS: the position is estimated along the route ([Navigator.coast]). */
    val estimated: Boolean = false,
)

/**
 * Follows a route with GPS fixes: snaps each fix onto the route, finds the next step and says when to announce it.
 * Announcements are timed by seconds to the manoeuvre (the design's "Ansageplan"): an early one ≈60 s before, one
 * ≈20 s before (with the lane advice, [Step.sayLanes]), "Jetzt …" ≈5 s before, "Danach …" when the next manoeuvre follows within 10 s, the destination side
 * ≈20 s before arriving, and the arrival. Plain Kotlin, no Android: the unit tests drive it.
 *
 * [announceStart]: speak the departure ("Fahren Sie Richtung …") on the first fix. [intro]: said in front of the first
 * fix's speech ("Route wurde neu berechnet.", [Reroute]). [before]: the navigator this one replaces; the steps both
 * routes share (same phrase, same distance to the destination) keep their announcement stages, so none is said twice.
 */
class Navigator(val route: Route, announceStart: Boolean = true, private var intro: String? = null, before: Navigator? = null) {
    private val pts = route.geometry
    /** Metres from the start to each point of the geometry. */
    private val cum = DoubleArray(pts.size)
    private var seg = -1 // segment of the last match; -1: search the whole route
    private var along = 0.0
    private var lastV = 0.0 // speed at the last fix on the route, for [coast]
    private var coastS = 0.0 // seconds and metres coasted since that fix
    private var coastM = 0.0
    private var away = 0 // fixes in a row off the route
    private var arrived = false
    private var startSaid = !announceStart
    /** Speak the lane advice ("Fahrspur ansagen" in "Sprachausgabe"); the lane strip shows either way. */
    var sayLanes = true
    /** Per step, the last announcement stage spoken: 1 early, 2 near, 3 now. */
    private val said = IntArray(route.steps.size)

    init {
        for (i in 1 until pts.size) cum[i] = cum[i - 1] + Format.metres(pts[i - 1], pts[i])
        if (before != null) for (i in 1 until route.steps.size) {
            val s = route.steps[i]
            val j = before.route.steps.indices.firstOrNull {
                val o = before.route.steps[it]
                it > 0 && o.say == s.say && o.kind == s.kind &&
                    abs((before.route.distanceM - o.atM) - (route.distanceM - s.atM)) < SAME_STEP_M
            }
            if (j != null) said[i] = before.said[j]
        }
    }

    private val total = if (pts.isEmpty()) 0.0 else cum.last()

    /** Updates the position; returns the new state and what to say now (usually nothing). */
    fun update(f: Fix): Pair<NavState, List<String>> {
        val m = match(f)
        val limit = max(OFF_ROUTE_M, f.accuracy * 1.5)
        if (m == null || m.dist > limit) away++ else away = 0
        val off = away >= OFF_ROUTE_FIXES
        if (m != null && m.dist <= limit) {
            seg = m.seg
            along = m.along
            lastV = f.speed
            coastS = 0.0
            coastM = 0.0
        }
        val end = pts.lastOrNull() ?: f.at
        return state(f.speed, off, Format.metres(f.at, end) < ARRIVED_M, m?.point ?: f.at, m?.bearing ?: f.bearing ?: 0.0, false)
    }

    /**
     * No GPS for [dt] seconds (a tunnel): moves on along the route at the speed of the last fix on it, at most
     * [COAST_MAX_SPEED], for at most [COAST_MAX_S] in all. Never leaves the route (no off-route), never arrives.
     * Null (nothing changes) before the first fix on the route, when standing, off the route or after the limit.
     * The next real fix is matched from the last real one on, so being behind or ahead of the estimate is fine.
     */
    fun coast(dt: Double): Pair<NavState, List<String>>? {
        if (seg < 0 || arrived || away >= OFF_ROUTE_FIXES || lastV <= 1.0 || coastS >= COAST_MAX_S) return null
        val v = min(lastV, COAST_MAX_SPEED)
        val to = max(along, min(along + v * min(dt, COAST_MAX_S - coastS), total - ARRIVED_M - 1))
        coastS += dt
        coastM += to - along
        along = to
        var i = seg
        while (i < pts.size - 2 && cum[i + 1] <= along) i++
        val len = cum[i + 1] - cum[i]
        val t = if (len == 0.0) 0.0 else ((along - cum[i]) / len).coerceIn(0.0, 1.0)
        val a = pts[i]
        val b = pts[i + 1]
        val p = LatLon(a.lat + t * (b.lat - a.lat), a.lon + t * (b.lon - a.lon))
        return state(v, false, false, p, Format.bearing(a, b), true)
    }

    /** State and speech at [along]; [atEnd]: the fix is at the route's end. */
    private fun state(
        speed: Double, off: Boolean, atEnd: Boolean, point: LatLon, bearing: Double, estimated: Boolean,
    ): Pair<NavState, List<String>> {
        val speech = mutableListOf<String>()
        val v = if (speed > 1.0) max(speed, MIN_SPEED) else TOWN_SPEED
        if (!arrived && !off && (total - along < ARRIVED_M || atEnd)) {
            arrived = true
            speech += route.steps.last().text
        }
        val next = route.steps.indices.firstOrNull { it > 0 && route.steps[it].atM > along + 2 } ?: route.steps.lastIndex
        val toNext = max(0.0, route.steps[next].atM - along)
        val then = (next + 1).takeIf { it < route.steps.size && (route.steps[it].atM - route.steps[next].atM) / v < DANACH_S }

        if (!startSaid) {
            startSaid = true
            if (route.steps.isNotEmpty() && route.steps[0].say.isNotEmpty() && toNext > v * NEAR_S) {
                speech += sentence(route.steps[0].say)
            }
        }
        if (!off && !arrived) announce(next, toNext, v)?.let { speech += it }
        intro?.let {
            intro = null
            if (speech.isEmpty()) speech += it else speech[0] = it + " " + speech[0]
        }

        val remaining = max(0.0, total - along)
        val state = NavState(
            along = along,
            snapped = point,
            bearing = bearing,
            offRoute = off,
            next = next,
            toNext = toNext,
            then = then,
            remainingM = remaining,
            remainingS = if (total > 0) route.durationS * remaining / total else 0.0,
            arrived = arrived,
            speed = speed,
            estimated = estimated,
        )
        return state to speech
    }

    /** The announcement due for step [i] at [d] metres and speed [v], once per stage. */
    private fun announce(i: Int, d: Double, v: Double): String? {
        val st = route.steps[i]
        val arrive = i == route.steps.lastIndex
        val stage = when {
            arrive && d <= max(v * NEAR_S, 150.0) -> 2
            arrive -> 0
            d <= max(v * NOW_S, 30.0) -> 3
            d <= max(v * NEAR_S, 150.0) -> 2
            // early only with time to spare before the near one, so the two don't follow at once
            d <= max(v * EARLY_S, 400.0) && d > max(v * NEAR_S, 150.0) + v * 15 -> 1
            else -> 0
        }
        if (stage <= said[i]) return null
        said[i] = stage
        val text = when {
            arrive -> destination(d)
            stage == 3 -> "Jetzt ${st.say}"
            else -> "In ${spokenDistance(d)} ${st.say}"
        }
        // "Jetzt …. Danach …" when the following manoeuvre comes within seconds; it then gets no announcement of its
        // own before its "Jetzt"
        val j = i + 1
        val danach = if (stage == 3 && j < route.steps.size && (route.steps[j].atM - st.atM) / v < DANACH_S) {
            said[j] = max(said[j], 2)
            if (j == route.steps.lastIndex) " Danach " + destinationShort() else " Danach ${route.steps[j].sayShort}."
        } else ""
        if (st.say.isEmpty() && !arrive) return null
        // lane advice belongs to the announcement before the manoeuvre (the design's "Ansage mit Spur")
        val lanes = if (sayLanes && stage == 2 && !arrive && st.sayLanes.isNotEmpty()) " " + sentence(st.sayLanes) else ""
        return sentence(text) + lanes + danach
    }

    private fun destination(d: Double): String = when (route.arriveSide) {
        Side.RIGHT -> "Das Ziel liegt nach ${spokenDistance(d)} rechts"
        Side.LEFT -> "Das Ziel liegt nach ${spokenDistance(d)} links"
        else -> "Das Ziel ist nach ${spokenDistance(d)} erreicht"
    }

    private fun destinationShort(): String = when (route.arriveSide) {
        Side.RIGHT -> "liegt das Ziel rechts."
        Side.LEFT -> "liegt das Ziel links."
        else -> "ist das Ziel erreicht."
    }

    private class Match(val seg: Int, val along: Double, val dist: Double, val point: LatLon, val bearing: Double)

    /** The nearest point on the route ahead of the last match (the whole route at first). */
    private fun match(f: Fix): Match? {
        if (pts.size < 2) return null
        val from = if (seg < 0) 0 else max(0, seg - 2)
        val ahead = max(300.0, f.speed * 20) + coastM // after coasting the car may be well ahead of the estimate
        var best: Match? = null
        var bestScore = Double.MAX_VALUE
        var i = from
        while (i < pts.size - 1 && (seg < 0 || cum[i] <= along + ahead)) {
            val a = pts[i]
            val b = pts[i + 1]
            // flat x/y in metres around the fix
            val k = cos(Math.toRadians(f.at.lat)) * M_PER_DEG
            val ax = (a.lon - f.at.lon) * k
            val ay = (a.lat - f.at.lat) * M_PER_DEG
            val bx = (b.lon - f.at.lon) * k
            val by = (b.lat - f.at.lat) * M_PER_DEG
            val dx = bx - ax
            val dy = by - ay
            val len2 = dx * dx + dy * dy
            val t = if (len2 == 0.0) 0.0 else ((-ax * dx - ay * dy) / len2).coerceIn(0.0, 1.0)
            val px = ax + t * dx
            val py = ay + t * dy
            val dist = sqrt(px * px + py * py)
            val segBearing = (Math.toDegrees(atan2(dx, dy)) + 360) % 360
            // driving the other way along this piece (the opposite carriageway, a road used twice): less likely
            val wrongWay = f.bearing != null && f.speed > 3 && angle(segBearing, f.bearing) > 100
            val score = dist + (if (wrongWay) 60.0 else 0.0)
            if (score < bestScore) {
                bestScore = score
                val p = LatLon(f.at.lat + py / M_PER_DEG, f.at.lon + px / k)
                best = Match(i, cum[i] + t * (cum[i + 1] - cum[i]), dist + (if (wrongWay) OFF_ROUTE_M else 0.0), p, segBearing)
            }
            i++
        }
        return best
    }

    companion object {
        private const val M_PER_DEG = 111_195.0
        const val OFF_ROUTE_M = 40.0
        const val OFF_ROUTE_FIXES = 3
        const val ARRIVED_M = 20.0
        const val EARLY_S = 60.0
        const val NEAR_S = 20.0
        const val NOW_S = 5.0
        const val DANACH_S = 10.0
        /** Steps of an old and a new route this close in distance to the destination are the same step. */
        const val SAME_STEP_M = 30.0
        /** Below this, timing uses it anyway (slow in a queue, about to speed up again). */
        const val MIN_SPEED = 8.0
        /** Timing when GPS gives no speed: town speed, 50 km/h. */
        const val TOWN_SPEED = 13.9
        /** Coasting without GPS ([coast]): at most 130 km/h, for at most 3 minutes. */
        const val COAST_MAX_SPEED = 36.0
        const val COAST_MAX_S = 180.0

        private fun angle(a: Double, b: Double): Double = abs(((a - b + 540) % 360) - 180)

        /** "In 300 Metern", "In 1,5 Kilometern", "In einem Kilometer": below 1 km in 50 m steps, above in 100 m. */
        fun spokenDistance(m: Double): String {
            if (m < 975) return "${max(50, (m / 50).roundToInt() * 50)} Metern"
            val km = (m / 100).roundToInt() / 10.0
            return when {
                km == 1.0 -> "einem Kilometer"
                km % 1.0 == 0.0 -> "${km.toInt()} Kilometern"
                else -> "${String.format(Locale.GERMANY, "%.1f", km)} Kilometern"
            }
        }

        /** Capital first letter, full stop at the end. */
        fun sentence(s: String): String {
            val t = s.trim()
            if (t.isEmpty()) return t
            val c = t.replaceFirstChar { it.titlecase(Locale.GERMANY) }
            return if (c.endsWith(".")) c else "$c."
        }
    }
}
