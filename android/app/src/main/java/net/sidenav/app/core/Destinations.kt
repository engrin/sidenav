package net.sidenav.app.core

import org.json.JSONArray
import org.json.JSONObject

/**
 * A destination the user went to or starred: the place as search gave it (its point and target street, no ids of the
 * region, so it still works after the region is rebuilt), the side asked for, and for a favourite its [name].
 */
data class Saved(val place: Place, val side: Side, val name: String? = null)

/** Favourites (in the user's order) and recent destinations (newest first, at most [MAX_RECENTS]). */
data class Destinations(val favourites: List<Saved> = emptyList(), val recents: List<Saved> = emptyList()) {
    /** A route was computed to [s]: it goes to the top of the recents, replacing an entry at the same place. */
    fun visited(s: Saved) = copy(recents = (listOf(s.copy(name = null)) + recents.filterNot { same(it, s) }).take(MAX_RECENTS))

    /** Stars [s] (its name set), or renames the favourite already at its place, keeping its position. */
    fun star(s: Saved): Destinations {
        val i = favourites.indexOfFirst { same(it, s) }
        return copy(favourites = if (i < 0) favourites + s else favourites.toMutableList().also { it[i] = s })
    }

    fun favourite(at: LatLon): Saved? = favourites.firstOrNull { near(it.place.point, at) }

    fun unstar(at: LatLon) = copy(favourites = favourites.filterNot { near(it.place.point, at) })

    fun forget(at: LatLon) = copy(recents = recents.filterNot { near(it.place.point, at) })

    fun toJson(): String = JSONObject().apply {
        put("favourites", JSONArray(favourites.map(::savedJson)))
        put("recents", JSONArray(recents.map(::savedJson)))
    }.toString()

    companion object {
        const val MAX_RECENTS = 15

        /** Entries closer than this are the same place (two search answers for one address give the same point). */
        const val SAME_M = 10.0

        /** Reads [toJson]'s text; entries that do not parse are dropped, a broken file gives no entries. */
        fun parse(json: String?): Destinations {
            val o = runCatching { JSONObject(json ?: return Destinations()) }.getOrElse { return Destinations() }
            fun list(k: String): List<Saved> {
                val a = o.optJSONArray(k) ?: return emptyList()
                return (0 until a.length()).mapNotNull { i ->
                    runCatching {
                        val e = a.getJSONObject(i)
                        Saved(Json.place(e.getJSONObject("place")), Side.of(e.optString("side")) ?: Side.RIGHT, if (e.isNull("name")) null else e.getString("name"))
                    }.getOrNull()
                }
            }
            return Destinations(list("favourites"), list("recents"))
        }

        private fun near(a: LatLon, b: LatLon) = Format.metres(a, b) < SAME_M

        private fun same(a: Saved, b: Saved) = near(a.place.point, b.place.point)

        private fun savedJson(s: Saved) = JSONObject().apply {
            put("place", placeJson(s.place))
            put("side", s.side.wire)
            put("name", s.name ?: JSONObject.NULL)
        }

        /** The bridge's place format, so [Json.place] reads it back. */
        private fun placeJson(p: Place) = JSONObject().apply {
            put("kind", p.kind.name.lowercase())
            put("label", p.label)
            put("lat", p.point.lat)
            put("lon", p.point.lon)
            put("name", p.name)
            put("street", p.street ?: JSONObject.NULL)
            put("housenumber", p.housenumber ?: JSONObject.NULL)
            put("postcode", p.postcode ?: JSONObject.NULL)
            put("city", p.city ?: JSONObject.NULL)
            put("osm_tag", p.osmTag)
            put("target_street", p.targetStreet ?: JSONObject.NULL)
            put("side_matters", p.sideMatters)
            put("hint", p.hint ?: JSONObject.NULL)
        }
    }
}
