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
    private fun drive(r: Route, v: Double = 13.9, lanes: Boolean = true): List<Pair<Double, String>> {
        val nav = Navigator(r).also { it.sayLanes = lanes }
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
    fun laneAdviceComesWithTheNearAnnouncementOnly() {
        val r = route().let { r ->
            r.copy(steps = r.steps.mapIndexed { i, s -> if (i == 1) s.copy(sayLanes = "die rechte Spur benutzen") else s })
        }
        val texts = drive(r).map { it.second }
        // near (≈20 s before): "In 250 Metern rechts abbiegen auf die Teststraße. Die rechte Spur benutzen."
        assertTrue(texts.toString(), texts.any { it.matches(Regex("In \\d+ Metern rechts abbiegen auf die Teststraße\\. Die rechte Spur benutzen\\.")) })
        assertEquals(texts.toString(), 1, texts.count { it.contains("Spur") })
        // "Fahrspur ansagen" off: the same announcement without the lanes
        val quiet = drive(r, lanes = false).map { it.second }
        assertEquals(quiet.toString(), 0, quiet.count { it.contains("Spur") })
        assertTrue(quiet.toString(), quiet.any { it.matches(Regex("In \\d+ Metern rechts abbiegen auf die Teststraße\\.")) })
        // the design's example: "… B elf. Beide Spuren."
        assertEquals("Beide Spuren.", Navigator.sentence("beide Spuren"))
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

    /** [r] with a point every 50 m, as real routes have. */
    private fun dense(r: Route): Route {
        val g = r.geometry
        val out = mutableListOf(g[0])
        for (i in 1 until g.size) {
            val n = (Format.metres(g[i - 1], g[i]) / 50).toInt().coerceAtLeast(1)
            for (k in 1..n) out += LatLon(g[i - 1].lat + k * (g[i].lat - g[i - 1].lat) / n, g[i - 1].lon + k * (g[i].lon - g[i - 1].lon) / n)
        }
        return r.copy(geometry = out)
    }

    /** A navigator on [r] fed real fixes at [v] m/s up to [upTo] metres along the first, northbound leg. */
    private fun drivenTo(upTo: Double, v: Double = 15.0, r: Route = route()): Navigator {
        val nav = Navigator(r)
        var d = 0.0
        while (d <= upTo) {
            nav.update(Fix(p(d, 0.0), v, 0.0, 5.0))
            d += v
        }
        return nav
    }

    @Test
    fun withoutGpsThePositionMovesOnAlongTheRoute() {
        val nav = drivenTo(600.0) // last fix at 600 m
        val said = mutableListOf<String>()
        var st: NavState? = null
        repeat(60) { nav.coast(1.0)!!.let { (s, say) -> st = s; said += say } }
        val s = st!!
        // 60 s at 15 m/s: ≈900 m further, on the route, still announcing
        assertTrue("along ${s.along}", s.along in 1490.0..1510.0)
        assertTrue(s.estimated)
        assertFalse(s.offRoute)
        assertEquals(15.0, s.speed, 0.0)
        assertEquals(1, s.next)
        assertEquals(listOf("In 900 Metern rechts abbiegen auf die Teststraße."), said)
        assertEquals(0.0, Format.metres(s.snapped, p(s.along, 0.0)), 1.0)
    }

    @Test
    fun gpsBackBehindOrAheadOfTheEstimateIsAccepted() {
        for (real in listOf(1200.0, 1350.0, 2000.0)) {
            val nav = drivenTo(600.0, r = dense(route()))
            repeat(60) { nav.coast(1.0) } // estimate ≈1500 m
            for (k in 0 until 4) {
                val d = real + k * 15
                val pos = if (d <= 2000) p(d, 0.0) else p(2000.0, d - 2000)
                val st = nav.update(Fix(pos, 15.0, if (d < 2000) 0.0 else 90.0, 10.0)).first
                assertFalse("$real: off route", st.offRoute)
                assertFalse(st.estimated)
                assertEquals("$real", d, st.along, 2.0)
            }
        }
    }

    @Test
    fun coastingStopsAfterThreeMinutesAndNeverArrives() {
        val nav = drivenTo(100.0, v = 30.0) // 30 m/s: the end (2500 m) is reached within 3 minutes
        val steps = generateSequence { nav.coast(1.0) }.take(400).toList()
        val last = steps.last().first
        assertFalse(last.arrived)
        assertTrue("along ${last.along}", last.along in 2400.0..2480.0)
        // standing at the last fix: no coasting
        val still = Navigator(route())
        still.update(Fix(p(100.0, 0.0), 0.0, null, 5.0))
        assertEquals(null, still.coast(1.0))
        // the time limit
        val slow = drivenTo(100.0, v = 5.0)
        assertEquals(180, generateSequence { slow.coast(1.0) }.take(400).count())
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
