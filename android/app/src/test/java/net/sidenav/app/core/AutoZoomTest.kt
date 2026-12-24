package net.sidenav.app.core

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import kotlin.math.abs
import kotlin.math.ln
import kotlin.math.pow

class AutoZoomTest {
    /** Measured as a map would: [k] metres to the look-ahead point at zoom 0 (halved per zoom level). */
    private fun AutoZoom.measure(k: Double = 300.0 * 2.0.pow(16)) = measured(zoom, k / 2.0.pow(zoom))

    private fun zoomFor(d: Double, k: Double = 300.0 * 2.0.pow(16)) = ln(k / d) / ln(2.0)

    @Test
    fun speedIsMedianThenSmoothed() {
        val a = AutoZoom()
        a.update(10.0, 1.0, 1, 1e9)
        assertEquals(10.0, a.speed, 1e-9)
        a.update(40.0, 1.0, 1, 1e9) // median of 10, 40: the upper one
        a.update(10.0, 1.0, 1, 1e9) // median of 10, 40, 10 = 10: one wild fix is ignored
        a.update(12.0, 1.0, 1, 1e9) // 40, 10, 12 → 12
        assertTrue(a.speed < 25.0)
        // a step change settles with the time constant: after 4 s about 63 % of the way
        val b = AutoZoom()
        repeat(3) { b.update(10.0, 1.0, 1, 1e9) }
        repeat(2) { b.update(20.0, 1.0, 1, 1e9) } // the median follows from the second fix
        val start = b.speed
        repeat(4) { b.update(20.0, 1.0, 1, 1e9) }
        val share = (b.speed - start) / (20.0 - start)
        assertEquals(1 - kotlin.math.exp(-1.0), share, 0.02)
    }

    @Test
    fun lookAheadFollowsSpeedWithinLimits() {
        val a = AutoZoom()
        repeat(3) { a.update(13.9, 1.0, 1, 1e9) }
        assertEquals(556.0, a.lookAhead, 1.0)
        val slow = AutoZoom()
        repeat(3) { slow.update(3.0, 1.0, 1, 1e9) }
        assertEquals(250.0, slow.lookAhead, 1e-9)
        val fast = AutoZoom()
        repeat(3) { fast.update(50.0, 1.0, 1, 1e9) }
        assertEquals(1500.0, fast.lookAhead, 1e-9)
    }

    @Test
    fun zoomStepsTowardsTheTargetAtLimitedRates() {
        // starts at 16.5; at 13.9 m/s the map should show 556 m: zoom out at 0.1 per second
        val a = AutoZoom()
        a.measure()
        val z0 = a.zoom
        a.update(13.9, 1.0, 1, 1e9)
        assertEquals(zoomFor(556.0), a.target, 1e-6)
        assertEquals(z0 - 0.1, a.zoom, 1e-9)
        // in again (slow, 250 m) at 0.25 per second
        val b = AutoZoom(14.0)
        b.measure()
        b.update(5.0, 1.0, 1, 1e9)
        assertEquals(14.25, b.zoom, 1e-9)
        // dt scales the step, long gaps count as 2 s
        val c = AutoZoom(14.0)
        c.measure()
        c.update(5.0, 10.0, 1, 1e9)
        assertEquals(14.5, c.zoom, 1e-9)
    }

    @Test
    fun deadBandIgnoresSmallDifferences() {
        val k = 300.0 * 2.0.pow(16)
        val a = AutoZoom(zoomFor(556.0, k) + 0.1) // 0.1 too close
        a.measure(k)
        repeat(10) { assertEquals(zoomFor(556.0, k) + 0.1, a.update(13.9, 1.0, 1, 1e9), 1e-9) }
        // a bigger difference moves it all the way, not only to the edge of the dead band
        val b = AutoZoom(zoomFor(556.0, k) + 0.5)
        b.measure(k)
        repeat(20) { b.update(13.9, 1.0, 1, 1e9); b.measure(k) }
        assertTrue(abs(b.zoom - zoomFor(556.0, k)) < AutoZoom.SETTLED + 1e-9)
    }

    @Test
    fun noOscillationAtSteadyNoisySpeed() {
        val a = AutoZoom()
        a.measure()
        val noise = listOf(0.0, 0.8, -0.6, 1.1, -1.0, 0.3, -0.4, 0.9, -0.7)
        repeat(60) { a.update(13.9 + noise[it % noise.size], 1.0, 1, 1e9); a.measure() }
        val z = a.zoom
        var changes = 0
        repeat(60) {
            val before = a.zoom
            a.update(13.9 + noise[it % noise.size], 1.0, 1, 1e9)
            a.measure()
            if (a.zoom != before) changes++
        }
        assertEquals(0, changes)
        assertEquals(z, a.zoom, 1e-9)
    }

