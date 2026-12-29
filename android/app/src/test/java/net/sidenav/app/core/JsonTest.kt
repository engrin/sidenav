package net.sidenav.app.core

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** The JSON shapes come from bridge/src/lib.rs; these samples are cut from its real output. */
class JsonTest {
    @Test
    fun places() {
        val p = Json.places(
            """[{"kind":"address","label":"Plinganserstraße 134, 81369 München","lat":48.1028,"lon":11.54045,
               "name":"Plinganserstraße","street":"Plinganserstraße","housenumber":"134","postcode":"81369",
               "city":"München","osm_tag":"place=house","target_street":"Plinganserstraße"},
               {"kind":"locality","label":"Landsberg am Lech","lat":48.05,"lon":10.87,"name":"Landsberg am Lech","street":null,
               "housenumber":null,"postcode":null,"city":null,"osm_tag":"place=town","target_street":null}]"""
        )
        assertEquals(PlaceKind.ADDRESS, p[0].kind)
        assertEquals("Plinganserstraße", p[0].targetStreet)
        assertEquals(LatLon(48.1028, 11.54045), p[0].point)
        assertEquals(PlaceKind.LOCALITY, p[1].kind)
        assertNull(p[1].targetStreet)
        assertNull(p[1].street)
    }

    @Test
    fun fallbackPlaces() {
        val p = Json.places(
            """[{"kind":"street","label":"Saarburgstraße, 86899 Landsberg am Lech","lat":48.04,"lon":10.87,
               "name":"Saarburgstraße","street":"Saarburgstraße","housenumber":null,"postcode":"86899",
               "city":"Landsberg am Lech","osm_tag":"highway=residential","target_street":"Saarburgstraße",
               "side_matters":false,"hint":"Hausnummer 37 nicht gefunden – Straße"}]"""
        )[0]
        assertEquals("Hausnummer 37 nicht gefunden – Straße", p.hint)
        assertEquals(false, p.sideMatters)
        assertEquals(Side.ANY, p.sideFor(Side.LEFT))
        // saved before these fields existed: no hint, the side from the kind
        val old = Json.place(org.json.JSONObject("""{"kind":"street","label":"X","lat":1.0,"lon":2.0,"name":"X","street":"X",
            "housenumber":null,"postcode":null,"city":null,"osm_tag":"highway=residential","target_street":"X"}"""))
        assertNull(old.hint)
        assertEquals(false, old.sideMatters)
        val address = old.copy(kind = PlaceKind.ADDRESS, sideMatters = true)
        assertEquals(Side.LEFT, address.sideFor(Side.LEFT))
    }

    @Test
    fun routeOk() {
        val r = Json.routeResult(
            """{"ok":true,"route":{"distance_m":56800.0,"duration_s":2520.0,
               "geometry":[{"lat":48.05,"lon":10.88},{"lat":48.10,"lon":11.54}],
               "steps":[{"kind":"arrive","modifier":null,"road":"Plinganserstraße","exit":null,
                 "location":{"lat":48.10,"lon":11.54},"at_m":56800.0,"distance_m":0.0,"bearing_before":10.0,
                 "bearing_after":10.0,"text":"Sie haben Ihr Ziel erreicht. Es befindet sich rechts."}],
               "arrive_side":"right","requested_side":"right","side_satisfied":true,"target_street_found":true,
               "limits":[[0.0,0],[456.9,60],[4056.1,255]],
               "names":[[0.0,"Saarburgstraße"],[3296.8,"→ A 96"],[3592.0,"A 96"]]}}"""
        )
        assertTrue(r is RouteResult.Ok)
        val route = (r as RouteResult.Ok).route
        assertEquals(Side.RIGHT, route.arriveSide)
        assertEquals(2, route.geometry.size)
        assertNull(route.steps[0].modifier)
        assertEquals(true, route.targetStreetFound)
        assertEquals(listOf(LimitChange(0.0, 0), LimitChange(456.9, 60), LimitChange(4056.1, 255)), route.limits)
        assertEquals(
            listOf(NameChange(0.0, "Saarburgstraße"), NameChange(3296.8, "→ A 96"), NameChange(3592.0, "A 96")),
            route.names,
        )
    }

