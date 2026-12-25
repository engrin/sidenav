package net.sidenav.app.core

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import kotlin.math.cos

class RerouteTest {
    private val origin = LatLon(48.0, 11.0)
    private val kLon = 111_195.0 * cos(Math.toRadians(48.0))

    /** A point [north] and [east] metres from the origin. */
    private fun p(north: Double, east: Double) = LatLon(origin.lat + north / 111_195.0, origin.lon + east / kLon)

    private fun step(kind: String, at: Double, say: String) = Step(kind, null, "", null, origin, at, 0.0, say, say, say)

    private val arrive = "Sie haben Ihr Ziel erreicht. Es befindet sich rechts."

    /** North 2000 m along the Feldstraße, then right (east) 500 m. */
    private val old = Route(
        2500.0, 180.0, listOf(p(0.0, 0.0), p(1000.0, 0.0), p(2000.0, 0.0), p(2000.0, 500.0)),
        listOf(
            step("depart", 0.0, "fahren Sie Richtung Norden auf der Feldstraße"),
            step("turn", 2000.0, "rechts abbiegen auf die Teststraße"),
            Step("arrive", null, "", null, origin, 2500.0, 0.0, arrive),
        ),
        Side.RIGHT, Side.RIGHT, true, null,
    )

    /** The rest of [old] from [from] metres north on, as the router would compute it from there. */
    private fun rest(from: Double): Route {
        val d = 2000.0 - from
        return Route(
            d + 500, 120.0, listOf(p(from, 0.0), p(2000.0, 0.0), p(2000.0, 500.0)),
            listOf(
                step("depart", 0.0, "fahren Sie Richtung Norden auf der Feldstraße"),
                step("turn", d, "rechts abbiegen auf die Teststraße"),
                Step("arrive", null, "", null, origin, d + 500, 0.0, arrive),
            ),
            Side.RIGHT, Side.RIGHT, true, null,
        )
    }

    /** Off the route 100 m east of it at 1500 m: north on a parallel street, then right onto the Teststraße. */
    private val other = Route(
        900.0, 80.0, listOf(p(1500.0, 100.0), p(2000.0, 100.0), p(2000.0, 500.0)),
        listOf(
            step("depart", 0.0, "fahren Sie Richtung Norden auf der Parallelstraße"),
            step("turn", 500.0, "rechts abbiegen auf die Teststraße"),
            Step("arrive", null, "", null, origin, 900.0, 0.0, arrive),
        ),
        Side.RIGHT, Side.RIGHT, true, null,
    )

    @Test
    fun theSameRouteAgainIsNotAnnounced() {
        assertTrue(Reroute.same(old.geometry, 1500.0, rest(1500.0).geometry, 1000.0, 1000.0))
        assertNull(Reroute.intro(RerouteCause.OFF_ROUTE, old, 1500.0, rest(1500.0), Long.MAX_VALUE))
        assertNull(Reroute.intro(RerouteCause.JAM, old, 1500.0, rest(1500.0), Long.MAX_VALUE))
        // a fix lagging 40 m behind the last matched position still gives the same route
        assertNull(Reroute.intro(RerouteCause.CLOSURE, old, 1540.0, rest(1500.0), Long.MAX_VALUE))
    }

    @Test
    fun aDifferentRouteIsAnnouncedWithItsCause() {
        assertEquals("Route wurde neu berechnet.", Reroute.intro(RerouteCause.OFF_ROUTE, old, 1500.0, other, Long.MAX_VALUE))
        assertEquals("Wegen Stau neue Route.", Reroute.intro(RerouteCause.JAM, old, 1500.0, other, Long.MAX_VALUE))
        assertEquals("Wegen Sperrung neue Route.", Reroute.intro(RerouteCause.CLOSURE, old, 1500.0, other, Long.MAX_VALUE))
        // a shortcut along part of the old line is not the same route either (shorter)
        val short = Route(500.0, 40.0, listOf(p(2000.0, 0.0), p(2000.0, 500.0)), other.steps, Side.RIGHT, Side.RIGHT, true, null)
        assertEquals("Route wurde neu berechnet.", Reroute.intro(RerouteCause.OFF_ROUTE, old, 0.0, short, Long.MAX_VALUE))
    }