    @Test
    fun holdsBelowWalkingPace() {
        val a = AutoZoom(17.0)
        a.measure()
        repeat(10) { assertEquals(17.0, a.update(1.0, 1.0, 1, 1e9), 1e-9) }
    }

    @Test
    fun clampedToZoomRange() {
        val far = AutoZoom()
        far.measured(16.5, 10.0) // a map that shows almost nothing: wants to zoom far out
        far.update(30.0, 1.0, 1, 1e9)
        assertEquals(AutoZoom.MIN_ZOOM, far.target, 1e-9)
        val near = AutoZoom()
        near.measured(16.5, 1e6)
        near.update(5.0, 1.0, 1, 1e9)
        assertEquals(AutoZoom.MAX_ZOOM, near.target, 1e-9)
    }

    @Test
    fun noMeasurementKeepsStartZoom() {
        val a = AutoZoom()
        repeat(5) { assertEquals(AutoZoom.START_ZOOM, a.update(30.0, 1.0, 1, 1e9), 1e-9) }
    }

    @Test
    fun turnShortensLookAheadAndStaysLocked() {
        val a = AutoZoom()
        repeat(3) { a.update(13.9, 1.0, 4, 2000.0) }
        assertEquals(556.0, a.lookAhead, 1.0)
        a.update(13.9, 1.0, 4, 500.0) // within the look-ahead: show the turn and 40 m beyond
        assertEquals(540.0, a.lookAhead, 1e-9)
        a.update(13.9, 1.0, 4, 100.0)
        assertEquals(150.0, a.lookAhead, 1e-9) // at least 150 m
        // slowing (look-ahead by speed shrinks below the distance) or speeding up changes nothing until the turn
        val b = AutoZoom()
        repeat(3) { b.update(13.9, 1.0, 4, 2000.0) }
        b.update(13.9, 1.0, 4, 500.0)
        repeat(6) { b.update(7.0, 1.0, 4, 450.0) } // 280 m by speed, but the turn stays shown
        assertEquals(490.0, b.lookAhead, 1e-9)
        repeat(6) { b.update(30.0, 1.0, 4, 400.0) }
        assertEquals(440.0, b.lookAhead, 1e-9)
        // past it (the next step is another one): by speed again
        b.update(30.0, 1.0, 5, 5000.0)
        assertTrue(b.lookAhead > 800.0)
    }

    @Test
    fun afterTheTurnZoomsOutSlowly() {
        val k = 300.0 * 2.0.pow(16)
        val a = AutoZoom(zoomFor(150.0, k))
        a.measure(k)
        repeat(3) { a.update(13.9, 1.0, 4, 60.0) }
        val z = a.zoom
        a.update(13.9, 1.0, 5, 3000.0)
        assertEquals(z - 0.1, a.zoom, 1e-9)
    }

    @Test
    fun userZoomIsKept() {
        val a = AutoZoom()
        a.measure()
        a.set(12.0)
        a.update(13.9, 1.0, 1, 1e9)
        assertEquals(12.25, a.zoom, 1e-9) // back towards the range from where the user left it
    }

    @Test
    fun bearingBlendsIntoTheNextPiece() {
        // 200 m north, then 200 m east (about 0.0018° lat / 0.0027° lon here)
        val a = LatLon(48.0, 11.0)
        val b = LatLon(48.0 + 200 / 111_195.0, 11.0)
        val c = LatLon(b.lat, 11.0 + 200 / (111_195.0 * kotlin.math.cos(Math.toRadians(48.0))))
        val r = RouteBearing(listOf(a, b, c))
        val len = Format.metres(a, b)
        assertEquals(0.0, r.at(10.0)!!, 0.5)
        assertEquals(0.0, r.at(len - 50)!!, 0.5) // blending only over the last 50 m
        assertEquals(90.0 * 0.25, r.at(len - 25)!!, 0.5) // halfway: a quarter of the turn
        assertEquals(90.0, r.at(len + 1)!!, 0.5)
        // short pieces blend over their whole length
        val d = LatLon(a.lat + 20 / 111_195.0, a.lon)
        val e = LatLon(d.lat, a.lon + 20 / (111_195.0 * kotlin.math.cos(Math.toRadians(48.0))))
        val s = RouteBearing(listOf(a, d, e))
        assertEquals(0.0, s.at(0.0)!!, 0.5)
        assertEquals(22.5, s.at(Format.metres(a, d) / 2)!!, 0.5)
        assertTrue(RouteBearing(listOf(a)).at(0.0) == null)
    }
}
