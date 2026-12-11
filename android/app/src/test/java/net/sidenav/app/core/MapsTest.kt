package net.sidenav.app.core

import org.junit.Assert.assertEquals
import org.junit.Test
import java.io.File

class MapsTest {
    // the format .github/workflows/maps.yml writes
    private val catalog = """
        {"format": 1, "snr": 5, "attribution": "© OpenStreetMap contributors, ODbL", "regions": [
         {"id": "oberbayern", "name": "Oberbayern", "date": "2026-12-10", "files": [
          {"kind": "snr", "name": "oberbayern-2026-12-10.snr", "url": "https://example.org/a.snr", "size": 74361436, "sha256": "ab"},
          {"kind": "idx", "name": "oberbayern-2026-12-10.idx", "url": "https://example.org/a.idx", "size": 32105320, "sha256": "cd"},
          {"kind": "pmtiles", "name": "oberbayern-2026-12-10.pmtiles", "url": "https://example.org/a.pmtiles", "size": 1000, "sha256": "ef"}]}]}
    """.trimIndent()

    @Test
    fun parsesCatalog() {
        val r = Maps.parse(catalog).single()
        assertEquals("oberbayern", r.id)
        assertEquals("2026-12-10", r.date)
        assertEquals(listOf("snr", "idx", "pmtiles"), r.files.map { it.kind })
        assertEquals(74361436L + 32105320L + 1000L, r.size)
    }

    @Test
    fun installedRecordRoundTrips() {
        val r = Maps.parse(catalog).single()
        assertEquals(r, Maps.region(Maps.json(r)))
    }

    @Test
    fun sha256OfFile() {
        val f = File.createTempFile("sidenav", ".bin").apply { writeText("abc"); deleteOnExit() }
        assertEquals("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad", Maps.sha256(f))
    }
}
