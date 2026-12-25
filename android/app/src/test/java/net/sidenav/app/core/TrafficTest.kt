package net.sidenav.app.core

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class TrafficTest {
    // a route 3.7 km east along 48.0° N; the other carriageway 22 m north of it
    private val route = listOf(LatLon(48.0, 11.0), LatLon(48.0, 11.025), LatLon(48.0, 11.05))

    private fun event(id: String, lat: Double, lon1: Double, lon2: Double, jam: Boolean = true): TrafficEvent {
        val n = 5
        return TrafficEvent(id, jam, "A99 | X - Y", "", if (jam) 900.0 else 0.0, (0..n).map { LatLon(lat, lon1 + (lon2 - lon1) * it / n) })
    }

    @Test
    fun parsesTheBridgeAnswer() {
        val t = Traffic.parse(
            """{"ok":true,"records":23,"outside":14,"ignored":3,"unmatched":0,"events":[
               {"id":"SIDENAV-TEST-0001","kind":"jam","title":"A99 | Beispiel-Nord - Beispiel-West",
                "subtitle":"Testrichtung West","delay_s":900.0,"line":[[48.22769,11.57539],[48.2276,11.5735]]},
               {"id":"c1","kind":"closure","title":"A8","subtitle":"","delay_s":0.0,"line":[[47.82803,12.64867],[47.8276,12.6477]]}]}"""
        )!!
        assertEquals(23, t.records)
        assertEquals(14, t.outside)
        assertEquals(2, t.events.size)
        assertTrue(t.events[0].jam)
        assertEquals(900.0, t.events[0].delayS, 0.0)
        assertEquals(LatLon(48.2276, 11.5735), t.events[0].line[1])
        assertFalse(t.events[1].jam)
        assertNull(Traffic.parse("""{"ok":false,"message":"expected value"}"""))
        assertEquals(listOf("A8", "A9", "A99"), Traffic.roads("""["A8","A9","A99"]"""))
    }

    @Test
    fun onlyTheOwnCarriagewayIsOnTheRoute() {
        assertTrue(Traffic.onRoute(event("same", 48.00005, 11.01, 11.02), route))
        assertFalse(Traffic.onRoute(event("other side", 48.0002, 11.02, 11.01), route)) // westbound
        assertFalse(Traffic.onRoute(event("far", 48.01, 11.01, 11.02), route))
        // behind the car: 3 km driven, the jam ends at 1.5 km
        assertFalse(Traffic.onRoute(event("behind", 48.0, 11.01, 11.02), route, fromM = 3000.0))
    }

    @Test
    fun jamsAreDrawnOnlyWithTheirTime() {
        val jam = event("jam", 48.00005, 11.01, 11.02)
        val closure = event("closure", 48.00005, 11.02, 11.03, jam = false)
        assertEquals(listOf(jam.line), Traffic.jamsShown(listOf(jam, closure), route, 300.0))
        // the route only touches the jam: no time worth showing, so no red line either
        assertTrue(Traffic.jamsShown(listOf(jam), route, 20.0).isEmpty())
    }

    @Test
    fun aNewJamOnTheRouteTriggersAReroute() {
        val old = event("old", 48.0, 11.01, 11.02)
        val fresh = event("new", 48.0, 11.03, 11.04)
        assertEquals(fresh, Traffic.newOnRoute(listOf(old), listOf(old, fresh), route, 0.0))
        assertNull("known already", Traffic.newOnRoute(listOf(old), listOf(old), route, 0.0))
        assertNull("other carriageway", Traffic.newOnRoute(emptyList(), listOf(event("w", 48.0002, 11.04, 11.03)), route, 0.0))
        val closure = event("c", 48.0, 11.03, 11.04, jam = false)
        assertEquals("a closure too, before a jam", closure, Traffic.newOnRoute(emptyList(), listOf(fresh, closure), route, 0.0))
        assertNull("passed", Traffic.newOnRoute(emptyList(), listOf(fresh), route, 3500.0))
    }
}
