package net.sidenav.app.core

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import kotlin.math.cos

class NavTest {
    private val origin = LatLon(48.0, 11.0)
    private val kLon = 111_195.0 * cos(Math.toRadians(48.0))

    /** A point [north] and [east] metres from the origin. */
    private fun p(north: Double, east: Double) = LatLon(origin.lat + north / 111_195.0, origin.lon + east / kLon)

    private fun step(kind: String, at: Double, say: String, short: String = say, text: String = say) =
        Step(kind, null, "", null, origin, at, 0.0, text, say, short)

    /** North 2000 m, right (east) 500 m; or with [secondTurnAt], left again 80 m after the first turn. */
    private fun route(secondTurnAt: Double? = null): Route {
        val geo = mutableListOf(p(0.0, 0.0), p(1000.0, 0.0), p(2000.0, 0.0))
        val steps = mutableListOf(
            step("depart", 0.0, "fahren Sie Richtung Norden auf der Feldstraße"),
            step("turn", 2000.0, "rechts abbiegen auf die Teststraße", "rechts abbiegen"),
        )
        if (secondTurnAt == null) {
            geo += p(2000.0, 500.0)
            steps += step("arrive", 2500.0, "", "", "Sie haben Ihr Ziel erreicht. Es befindet sich rechts.")
        } else {
            val e = secondTurnAt - 2000.0
            geo += p(2000.0, e)
            geo += p(2500.0, e)
            steps += step("turn", secondTurnAt, "links abbiegen auf den Ring", "links abbiegen")
            steps += step("arrive", secondTurnAt + 500.0, "", "", "Sie haben Ihr Ziel erreicht. Es befindet sich rechts.")
        }
        return Route(steps.last().atM, 180.0, geo, steps, Side.RIGHT, Side.RIGHT, true, null)
    }

    /** Drives the route's geometry at [v] m/s, one fix a second; returns (metres along, text) for each announcement. */
    private fun drive(r: Route, v: Double = 13.9): List<Pair<Double, String>> {
        val nav = Navigator(r)
        val out = mutableListOf<Pair<Double, String>>()
        val g = r.geometry
        var d = 0.0
        val total = (1 until g.size).sumOf { Format.metres(g[it - 1], g[it]) }
        while (d <= total + v) {
            val (pos, brg) = at(g, minOf(d, total))
            val (st, say) = nav.update(Fix(pos, v, brg, 5.0))
            say.forEach { out += st.along to it }
            if (st.arrived) break
            d += v
        }
        return out
    }

    private fun at(g: List<LatLon>, d: Double): Pair<LatLon, Double> {
        var left = d
        for (i in 1 until g.size) {
            val len = Format.metres(g[i - 1], g[i])
            if (left <= len || i == g.lastIndex) {
                val t = if (len == 0.0) 0.0 else (left / len).coerceIn(0.0, 1.0)
                val a = g[i - 1]
                val b = g[i]
                val north = (b.lat - a.lat) * 111_195.0
                val east = (b.lon - a.lon) * kLon
                val brg = (Math.toDegrees(kotlin.math.atan2(east, north)) + 360) % 360
                return LatLon(a.lat + t * (b.lat - a.lat), a.lon + t * (b.lon - a.lon)) to brg
            }
            left -= len
        }
        return g.last() to 0.0
    }

    @Test
    fun announcementsComeInOrderAndOnTime() {
        val said = drive(route())
        val texts = said.map { it.second }
        assertEquals(
            listOf(
                "Fahren Sie Richtung Norden auf der Feldstraße.",
                "In 850 Metern rechts abbiegen auf die Teststraße.",
                "In 300 Metern rechts abbiegen auf die Teststraße.",
                "Jetzt rechts abbiegen auf die Teststraße.",
                "Das Ziel liegt nach 300 Metern rechts.",
                "Sie haben Ihr Ziel erreicht. Es befindet sich rechts.",
            ).map { it.substringBefore(" Metern") },
            texts.map { it.substringBefore(" Metern") },
        )
        // early ≈60 s, near ≈20 s, now ≈5 s before the turn at 2000 m (13.9 m/s, one fix a second)
        val (early, near, now) = said.subList(1, 4).map { 2000 - it.first }
        assertTrue("early $early", early in 820.0..835.0)
        assertTrue("near $near", near in 265.0..280.0)
        assertTrue("now $now", now in 55.0..70.0)
        assertTrue(said[1].second.startsWith("In 850 Metern") || said[1].second.startsWith("In 800 Metern"))
    }

    @Test
    fun aQuickSecondTurnIsAnnouncedWithDanach() {
        val texts = drive(route(secondTurnAt = 2080.0)).map { it.second }
        assertTrue(texts.toString(), texts.contains("Jetzt rechts abbiegen auf die Teststraße. Danach links abbiegen."))
        // the second turn gets no "In … Metern" of its own, only its "Jetzt"
        assertFalse(texts.toString(), texts.any { it.startsWith("In") && it.contains("links abbiegen") })
        assertTrue(texts.toString(), texts.contains("Jetzt links abbiegen auf den Ring."))
    }

    @Test
    fun leavingTheRouteIsNoticedAfterThreeFixes() {
        val nav = Navigator(route())
        assertFalse(nav.update(Fix(p(100.0, 0.0), 13.9, 0.0, 5.0)).first.offRoute)
        val off = (1..3).map { nav.update(Fix(p(300.0, 120.0), 13.9, 90.0, 5.0)).first.offRoute }
        assertEquals(listOf(false, false, true), off)
        // back on the route: fine again
        assertFalse(nav.update(Fix(p(400.0, 0.0), 13.9, 0.0, 5.0)).first.offRoute)
    }

    @Test
    fun spokenDistances() {
        assertEquals("300 Metern", Navigator.spokenDistance(310.0))
        assertEquals("50 Metern", Navigator.spokenDistance(12.0))
        assertEquals("einem Kilometer", Navigator.spokenDistance(990.0))
        assertEquals("1,6 Kilometern", Navigator.spokenDistance(1630.0))
        assertEquals("2 Kilometern", Navigator.spokenDistance(2010.0))
    }
}