    @Test
    fun stepWithLanes() {
        // as the router writes it: Brudermühlstraße, left onto Plinganserstraße (turn:lanes=left|left;through)
        val r = Json.routeResult(
            """{"ok":true,"route":{"distance_m":300.0,"duration_s":30.0,
               "geometry":[{"lat":48.11,"lon":11.53},{"lat":48.11,"lon":11.54}],
               "steps":[{"kind":"turn","modifier":"left","road":"Plinganserstraße (B 11)","exit":null,
                 "location":{"lat":48.11,"lon":11.54},"at_m":270.0,"distance_m":30.0,"bearing_before":269.0,
                 "bearing_after":176.0,"text":"Links abbiegen auf Plinganserstraße (B 11)",
                 "say":"links abbiegen auf die Plinganserstraße, B elf","say_short":"links abbiegen",
                 "lanes":[{"dirs":["left"],"ok":true,"use":"left"},{"dirs":["left","through"],"ok":true,"use":"left"},
                   {"dirs":["through"],"ok":false,"car":false}],"say_lanes":"beide Spuren"},
                 {"kind":"arrive","modifier":null,"road":"Plinganserstraße","exit":null,
                 "location":{"lat":48.11,"lon":11.54},"at_m":300.0,"distance_m":0.0,"bearing_before":176.0,
                 "bearing_after":176.0,"text":"Sie haben Ihr Ziel erreicht.","say":"","say_short":"","say_lanes":""}],
               "arrive_side":"right","requested_side":"right","side_satisfied":true,"target_street_found":null,
               "limits":[]}}"""
        )
        val steps = (r as RouteResult.Ok).route.steps
        assertEquals(
            listOf(Lane(listOf("left"), true, "left"), Lane(listOf("left", "through"), true, "left"), Lane(listOf("through"), false, null, car = false)),
            steps[0].lanes,
        )
        assertEquals("beide Spuren", steps[0].sayLanes)
        assertNull(steps[1].lanes)
        assertEquals("", steps[1].sayLanes)
        assertEquals(emptyList<NameChange>(), (r as RouteResult.Ok).route.names) // no "names": an older bridge
    }

    @Test
    fun stepWithSignposts() {
        // as the router writes it (format-7 map): the exit Landsberg-Ost; the arrival step has none of the fields
        val r = Json.routeResult(
            """{"ok":true,"route":{"distance_m":300.0,"duration_s":30.0,
               "geometry":[{"lat":48.11,"lon":11.53},{"lat":48.11,"lon":11.54}],
               "steps":[{"kind":"off_ramp","modifier":"slight_right","road":"→ St 2054","exit":null,
                 "location":{"lat":48.11,"lon":11.54},"at_m":270.0,"distance_m":30.0,"bearing_before":269.0,
                 "bearing_after":280.0,"text":"Ausfahrt 26 Landsberg-Ost nehmen",
                 "say":"Ausfahrt sechsundzwanzig, Landsberg-Ost","say_short":"Ausfahrt sechsundzwanzig","say_lanes":"",
                 "exit_ref":"26","junction":"Landsberg-Ost","destinations":["Landsberg am Lech-Ost","Flughafen","Kaufering"],"destination_refs":["B 17"],
                 "signs":[{"name":"Flughafen","symbol":"airport"},{"name":"Kaufering"}]},
                 {"kind":"arrive","modifier":null,"road":"Hauptplatz","exit":null,
                 "location":{"lat":48.11,"lon":11.54},"at_m":300.0,"distance_m":0.0,"bearing_before":176.0,
                 "bearing_after":176.0,"text":"Sie haben Ihr Ziel erreicht.","say":"","say_short":"","say_lanes":""}],
               "arrive_side":"right","requested_side":"right","side_satisfied":true,"target_street_found":null,
               "limits":[]}}"""
        )
        val steps = (r as RouteResult.Ok).route.steps
        assertEquals("26", steps[0].exitRef)
        assertEquals("Landsberg-Ost", steps[0].junction)
        assertEquals(listOf("Landsberg am Lech-Ost", "Flughafen", "Kaufering"), steps[0].destinations)
        assertEquals(listOf(Sign("Flughafen", "airport"), Sign("Kaufering")), steps[0].signs)
        assertEquals(listOf("B 17"), steps[0].destinationRefs)
        assertNull(steps[1].exitRef)
        assertNull(steps[1].junction)
        assertEquals(emptyList<String>(), steps[1].destinations)
        assertEquals(emptyList<String>(), steps[1].destinationRefs)
        assertEquals(emptyList<Sign>(), steps[1].signs)
    }

    @Test
    fun routeFailed() {
        val r = Json.routeResult("""{"ok":false,"error":"no_route","message":"no route found"}""")
        assertEquals(RouteResult.Failed("no_route", "no route found"), r)
    }

    @Test
    fun requestHasNullsNotStrings() {
        val j = RouteRequest(LatLon(1.0, 2.0), LatLon(3.0, 4.0), Side.LEFT, null, Optimize.DISTANCE).toJson()
        val o = org.json.JSONObject(j)
        assertTrue(o.isNull("target_street"))
        assertEquals("left", o.getString("side"))
        assertEquals(3.0, o.getJSONArray("to").getDouble(0), 0.0)
    }

    @Test
    fun germanFormats() {
        assertEquals("850 m", Format.distance(830.0))
        assertEquals("1,6 km", Format.distance(1600.0))
        assertEquals("57 km", Format.distance(56_800.0))
        assertEquals("42 Min", Format.duration(2520.0))
        assertEquals("1 Std 5 Min", Format.duration(3900.0))
    }
}
