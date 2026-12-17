package net.sidenav.app.core

import java.io.Closeable
import java.io.File

/**
 * The files of one region, all built from the same OSM extract: `<name>.snr` (routing),
 * `<name>.idx` (search), optionally `<name>.pmtiles` (map) and the user's `corrections.toml`.
 */
data class Region(val name: String, val snr: File, val idx: File, val pmtiles: File?, val corrections: File) {
    companion object {
        /** The first region found in [dir], or null. */
        fun find(dir: File): Region? {
            val snr = dir.listFiles { f -> f.extension == "snr" }?.minByOrNull { it.name } ?: return null
            val name = snr.nameWithoutExtension
            val idx = File(dir, "$name.idx").takeIf { it.exists() } ?: return null
            return Region(name, snr, idx, File(dir, "$name.pmtiles").takeIf { it.exists() }, File(dir, "corrections.toml"))
        }
    }
}

/** Router and search for one region. Thread-safe: search and route may run at the same time. */
class Engine private constructor(private var handle: Long) : Closeable {
    companion object {
        /** Opens the region, with its corrections file unless [corrections] is false; slow only the first time the
         *  files are read (mmap). Throws IOException. */
        fun open(r: Region, corrections: Boolean = true) =
            Engine(Native.open(r.snr.path, r.idx.path, r.corrections.path.takeIf { corrections }))
    }

    fun search(text: String, near: LatLon?, limit: Int = 10): List<Place> =
        Json.places(Native.search(live(), text, near?.lat ?: Double.NaN, near?.lon ?: Double.NaN, limit))

    fun reverse(at: LatLon, limit: Int = 3): List<Place> = Json.places(Native.reverse(live(), at.lat, at.lon, limit))

    fun route(req: RouteRequest): RouteResult = Json.routeResult(Native.route(live(), req.toJson()))

    fun checkCorrections(text: String): CorrectionsCheck = Json.correctionsCheck(Native.checkCorrections(live(), text))

    /** The region's motorways ("A8", "A9", …), as the traffic service names them. */
    fun motorways(): List<String> = Traffic.roads(Native.motorways(live()))

    /** Routes from now on use the jams and closures in [answers] (from [Traffic.fetch]; "[]" for none). */
    fun setTraffic(answers: String): TrafficInfo? = Traffic.parse(Native.setTraffic(live(), answers))

    @Synchronized
    override fun close() {
        if (handle != 0L) Native.close(handle)
        handle = 0
    }

    private fun live(): Long = handle.also { check(it != 0L) { "Engine is closed" } }
}
