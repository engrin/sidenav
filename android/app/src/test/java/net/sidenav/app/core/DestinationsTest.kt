package net.sidenav.app.core

import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class DestinationsTest {
    private fun place(label: String, lat: Double, lon: Double, street: String? = "Plinganserstraße") = Place(
        PlaceKind.ADDRESS, label, LatLon(lat, lon), street ?: label, street, "134", "81369", "München", "place=house", street,
    )

    private val home = Saved(place("Plinganserstraße 134, 81369 München", 48.1028, 11.54045), Side.RIGHT)
    private val landsberg = Saved(place("Landsberg am Lech", 48.05, 10.87, street = null).copy(kind = PlaceKind.LOCALITY), Side.ANY)

    @Test
    fun recentsNewestFirstWithoutDuplicates() {
        var d = Destinations().visited(home).visited(landsberg)
        assertEquals(listOf(landsberg, home), d.recents)
        // the same address again (a point 3 m off), now with the left side: moves to the top, one entry
        val again = Saved(place("Plinganserstraße 134, 81369 München", 48.10283, 11.54045), Side.LEFT)
        d = d.visited(again)
        assertEquals(listOf(again, landsberg), d.recents)
    }

    @Test
    fun recentsKeepTheLast15() {
        var d = Destinations()
        for (i in 0 until 20) d = d.visited(Saved(place("Nr $i", 48.0 + i * 0.01, 11.0), Side.RIGHT))
        assertEquals(Destinations.MAX_RECENTS, d.recents.size)
        assertEquals("Nr 19", d.recents.first().place.label)
        assertEquals("Nr 5", d.recents.last().place.label)
    }

    @Test
    fun starRenameUnstar() {
        var d = Destinations().star(landsberg.copy(name = "Landsberg")).star(home.copy(name = "Plinganserstraße 134"))
        d = d.star(home.copy(name = "Zuhause"))
        assertEquals(listOf("Landsberg", "Zuhause"), d.favourites.map { it.name })
        assertEquals("Zuhause", d.favourite(LatLon(48.10281, 11.54045))?.name)
        d = d.unstar(home.place.point)
        assertNull(d.favourite(home.place.point))
        assertEquals(1, d.favourites.size)
    }

    @Test
    fun forgetRemovesOnlyThatRecent() {
        val d = Destinations().visited(home).visited(landsberg).star(home.copy(name = "Zuhause")).forget(home.place.point)
        assertEquals(listOf(landsberg), d.recents)
        assertEquals(1, d.favourites.size)
    }

    @Test
    fun jsonRoundTrip() {
        val d = Destinations().visited(home).visited(landsberg).star(home.copy(name = "Arbeit"))
        assertEquals(d, Destinations.parse(d.toJson()))
    }

    @Test
    fun brokenJsonGivesNothing() {
        assertEquals(Destinations(), Destinations.parse(null))
        assertEquals(Destinations(), Destinations.parse("not json"))
        // an entry without a place is dropped, the others stay
        val good = JSONObject(Destinations().visited(home).toJson()).getJSONArray("recents").getJSONObject(0)
        val text = JSONObject().put("recents", JSONArray().put(JSONObject().put("side", "left")).put(good)).toString()
        assertEquals(listOf(home), Destinations.parse(text).recents)
    }

    @Test
    fun fallbackKeepsHintAndSide() {
        val street = Saved(
            place("Saarburgstraße, 86899 Landsberg am Lech", 48.04, 10.87, "Saarburgstraße")
                .copy(kind = PlaceKind.STREET, housenumber = null, sideMatters = false, hint = "Hausnummer 37 nicht gefunden – Straße"),
            Side.RIGHT,
        )
        val back = Destinations.parse(Destinations().visited(street).toJson()).recents.single()
        assertEquals(street, back)
    }
}
