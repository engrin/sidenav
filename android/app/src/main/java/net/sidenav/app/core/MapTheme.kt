package net.sidenav.app.core

import kotlin.math.acos
import kotlin.math.asin
import kotlin.math.cos
import kotlin.math.sin
import kotlin.math.tan

/** The user's choice in "Karte": [AUTO] follows [MapTheme], the others fix the look. [wire]: as stored. */
enum class MapMode(val wire: String, val label: String) {
    AUTO("auto", "Automatisch"), LIGHT("light", "Hell"), DARK("dark", "Dunkel");

    companion object {
        fun of(s: String?): MapMode = entries.firstOrNull { it.wire == s } ?: AUTO
    }
}

/**
 * Light or dark map. Dark at night: from the end of civil twilight to its start (the sun 6° below the horizon at
 * [update]'s position). By day dark too while it is dark around the phone: the light sensor below [DARK_LUX] for
 * [DARK_AFTER_MS], or in a tunnel (at once). Light again only after [LIGHT_AFTER_MS] above [LIGHT_LUX] and out of the
 * tunnel, so passing under a bridge or through shade does not make it flicker. Plain Kotlin, no Android.
 */
class MapTheme {
    /** Dark because of the sensor or a tunnel (by day). */
    private var dim = false
    private var darkSince: Long? = null
    private var brightSince: Long? = null

    /**
     * Whether the map should be dark at [ms] (UTC milliseconds). [at]: where the phone is (null before the first fix:
     * the middle of Germany), [lux]: the light sensor's last value (null without one), [tunnel]: in a tunnel.
     * Call it regularly (every second): the waiting times count from the calls.
     */
    fun update(ms: Long, at: LatLon?, lux: Float?, tunnel: Boolean): Boolean {
        val darkNow = tunnel || (lux != null && lux < DARK_LUX)
        val brightNow = !tunnel && (lux == null || lux > LIGHT_LUX)
        darkSince = if (darkNow) darkSince ?: ms else null
        brightSince = if (brightNow) brightSince ?: ms else null
        val ds = darkSince
        val bs = brightSince
        if (!dim && ds != null && (tunnel || ms - ds >= DARK_AFTER_MS)) dim = true
        if (dim && bs != null && ms - bs >= LIGHT_AFTER_MS) dim = false
        return dim || Sun.elevation(ms, at ?: GERMANY) < TWILIGHT_DEG
    }

    companion object {
        /** Civil twilight: the sun's centre 6° below the horizon. */
        const val TWILIGHT_DEG = -6.0
        /** Darker than this (lux) for [DARK_AFTER_MS]: dark map. A lit tunnel or a car park; daylight in a car is far above. */
        const val DARK_LUX = 25f
        const val DARK_AFTER_MS = 3_000L
        /** Brighter than this (lux) for [LIGHT_AFTER_MS]: light map again. */
        const val LIGHT_LUX = 100f
        const val LIGHT_AFTER_MS = 15_000L
        /** Before the first fix. */
        val GERMANY = LatLon(51.0, 10.5)
    }
}

/** The sun's position, after NOAA's solar calculator (good to about a minute in the times it gives). */
object Sun {
    /** The sun's elevation above the horizon in degrees at [ms] (UTC milliseconds), without refraction. */
    fun elevation(ms: Long, at: LatLon): Double {
        val t = (ms / 86_400_000.0 + 2440587.5 - 2451545.0) / 36525.0 // Julian centuries since J2000
        val l0 = (280.46646 + t * (36000.76983 + t * 0.0003032)) % 360.0
        val m = 357.52911 + t * (35999.05029 - 0.0001537 * t)
        val e = 0.016708634 - t * (0.000042037 + 0.0000001267 * t)
        val c = sin(rad(m)) * (1.914602 - t * (0.004817 + 0.000014 * t)) + sin(rad(2 * m)) * (0.019993 - 0.000101 * t) +
            sin(rad(3 * m)) * 0.000289
        val omega = 125.04 - 1934.136 * t
        val lambda = l0 + c - 0.00569 - 0.00478 * sin(rad(omega))
        val eps0 = 23.0 + (26.0 + (21.448 - t * (46.815 + t * (0.00059 - t * 0.001813))) / 60.0) / 60.0
        val eps = eps0 + 0.00256 * cos(rad(omega))
        val decl = asin(sin(rad(eps)) * sin(rad(lambda)))
        val y = tan(rad(eps / 2)) * tan(rad(eps / 2))
        val eqTime = 4 * Math.toDegrees(
            y * sin(rad(2 * l0)) - 2 * e * sin(rad(m)) + 4 * e * y * sin(rad(m)) * cos(rad(2 * l0)) -
                0.5 * y * y * sin(rad(4 * l0)) - 1.25 * e * e * sin(rad(2 * m)),
        ) // minutes
        val minutes = Math.floorMod(ms, 86_400_000L) / 60_000.0
        val hourAngle = (minutes + eqTime + 4 * at.lon) / 4 - 180
        val lat = rad(at.lat)
        val cosZenith = sin(lat) * sin(decl) + cos(lat) * cos(decl) * cos(rad(hourAngle))
        return 90 - Math.toDegrees(acos(cosZenith.coerceIn(-1.0, 1.0)))
    }

    private fun rad(d: Double) = Math.toRadians(d)
}
