package net.sidenav.app.core

import kotlin.math.abs
import kotlin.math.exp
import kotlin.math.ln
import kotlin.math.max
import kotlin.math.pow

/**
 * The driving map's zoom, adapted to the speed: the map shows about [LOOK_S] seconds of road ahead, and closes in on
 * the next manoeuvre. Plain Kotlin, no Android: RouteMap measures the map ([measured]) and moves the camera.
 *
 * Per fix ([update]): the speed is filtered (median of the last 3 fixes, then a moving average with a time constant
 * of [TAU_S]); the look-ahead distance follows from it, shortened to the next manoeuvre once that is closer (and kept
 * so until that manoeuvre is passed, so speed changes before it never zoom out again); the zoom that puts the
 * look-ahead distance at the map's look-ahead point comes from the last measurement; the zoom moves towards it at a
 * limited rate, and not at all for small differences or when standing.
 */
class AutoZoom(zoom: Double = START_ZOOM) {
    /** The zoom to show now. */
    var zoom = zoom
        private set
    /** The filtered speed in m/s; NaN before the first fix. */
    var speed = Double.NaN
        private set
    /** Metres of road the map should show ahead of the car, after the last [update]. */
    var lookAhead = 0.0
        private set
    /** The zoom aimed at (NaN before the first measurement). */
    var target = Double.NaN
        private set

    private val raw = ArrayDeque<Double>()
    /** The manoeuvre (step index) being closed in on, null while none. */
    private var locked: Int? = null
    /** Metres from the car to the look-ahead point times 2^zoom: the same at any zoom while tilt and padding stay. */
    private var scale: Double? = null
    /** Moving towards [target] until it is reached (a small difference only starts a move beyond [DEAD_BAND]). */
    private var moving = false

    /** At [atZoom] the map showed [metres] from the car to the look-ahead point. */
    fun measured(atZoom: Double, metres: Double) {
        if (metres.isFinite() && metres > 0 && atZoom.isFinite()) scale = metres * 2.0.pow(atZoom)
    }

    /** The user zoomed the map: carry on from there. */
    fun set(z: Double) {
        zoom = z
        moving = false
    }

    /**
     * One fix: [v] the GPS speed (m/s), [dt] seconds since the last fix, [next] the index of the next manoeuvre and
     * [toNext] the metres to it. Returns the zoom to show.
     */
    fun update(v: Double, dt: Double, next: Int, toNext: Double): Double {
        val t = dt.coerceIn(0.0, MAX_DT)
        raw.addLast(v)
        if (raw.size > 3) raw.removeFirst()
        val m = raw.sorted()[raw.size / 2]
        speed = if (speed.isNaN()) m else speed + (1 - exp(-t / TAU_S)) * (m - speed)

        var d = (speed * LOOK_S).coerceIn(MIN_AHEAD_M, MAX_AHEAD_M)
        if (locked != null && locked != next) locked = null
        if (locked == null && toNext < d) locked = next
        if (locked == next) d = max(toNext + TURN_MARGIN_M, TURN_MIN_M)
        lookAhead = d

        val k = scale ?: return zoom
        target = (ln(k / d) / ln(2.0)).coerceIn(MIN_ZOOM, MAX_ZOOM)
        if (speed < HOLD_SPEED) {
            moving = false
            return zoom
        }
        val delta = target - zoom
        if (abs(delta) >= DEAD_BAND) moving = true
        if (!moving) return zoom
        if (abs(delta) < SETTLED) {
            moving = false
            return zoom
        }
        zoom += delta.coerceIn(-OUT_RATE * t, IN_RATE * t)
        return zoom
    }

    companion object {
        const val START_ZOOM = 16.5
        const val MIN_ZOOM = 14.0
        const val MAX_ZOOM = 17.5
        const val TAU_S = 4.0
        /** Below this (≈ 7 km/h) the zoom stays. */
        const val HOLD_SPEED = 2.0
        const val LOOK_S = 40.0
        const val MIN_AHEAD_M = 250.0
        const val MAX_AHEAD_M = 1500.0
        /** Near a manoeuvre: show it and this much beyond, but at least [TURN_MIN_M]. */
        const val TURN_MARGIN_M = 40.0
        const val TURN_MIN_M = 150.0
        /** Differences below this start no zoom change. */
        const val DEAD_BAND = 0.15
        /** A zoom change in progress stops this close to the target. */
        const val SETTLED = 0.02
        /** Zoom levels per second, out and in. */
        const val OUT_RATE = 0.1
        const val IN_RATE = 0.25
        /** Longer gaps between fixes count as this. */
        const val MAX_DT = 2.0
    }
}

/**
 * The camera's direction along a route: the direction of the piece being driven, turning towards the next piece over
 * the last [BLEND_M] metres before it (by the square of the share driven, so most of the turn comes at the end).
 */
class RouteBearing(private val pts: List<LatLon>) {
    private val cum = DoubleArray(pts.size)

    init {
        for (i in 1 until pts.size) cum[i] = cum[i - 1] + Format.metres(pts[i - 1], pts[i])
    }

    /** The bearing at [along] metres from the start; null for a route without length. */
    fun at(along: Double): Double? {
        if (pts.size < 2 || cum.last() <= 0) return null
        var i = cum.binarySearch(along).let { if (it >= 0) it else -it - 2 }.coerceIn(0, pts.size - 2)
        while (i < pts.size - 2 && cum[i + 1] - cum[i] < 0.01) i++ // skip doubled points
        val cur = Format.bearing(pts[i], pts[i + 1])
        var j = i + 1
        while (j < pts.size - 1 && cum[j + 1] - cum[j] < 0.01) j++
        if (j >= pts.size - 1) return cur
        val next = Format.bearing(pts[j], pts[j + 1])
        val len = cum[i + 1] - cum[i]
        val w = minOf(len, BLEND_M)
        val t = ((along - (cum[i + 1] - w)) / w).coerceIn(0.0, 1.0)
        val turn = ((next - cur + 540) % 360) - 180
        return (cur + turn * t * t + 360) % 360
    }

    companion object {
        const val BLEND_M = 50.0
    }
}
