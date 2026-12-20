package net.sidenav.app.core

import org.junit.Assert.assertEquals
import org.junit.Test

class StreetNameTest {
    // Marienplatz → Plinganserstraße: the steps only know Rindermarkt and Plinganserstraße
    private val names = listOf(
        NameChange(0.0, ""), NameChange(73.5, "Rindermarkt"), NameChange(177.6, "Oberanger"),
        NameChange(758.1, "Lindwurmstraße"), NameChange(3103.0, "Plinganserstraße"),
    )

    @Test
    fun nameAtThePosition() {
        assertEquals("", StreetName.at(names, 10.0, "x"))
        assertEquals("Rindermarkt", StreetName.at(names, 100.0, "x"))
        assertEquals("Oberanger", StreetName.at(names, 177.6, "x"))
        assertEquals("Lindwurmstraße", StreetName.at(names, 2000.0, "Rindermarkt"))
        assertEquals("Plinganserstraße", StreetName.at(names, 9e9, "x"))
    }

    @Test
    fun withoutNamesTheLastManoeuvre() {
        assertEquals("Rindermarkt", StreetName.at(emptyList(), 2000.0, "Rindermarkt"))
    }
}
