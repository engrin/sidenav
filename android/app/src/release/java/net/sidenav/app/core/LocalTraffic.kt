package net.sidenav.app.core

import java.io.File

/** Release builds always ask the service; the debug build can read a local file instead. */
object LocalTraffic {
    @Suppress("UNUSED_PARAMETER")
    fun answers(dir: File): String? = null
}
