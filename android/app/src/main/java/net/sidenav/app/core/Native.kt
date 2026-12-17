package net.sidenav.app.core

/** The Rust side (`bridge/src/lib.rs`). Every call exchanges JSON; errors arrive as [java.io.IOException]. */
internal object Native {
    init {
        System.loadLibrary("sidenav_bridge")
    }

    /** Opens a region; returns a handle for the other calls. [corrections] may be null or a missing file. */
    @JvmStatic external fun open(snr: String, idx: String, corrections: String?): Long

    /** Places as a JSON array. [lat]/[lon] NaN: no position to rank by. */
    @JvmStatic external fun search(handle: Long, text: String, lat: Double, lon: Double, limit: Int): String

    @JvmStatic external fun reverse(handle: Long, lat: Double, lon: Double, limit: Int): String

    /** `{"ok":true,"route":{…}}` or `{"ok":false,"error":"…","message":"…"}`. */
    @JvmStatic external fun route(handle: Long, request: String): String

    /** A corrections file checked against the region (see `Engine::check_corrections` in the bridge). */
    @JvmStatic external fun checkCorrections(handle: Long, text: String): String

    /** The region's motorways as a JSON array (`Engine::motorways`). */
    @JvmStatic external fun motorways(handle: Long): String

    /** Replaces the live traffic used for routes (`Engine::set_traffic`). */
    @JvmStatic external fun setTraffic(handle: Long, answers: String): String

    @JvmStatic external fun close(handle: Long)
}
