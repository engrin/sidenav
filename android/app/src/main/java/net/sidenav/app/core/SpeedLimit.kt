package net.sidenav.app.core

/** From [fromM] metres along the route on, the posted limit is [kmh] (see [SpeedLimit]). From the router's `limits`. */
data class LimitChange(val fromM: Double, val kmh: Int)

/** The speed limit sign while driving. Plain Kotlin, no Android: the unit tests drive it. */
object SpeedLimit {
    /** Router value: limit not mapped. */
    const val UNKNOWN = 0
    /** Router value: no limit (`maxspeed=none`, a motorway without a sign). */
    const val NONE = 255
    /** Router value for `walk` and living streets (Schrittgeschwindigkeit): there is no number sign for it. */
    const val WALK = 7

    /**
     * The number to show on the sign at [along] metres, or null: not mapped, no limit, walking pace. A motorway
     * without a limit shows nothing rather than the derestriction sign: the map keeps neither overhead gantries
     * (`maxspeed:variable`) nor time or weather limits (`maxspeed:conditional`), so "no limit" may be wrong.
     */
    fun at(limits: List<LimitChange>, along: Double): Int? {
        val v = limits.lastOrNull { it.fromM <= along }?.kmh ?: return null
        return v.takeIf { it != UNKNOWN && it != NONE && it != WALK }
    }
}

/**
 * Whether the driver is too fast: more than [TOLERANCE_KMH] above the limit for [ON_MS], back to normal after
 * [OFF_MS] at or below it, so GPS noise around the limit does not make the speed box flash.
 */
class OverSpeed {
    private var over = false
    private var since = -1L // when the speed last crossed to the other side of the threshold, -1: not crossed

    /** [kmh]: driven speed, [limit]: the sign shown (null: none). */
    fun update(ms: Long, kmh: Double, limit: Int?): Boolean {
        if (limit == null) {
            over = false
            since = -1
            return false
        }
        val above = kmh > limit + TOLERANCE_KMH
        if (above == over) {
            since = -1
        } else {
            if (since < 0) since = ms
            if (ms - since >= if (above) ON_MS else OFF_MS) {
                over = above
                since = -1
            }
        }
        return over
    }

    companion object {
        const val TOLERANCE_KMH = 5
        const val ON_MS = 3000L
        const val OFF_MS = 2000L
    }
}
