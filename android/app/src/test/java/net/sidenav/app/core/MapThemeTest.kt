package net.sidenav.app.core

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.time.Instant

class MapThemeTest {
    private val munich = LatLon(48.1372, 11.5755)
    private fun ms(utc: String) = Instant.parse(utc).toEpochMilli()
    private val minute = 60_000L

    /** The sun crosses -6° (civil twilight) at [utc] (given to the minute): checked a minute and a half either side. */
    private fun twilight(utc: String, evening: Boolean) {
        val t = ms(utc)
        val before = Sun.elevation(t - 90_000, munich)
        val after = Sun.elevation(t + 90_000, munich)
        if (evening) {
            assertTrue("$utc before: $before", before > MapTheme.TWILIGHT_DEG)
            assertTrue("$utc after: $after", after < MapTheme.TWILIGHT_DEG)
        } else {
            assertTrue("$utc before: $before", before < MapTheme.TWILIGHT_DEG)
            assertTrue("$utc after: $after", after > MapTheme.TWILIGHT_DEG)
        }
    }

    // US Naval Observatory (aa.usno.navy.mil/api/rstt/oneday, 48.1372 N 11.5755 E, UTC), read 2026-12-12
    @Test
    fun civilTwilightMunichSummer() {
        twilight("2026-06-21T02:32:00Z", evening = false)
        twilight("2026-06-21T19:59:00Z", evening = true)
    }

    @Test
    fun civilTwilightMunichWinter() {
        twilight("2026-12-21T06:25:00Z", evening = false)
        twilight("2026-12-21T15:59:00Z", evening = true)
    }

    @Test
    fun nightIsDarkWhateverTheSensor() {
        val t = MapTheme()
        assertTrue(t.update(ms("2026-12-21T20:00:00Z"), munich, 5000f, false))
        assertFalse(t.update(ms("2026-12-21T11:00:00Z"), munich, 5000f, false))
    }

    @Test
    fun noPositionUsesGermany() {
        val t = MapTheme()
        assertFalse(t.update(ms("2026-06-21T12:00:00Z"), null, null, false))
        assertTrue(t.update(ms("2026-06-21T23:00:00Z"), null, null, false))
    }

    @Test
    fun darkSensorWithHysteresis() {
        val t = MapTheme()
        val noon = ms("2026-06-21T11:00:00Z")
        assertFalse(t.update(noon, munich, 800f, false))
        // dark around the phone: dark after 3 s, not before
        assertFalse(t.update(noon + 1_000, munich, 5f, false))
        assertFalse(t.update(noon + 3_000, munich, 5f, false))
        assertTrue(t.update(noon + 4_000, munich, 5f, false))
        // between the two thresholds: stays dark
        assertTrue(t.update(noon + 60_000, munich, 60f, false))
        // bright again: light only after 15 s
        assertTrue(t.update(noon + 61_000, munich, 500f, false))
        assertTrue(t.update(noon + 75_000, munich, 500f, false))
        assertFalse(t.update(noon + 76_000, munich, 500f, false))
    }

    @Test
    fun shortShadowsDoNotFlicker() {
        val t = MapTheme()
        val noon = ms("2026-06-21T11:00:00Z")
        for (i in 0 until 30) {
            // a bridge every other second
            assertFalse(t.update(noon + i * 1_000L, munich, if (i % 2 == 0) 10f else 800f, false))
        }
    }

    @Test
    fun tunnelIsDarkAtOnce() {
        val t = MapTheme()
        val noon = ms("2026-06-21T11:00:00Z")
        assertFalse(t.update(noon, munich, null, false))
        assertTrue(t.update(noon + 1_000, munich, null, true))
        // out of the tunnel (no light sensor): light after 15 s
        assertTrue(t.update(noon + 2 * minute, munich, null, false))
        assertTrue(t.update(noon + 2 * minute + 14_000, munich, null, false))
        assertFalse(t.update(noon + 2 * minute + 15_000, munich, null, false))
        // a lit tunnel with a bright sensor is still a tunnel
        assertTrue(t.update(noon + 5 * minute, munich, 400f, true))
    }
}
