package net.sidenav.app.core

import android.content.Context
import net.sidenav.app.BuildConfig
import java.io.File
import java.io.IOException
import java.net.HttpURLConnection
import java.net.URL

/** A corrections file checked against the region: [error] when it does not parse, else the entries on no road. */
data class CorrectionsCheck(val error: String?, val count: Int, val unmatched: List<Unmatched>)

/** An entry that lies on no road of the region ([index] counted from 1). */
data class Unmatched(val index: Int, val kind: String, val at: LatLon, val note: String?)

/**
 * The user's `corrections.toml` in the data folder (read by [Engine.open]), and the web address it was last loaded
 * from (at first the project's shared file on the public page). Loading from the address replaces the file; editing on the phone changes the file only.
 */
class Corrections(context: Context, val file: File) {
    private val prefs = context.getSharedPreferences("corrections", Context.MODE_PRIVATE)

    var url: String
        get() = prefs.getString("url", null) ?: BuildConfig.CORRECTIONS_URL
        set(v) = prefs.edit().putString("url", v).apply()

    /** When the file was last loaded from [url] (ms since 1970), 0 = never. */
    var loadedAt: Long
        get() = prefs.getLong("loaded_at", 0)
        set(v) = prefs.edit().putLong("loaded_at", v).apply()

    /** Whether routes use the file; switched off, the file is kept but ignored. */
    var enabled: Boolean
        get() = prefs.getBoolean("enabled", true)
        set(v) = prefs.edit().putBoolean("enabled", v).apply()

    fun read(): String = if (file.exists()) file.readText() else ""

    /** Replaces the file; blank text removes it. */
    fun write(text: String) {
        if (text.isBlank()) {
            file.delete()
            return
        }
        val tmp = File(file.path + ".tmp")
        tmp.writeText(text)
        if (!tmp.renameTo(file)) throw IOException("${file.name} konnte nicht gespeichert werden")
    }

    companion object {
        private const val MAX_BYTES = 1 shl 20

        /** Downloads the text at [url] (http or https, at most 1 MiB). Throws IOException. */
        fun fetch(url: String): String {
            val u = URL(rawUrl(url))
            if (u.protocol != "https" && u.protocol != "http") throw IOException("Nur http- und https-Adressen")
            val c = u.openConnection() as HttpURLConnection
            c.connectTimeout = 15_000
            c.readTimeout = 15_000
            try {
                if (c.responseCode != 200) throw IOException("HTTP ${c.responseCode}")
                val out = java.io.ByteArrayOutputStream()
                c.inputStream.use { input ->
                    val buf = ByteArray(8192)
                    while (true) {
                        val n = input.read(buf)
                        if (n < 0) break
                        out.write(buf, 0, n)
                        if (out.size() > MAX_BYTES) throw IOException("Datei größer als 1 MB")
                    }
                }
                return out.toString("UTF-8")
            } finally {
                c.disconnect()
            }
        }

        /** A GitHub file page (`github.com/<user>/<repo>/blob/<ref>/<path>`) as its raw file; other addresses as given. */
        fun rawUrl(url: String): String {
            val m = Regex("""^https://github\.com/([^/]+)/([^/]+)/blob/(.+)$""").find(url.trim())
                ?: return url.trim()
            val (user, repo, rest) = m.destructured
            return "https://raw.githubusercontent.com/$user/$repo/$rest"
        }
    }
}
