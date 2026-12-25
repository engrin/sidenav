package net.sidenav.app.core

import kotlin.math.abs
import kotlin.math.cos
import kotlin.math.max
import kotlin.math.sqrt

/** Why a new route was computed while driving. */
enum class RerouteCause { OFF_ROUTE, JAM, CLOSURE }

/**
 * What to say when a new route replaces the one in use while driving. Plain Kotlin, no Android: the unit tests
 * drive it. The phrase goes in front of the new route's first announcement ([Navigator]'s `intro`).
 */
object Reroute {
    /** Points of the new route farther than this from the old one make it a different route. */
    private const val SAME_M = 25.0
    /** Off the route: a new phrase only after this long since the last one (driving on a road the map lacks). */
    const val SAY_AGAIN_MS = 30_000L

    fun phrase(cause: RerouteCause): String = when (cause) {
        RerouteCause.OFF_ROUTE -> "Route wurde neu berechnet."
        RerouteCause.JAM -> "Wegen Stau neue Route."
        RerouteCause.CLOSURE -> "Wegen Sperrung neue Route."
    }

    /**
     * The phrase for [next] replacing [old] (driven [oldAlong] metres), or null: silent when [next] is the rest of
     * [old] again, and off the route when the last phrase was said less than [SAY_AGAIN_MS] ago ([sinceSaidMs]).
     */
    fun intro(cause: RerouteCause, old: Route, oldAlong: Double, next: Route, sinceSaidMs: Long): String? {
        if (same(old.geometry, oldAlong, next.geometry, max(0.0, old.distanceM - oldAlong), next.distanceM)) return null
        if (cause == RerouteCause.OFF_ROUTE && sinceSaidMs < SAY_AGAIN_MS) return null
        return phrase(cause)
    }

    /**
     * Whether [next] (of length [nextM]) runs along [old] from about [fromM] on, to the end: every point of it
     * within [SAME_M] of the old line, in order, and the lengths about the same ([oldRestM] is the old one's rest).
     */
    fun same(old: List<LatLon>, fromM: Double, next: List<LatLon>, oldRestM: Double, nextM: Double): Boolean {
        if (old.size < 2 || next.isEmpty()) return false
        if (abs(nextM - oldRestM) > max(100.0, 0.05 * oldRestM)) return false
        // start the old line a little behind the last matched position (the car may lag behind it)
        var j = 0
        var at = 0.0
        while (j < old.size - 2 && at + Format.metres(old[j], old[j + 1]) < fromM - 200) {
            at += Format.metres(old[j], old[j + 1])
            j++
        }
        for (p in next) {
            // the nearest old segment from j on, as long as the old line comes no closer (it only goes forward)
            var k = j
            var found = -1
            while (k < old.size - 1) {
                val d = dist(p, old[k], old[k + 1])
                if (d <= SAME_M) {
                    found = k
                    break
                }
                // far beyond: stop looking (the old line may come back much later, that is not the same route)
                if (Format.metres(old[j], old[k]) > 2000) break
                k++
            }
            if (found < 0) return false
            j = found
        }
        return true
    }

    /** Metres from [p] to the segment [a]–[b] (local flat projection). */
    private fun dist(p: LatLon, a: LatLon, b: LatLon): Double {
        val kx = 111_320.0 * cos(Math.toRadians(p.lat))
        val ky = 110_540.0
        val ax = (a.lon - p.lon) * kx
        val ay = (a.lat - p.lat) * ky
        val dx = (b.lon - p.lon) * kx - ax
        val dy = (b.lat - p.lat) * ky - ay
        val l2 = dx * dx + dy * dy
        val t = if (l2 == 0.0) 0.0 else (-(ax * dx + ay * dy) / l2).coerceIn(0.0, 1.0)
        val x = ax + t * dx
        val y = ay + t * dy
        return sqrt(x * x + y * y)
    }
}
