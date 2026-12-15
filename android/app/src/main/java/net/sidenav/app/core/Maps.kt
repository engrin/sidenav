package net.sidenav.app.core

import android.app.DownloadManager
import android.content.Context
import android.net.Uri
import android.os.StatFs
import net.sidenav.app.BuildConfig
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.io.IOException
import java.net.HttpURLConnection
import java.net.URL
import java.security.MessageDigest

/** One file of a region in the catalog: kind is "snr", "idx" or "pmtiles". */
data class MapFile(val kind: String, val name: String, val url: String, val size: Long, val sha256: String)

/** A downloadable region; [date] is the day of the OSM extract it was built from. */
data class MapRegion(val id: String, val name: String, val date: String, val files: List<MapFile>) {
    val size get() = files.sumOf { it.size }

    /** The same files (by SHA-256): maps of another .snr format can carry the same date. */
    fun sameFiles(o: MapRegion) = files.map { it.sha256 }.toSet() == o.files.map { it.sha256 }.toSet()
}

/** Download progress over all files of a region. */
data class MapProgress(val regionId: String, val done: Long, val total: Long, val failed: Boolean, val complete: Boolean)

/**
 * Region maps from the public catalog (built by the Maps workflow, published by the Site workflow): reading the
 * catalog, downloading through Android's DownloadManager (keeps running when the app is closed), checking the
 * SHA-256 and moving the files into the data folder as `<id>.snr`, `.idx`, `.pmtiles`. The installed version of a
 * region is kept in `<id>.region.json` next to its files.
 */
class Maps(private val context: Context, private val dir: File) {
    private val dm = context.getSystemService(DownloadManager::class.java)
    private val prefs = context.getSharedPreferences("maps", Context.MODE_PRIVATE)

    /** Fetches the catalog for this app's .snr format. Network: call off the main thread. Throws IOException. */
    fun catalog(): List<MapRegion> {
        val c = URL(BuildConfig.MAPS_CATALOG).openConnection() as HttpURLConnection
        c.connectTimeout = 15_000
        c.readTimeout = 15_000
        try {
            if (c.responseCode == 404) return emptyList() // no maps for this format yet
            if (c.responseCode != 200) throw IOException("HTTP ${c.responseCode}")
            return parse(c.inputStream.bufferedReader().use { it.readText() })
        } finally {
            c.disconnect()
        }
    }

    /** The installed version of each region, by id. */
    fun installed(): Map<String, MapRegion> =
        dir.listFiles { f -> f.name.endsWith(".region.json") }.orEmpty()
            .mapNotNull { f -> runCatching { region(JSONObject(f.readText())) }.getOrNull() }
            .associateBy { it.id }

    /** Free space in the data folder, in bytes. */
    fun freeBytes(): Long = StatFs(dir.path).availableBytes

    /** Starts downloading every file of [r]; any earlier unfinished download is dropped. */
    fun start(r: MapRegion) {
        cancel()
        val ids = r.files.map { f ->
            dm.enqueue(
                DownloadManager.Request(Uri.parse(f.url))
                    .setTitle("SideNav: ${r.name}")
                    .setDescription(f.name)
                    .setNotificationVisibility(DownloadManager.Request.VISIBILITY_VISIBLE)
                    .setAllowedOverMetered(true)
                    .setDestinationInExternalFilesDir(context, DOWNLOAD_DIR, f.name),
            )
        }
        prefs.edit().putString(PENDING, json(r).toString()).putString(IDS, ids.joinToString(",")).apply()
    }

    /** The region being downloaded, or null. */
    fun pending(): MapRegion? = prefs.getString(PENDING, null)?.let { region(JSONObject(it)) }

