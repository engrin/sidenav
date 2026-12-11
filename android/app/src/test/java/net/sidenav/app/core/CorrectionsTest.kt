package net.sidenav.app.core

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class CorrectionsTest {
    @Test
    fun githubFilePagesLoadAsRawFiles() {
        assertEquals(
            "https://raw.githubusercontent.com/u/r/main/dir/corrections.toml",
            Corrections.rawUrl(" https://github.com/u/r/blob/main/dir/corrections.toml "),
        )
        assertEquals("https://example.org/c.toml", Corrections.rawUrl("https://example.org/c.toml"))
    }

    @Test
    fun parsesTheCheck() {
        val ok = Json.correctionsCheck(
            """{"ok":true,"count":2,"unmatched":[{"index":2,"kind":"give_way","at":[47.0,10.0],"note":null}]}""",
        )
        assertNull(ok.error)
        assertEquals(2, ok.count)
        assertEquals(Unmatched(2, "give_way", LatLon(47.0, 10.0), null), ok.unmatched.single())

        val bad = Json.correctionsCheck("""{"ok":false,"message":"unknown variant `stopp`"}""")
        assertEquals("unknown variant `stopp`", bad.error)
    }
}
