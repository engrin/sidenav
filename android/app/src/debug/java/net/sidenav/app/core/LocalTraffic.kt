package net.sidenav.app.core

import java.io.File

/**
 * Debug builds only (release has a stub): traffic answers from `traffic-test.json` in the app folder, used instead
 * of the service while the file is there, to try made-up jams and closures on the emulator.
 */
object LocalTraffic {
    fun answers(dir: File): String? = File(dir, "traffic-test.json").takeIf { it.isFile }?.readText()
}