    /** Progress of the pending download, or null when none is pending. */
    fun progress(): MapProgress? {
        val r = pending() ?: return null
        val ids = ids()
        var done = 0L
        var finished = 0
        var failed = false
        dm.query(DownloadManager.Query().setFilterById(*ids)).use { c ->
            while (c.moveToNext()) {
                done += c.getLong(c.getColumnIndexOrThrow(DownloadManager.COLUMN_BYTES_DOWNLOADED_SO_FAR))
                when (c.getInt(c.getColumnIndexOrThrow(DownloadManager.COLUMN_STATUS))) {
                    DownloadManager.STATUS_SUCCESSFUL -> finished++
                    DownloadManager.STATUS_FAILED -> failed = true
                }
            }
            if (c.count < ids.size) failed = true // removed from the system's list (e.g. cleared by the user)
        }
        return MapProgress(r.id, done, r.size, failed, finished == ids.size)
    }

    /**
     * Installs the completed download: checks each file's SHA-256, then moves them into place. Slow (hashes
     * hundreds of MB): call off the main thread. Throws IOException when a file is damaged; the download is dropped.
     */
    fun install() {
        val r = pending() ?: return
        try {
            val down = context.getExternalFilesDir(DOWNLOAD_DIR) ?: throw IOException("Speicher nicht verfügbar")
            for (f in r.files) {
                val got = sha256(File(down, f.name))
                if (!got.equals(f.sha256, ignoreCase = true)) throw IOException("${f.name}: Prüfsumme stimmt nicht")
            }
            for (f in r.files) {
                // an open engine keeps reading the old file (mmap) until the region is reopened
                val target = File(dir, "${r.id}.${f.kind}").also { it.delete() }
                if (!File(down, f.name).renameTo(target)) throw IOException("${f.name}: konnte nicht verschoben werden")
            }
            File(dir, "${r.id}.region.json").writeText(json(r).toString())
        } finally {
            cancel()
        }
    }

    /** Drops the pending download and its partial files. */
    fun cancel() {
        val ids = ids()
        if (ids.isNotEmpty()) dm.remove(*ids)
        prefs.edit().remove(PENDING).remove(IDS).apply()
        context.getExternalFilesDir(DOWNLOAD_DIR)?.listFiles()?.forEach { it.delete() }
    }

    /** Deletes an installed region's files. */
    fun delete(id: String) {
        for (ext in listOf("snr", "idx", "pmtiles", "region.json")) File(dir, "$id.$ext").delete()
    }

    private fun ids(): LongArray =
        prefs.getString(IDS, null)?.split(",")?.filter { it.isNotBlank() }?.map { it.toLong() }?.toLongArray()
            ?: LongArray(0)

    companion object {
        private const val DOWNLOAD_DIR = "download"
        private const val PENDING = "pending"
        private const val IDS = "ids"

        fun parse(json: String): List<MapRegion> {
            val a = JSONObject(json).getJSONArray("regions")
            return (0 until a.length()).map { region(a.getJSONObject(it)) }
        }

        fun region(o: JSONObject): MapRegion {
            val fs = o.getJSONArray("files")
            return MapRegion(
                id = o.getString("id"),
                name = o.getString("name"),
                date = o.getString("date"),
                files = (0 until fs.length()).map { i ->
                    val f = fs.getJSONObject(i)
                    MapFile(f.getString("kind"), f.getString("name"), f.getString("url"), f.getLong("size"), f.getString("sha256"))
                },
            )
        }

        fun json(r: MapRegion): JSONObject = JSONObject()
            .put("id", r.id).put("name", r.name).put("date", r.date)
            .put("files", JSONArray(r.files.map { f ->
                JSONObject().put("kind", f.kind).put("name", f.name).put("url", f.url).put("size", f.size).put("sha256", f.sha256)
            }))

        fun sha256(file: File): String {
            val md = MessageDigest.getInstance("SHA-256")
            file.inputStream().use { s ->
                val buf = ByteArray(1 shl 20)
                while (true) {
                    val n = s.read(buf)
                    if (n < 0) break
                    md.update(buf, 0, n)
                }
            }
            return md.digest().joinToString("") { "%02x".format(it) }
        }
    }
}
