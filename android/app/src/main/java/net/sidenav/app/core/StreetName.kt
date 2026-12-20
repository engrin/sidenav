package net.sidenav.app.core

/** From [fromM] metres along the route on, the street is [name] ("" = unnamed). From the router's `names`. */
data class NameChange(val fromM: Double, val name: String)

/** The street for the pill on the driving screen. Plain Kotlin, no Android: the unit tests drive it. */
object StreetName {
    /**
     * The street at [along] metres: from the route's [names] (name changes included, which are no steps), or, for
     * a route without them, the road of the last manoeuvre passed ([fallback]).
     */
    fun at(names: List<NameChange>, along: Double, fallback: String): String =
        if (names.isEmpty()) fallback else names.lastOrNull { it.fromM <= along }?.name ?: names.first().name
}
