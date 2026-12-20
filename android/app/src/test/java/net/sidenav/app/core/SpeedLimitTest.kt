package net.sidenav.app.core

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class SpeedLimitTest {
    private val limits = listOf(
        LimitChange(0.0, 0), LimitChange(100.0, 50), LimitChange(400.0, 7), LimitChange(500.0, 30),
        LimitChange(900.0, 255), LimitChange(5000.0, 120),
    )

    @Test
    fun signAlongTheRoute() {
        assertNull(SpeedLimit.at(limits, 50.0)) // not mapped
        assertEquals(50, SpeedLimit.at(limits, 100.0))
        assertEquals(50, SpeedLimit.at(limits, 399.9))
        assertNull(SpeedLimit.at(limits, 450.0)) // walking pace: no number sign
        assertEquals(30, SpeedLimit.at(limits, 600.0))
        assertNull(SpeedLimit.at(limits, 2000.0)) // no limit
        assertEquals(120, SpeedLimit.at(limits, 9e9)) // past the end: the last one
        assertNull(SpeedLimit.at(emptyList(), 10.0))
    }

    @Test
    fun overTheLimitOnlyAfterSomeSeconds() {
        val o = OverSpeed()
        assertFalse(o.update(0, 53.0, 50)) // within the tolerance (3 km/h)
        assertFalse(o.update(1000, 54.0, 50))
        assertFalse(o.update(2000, 58.0, 50))
        assertFalse(o.update(3000, 52.0, 50)) // a dip resets the wait
        assertFalse(o.update(4000, 58.0, 50))
        assertFalse(o.update(6000, 58.0, 50))
        assertTrue(o.update(7000, 58.0, 50))
        assertTrue(o.update(8000, 50.0, 50)) // one slow fix keeps it red
        assertTrue(o.update(9000, 60.0, 50))
        assertTrue(o.update(10000, 50.0, 50))
        assertFalse(o.update(12000, 49.0, 50)) // two seconds within the limit
    }

    @Test
    fun noSignNoWarning() {
        val o = OverSpeed()
        o.update(0, 90.0, 50)
        assertTrue(o.update(3000, 90.0, 50))
        assertFalse(o.update(4000, 90.0, null)) // e.g. onto a motorway without a limit
        assertFalse(o.update(5000, 90.0, 80)) // a new limit: wait again
        assertTrue(o.update(8000, 90.0, 80))
    }
}