    @Test
    fun offTheRouteAgainSoonAfterwardsStaysSilent() {
        // driving on a road the map lacks: a new route every 8 s, said only every 30 s
        assertNull(Reroute.intro(RerouteCause.OFF_ROUTE, old, 1500.0, other, 8_000))
        assertEquals("Route wurde neu berechnet.", Reroute.intro(RerouteCause.OFF_ROUTE, old, 1500.0, other, 30_000))
        // a new jam is news even then
        assertEquals("Wegen Stau neue Route.", Reroute.intro(RerouteCause.JAM, old, 1500.0, other, 8_000))
    }

    /** Fixes going north on the parallel street at 13.9 m/s from [north] on, [n] of them: all speech. */
    private fun drive(nav: Navigator, from: Double, east: Double, n: Int): List<String> =
        (0 until n).flatMap { nav.update(Fix(p(from + it * 13.9, east), 13.9, 0.0, 5.0)).second }

    @Test
    fun theIntroComesWithTheFirstInstruction() {
        // the turn 500 m ahead: the departure and the early announcement, as at a start, the intro in front; then each
        // announcement once
        val said = drive(Navigator(other, intro = "Route wurde neu berechnet."), 1500.0, 100.0, 38)
        assertEquals(
            listOf(
                "Route wurde neu berechnet. Fahren Sie Richtung Norden auf der Parallelstraße.",
                "In 500 Metern rechts abbiegen auf die Teststraße.",
                "In 300 Metern rechts abbiegen auf die Teststraße.",
                "Jetzt rechts abbiegen auf die Teststraße.",
            ),
            said.take(4),
        )
        assertEquals(said.distinct(), said)
    }

    @Test
    fun nearTheNextTurnTheIntroComesWithItsAnnouncement() {
        val said = drive(Navigator(other, intro = "Route wurde neu berechnet."), 1750.0, 100.0, 20)
        assertEquals("Route wurde neu berechnet. In 250 Metern rechts abbiegen auf die Teststraße.", said.first())
        assertEquals(1, said.count { it.startsWith("In ") || it.contains(". In ") })
    }

    @Test
    fun farFromTheNextTurnTheIntroComesWithTheDeparture() {
        val far = Route(
            5400.0, 400.0, listOf(p(0.0, 100.0), p(5000.0, 100.0), p(5000.0, 500.0)),
            listOf(
                step("depart", 0.0, "fahren Sie Richtung Norden auf der Parallelstraße"),
                step("turn", 5000.0, "rechts abbiegen auf die Teststraße"),
                Step("arrive", null, "", null, origin, 5400.0, 0.0, arrive),
            ),
            Side.RIGHT, Side.RIGHT, true, null,
        )
        val said = drive(Navigator(far, intro = "Wegen Stau neue Route."), 0.0, 100.0, 5)
        assertEquals(listOf("Wegen Stau neue Route. Fahren Sie Richtung Norden auf der Parallelstraße."), said)
    }

    @Test
    fun theSameRouteAgainRepeatsNoAnnouncement() {
        // 1750 m north: the near announcement of the turn was said on the old route
        val first = Navigator(old)
        val before = drive(first, 1600.0, 0.0, 12)
        assertTrue(before.any { it.startsWith("In 250 Metern") })
        // the same route again from here (a new jam elsewhere): nothing new until "Jetzt"
        val nav = Navigator(rest(1767.0), announceStart = false, before = first)
        val after = drive(nav, 1767.0, 0.0, 20)
        assertTrue(after.none { it.startsWith("In ") })
        assertTrue(after.first().startsWith("Jetzt rechts abbiegen"))
    }
}
