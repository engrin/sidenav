package net.sidenav.app.core

import java.time.LocalTime
import java.time.format.DateTimeFormatter
import java.util.Locale
import kotlin.math.asin
import kotlin.math.cos
import kotlin.math.roundToInt
import kotlin.math.sin
import kotlin.math.sqrt

/** German display formats, as in the design canvas ("56,8 km", "42 Min", "an 14:32"). */
object Format {
    fun distance(m: Double): String = when {
        m < 1000 -> "${((m / 50).roundToInt() * 50).coerceAtLeast(0)} m" // 50 m steps, as spoken
        m < 10_000 -> "%.1f km".format(Locale.GERMANY, m / 1000)
        else -> "${(m / 1000).roundToInt()} km"
    }

    fun duration(s: Double): String {
        val min = (s / 60).roundToInt().coerceAtLeast(1)
        return if (min < 60) "$min Min" else "${min / 60} Std ${min % 60} Min"
    }

    fun arrival(now: LocalTime, s: Double): String =
        "an " + now.plusSeconds(s.toLong()).format(DateTimeFormatter.ofPattern("HH:mm"))

    fun side(s: Side?): String = when (s) {
        Side.RIGHT -> "rechts"
        Side.LEFT -> "links"
        else -> "egal"
    }

    fun kind(p: Place): String = when (p.kind) {
        PlaceKind.ADDRESS -> "Adresse"
        PlaceKind.STREET -> "Straße"
        PlaceKind.LOCALITY -> "Ort"
        PlaceKind.POI -> "Ort von Interesse"
    }

    /** German messages for the bridge's error codes. */
    fun routeError(code: String): String = when (code) {
        "no_road_near_start" -> "Keine befahrbare Straße in der Nähe Ihres Standorts."
        "no_road_near_target" -> "Keine befahrbare Straße in der Nähe des Ziels."
        "no_route" -> "Keine Route gefunden."
        else -> "Die Route konnte nicht berechnet werden."
    }

    /** Compass bearing from [a] to [b], degrees. */
    fun bearing(a: LatLon, b: LatLon): Double {
        val la = Math.toRadians(a.lat)
        val lb = Math.toRadians(b.lat)
        val dl = Math.toRadians(b.lon - a.lon)
        val y = sin(dl) * cos(lb)
        val x = cos(la) * sin(lb) - sin(la) * cos(lb) * cos(dl)
        return (Math.toDegrees(kotlin.math.atan2(y, x)) + 360) % 360
    }

    /** Straight-line distance in metres. */
    fun metres(a: LatLon, b: LatLon): Double {
        val r = 6_371_000.0
        val dLat = Math.toRadians(b.lat - a.lat)
        val dLon = Math.toRadians(b.lon - a.lon)
        val h = sin(dLat / 2).let { it * it } +
            cos(Math.toRadians(a.lat)) * cos(Math.toRadians(b.lat)) * sin(dLon / 2).let { it * it }
        return 2 * r * asin(sqrt(h))
    }
}
