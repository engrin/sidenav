package net.sidenav.app.ui

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Button
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import net.sidenav.app.TrafficUi
import net.sidenav.app.UiState
import net.sidenav.app.core.Format
import net.sidenav.app.core.Optimize
import net.sidenav.app.core.Region
import net.sidenav.app.core.RouteResult
import net.sidenav.app.core.Traffic
import java.time.Instant
import java.time.LocalTime
import java.time.ZoneId
import java.time.format.DateTimeFormatter

/** Routenübersicht: the route on the map, fastest or shortest, the arrival side, the steps. */
@Composable
fun RouteScreen(
    s: UiState,
    region: Region,
    mapDark: Boolean,
    traffic: TrafficUi,
    onOptimize: (Optimize) -> Unit,
    onStart: (simulate: Boolean) -> Unit,
    /** Stars the destination under this name (or renames it), with the side of this route. */
    onStar: (String) -> Unit,
    onUnstar: () -> Unit,
    onBack: () -> Unit,
) {
    BackHandler(onBack = onBack)
    val dest = s.destination ?: return
    val result = s.routes[s.optimize]
    var showSteps by remember { mutableStateOf(false) }
    var naming by remember { mutableStateOf(false) }
    val fav = s.saved.favourite(dest.point)
    Column(Modifier.fillMaxSize()) {
        Row(Modifier.padding(start = 16.dp, top = 12.dp, bottom = 12.dp), verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f)) {
                Text(dest.label.substringBefore(", "), fontSize = 22.sp, fontWeight = FontWeight.Bold)
                Text(listOfNotNull(fav?.name?.let { "★ $it" }, listOfNotNull(dest.postcode, dest.city).joinToString(" ")).joinToString(" · "), fontSize = 15.sp, color = C.muted)
                dest.hint?.let { Text(it, fontSize = 14.sp, color = C.text) }
                Text("Start: " + (s.start?.label?.substringBefore(", ") ?: "Mein Standort"), fontSize = 14.sp, color = C.muted)
            }
            Box(
                Modifier
                    .size(56.dp)
                    .clickable { naming = true }
                    .semantics { contentDescription = if (fav != null) "Favorit bearbeiten" else "Als Favorit speichern" },
                contentAlignment = Alignment.Center,
            ) { StarIcon(fav != null) }
        }
        if (naming) {
            FavouriteDialog(
                fav?.name ?: dest.label.substringBefore(", "),
                fav?.let { { onUnstar(); naming = false } },
                { onStar(it); naming = false },
            ) { naming = false }
        }
        Box(Modifier.weight(1f).fillMaxWidth()) {
            val route = (result as? RouteResult.Ok)?.route
            if (showSteps && route != null) {
                LazyColumn(Modifier.fillMaxSize().padding(horizontal = 16.dp)) {
                    items(route.steps) { st ->
                        Row(Modifier.fillMaxWidth().padding(vertical = 8.dp)) {
                            Text(st.text, Modifier.weight(1f), fontSize = 16.sp)
                            if (st.distanceM > 0) Text(Format.distance(st.distanceM), fontSize = 14.sp, color = C.muted)
                        }
                    }
                }
            } else {
                val jams = remember(route, traffic.events) {
                    route?.let { r -> Traffic.jamsShown(traffic.events, r.geometry, r.trafficS) }.orEmpty()
                }
                RouteMap(region, route, dest.point, mapDark, Modifier.fillMaxSize(), jams = jams)
            }
        }
        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
            ModeToggle(s, onOptimize)
            when (result) {
                is RouteResult.Ok -> {
                    val r = result.route
                    Text(
                        buildAnnotatedString {
                            append("Ankunft: Ziel ")
                            withStyle(SpanStyle(color = C.side, fontWeight = FontWeight.Bold)) { append(Format.side(r.arriveSide)) }
                            if (dest.targetStreet != null && r.targetStreetFound == true) append(", auf ${dest.targetStreet}")
                        },
                        fontSize = 16.sp,
                    )
                    if (!r.sideSatisfied) {
                        Text("Die gewünschte Seite ist nicht erreichbar (Einbahnstraße oder Wendeverbot).", fontSize = 14.sp, color = C.muted)
                    }
                    if (r.targetStreetFound == false) {
                        Text("${dest.targetStreet} wurde nicht gefunden; die Route endet an der nächsten Straße.", fontSize = 14.sp, color = C.muted)
                    }
                    if (traffic.enabled) TrafficLine(traffic, r.trafficS)
                    TextButton(onClick = { showSteps = !showSteps }) {
                        Text(if (showSteps) "Karte anzeigen" else "${r.steps.size} Schritte anzeigen", fontSize = 16.sp)
                    }
                }
                is RouteResult.Failed -> Text(Format.routeError(result.code), fontSize = 16.sp, color = C.error)
                null -> {}
            }
            val ok = result is RouteResult.Ok
            Row(horizontalArrangement = Arrangement.spacedBy(10.dp), verticalAlignment = Alignment.CenterVertically) {
                Button(
                    onClick = { onStart(false) }, enabled = ok,
                    modifier = Modifier.weight(1f).height(60.dp), shape = RoundedCornerShape(16.dp),
                ) { Text("Losfahren", fontSize = 18.sp, fontWeight = FontWeight.Bold) }
                // plays the route on the phone: to hear and see the guidance before driving
                TextButton(onClick = { onStart(true) }, enabled = ok) { Text("Simulieren", fontSize = 16.sp) }
            }
        }
    }
}

/** The traffic in the route's time and how old the data is, with the source; or that there is none. */
@Composable
private fun TrafficLine(t: TrafficUi, trafficS: Double) {
    val text = when {
        t.failed -> "Verkehrsmeldungen nicht abrufbar (offline?) – Route ohne Verkehrslage"
        t.fetchedAt == 0L -> return
        else -> {
            val at = Instant.ofEpochMilli(t.fetchedAt).atZone(ZoneId.systemDefault()).format(DateTimeFormatter.ofPattern("HH:mm"))
            (if (trafficS >= Traffic.SHOWN_S) "inkl. ${Format.duration(trafficS)} Stau" else "Kein Stau auf der Route gemeldet") + " · Stand $at"
        }
    }
    Column {
        Text(text, fontSize = 15.sp, color = if (trafficS >= Traffic.SHOWN_S && !t.failed) C.text else C.muted)
        Text(Traffic.CREDIT, fontSize = 12.sp, color = C.dim)
    }
}

@Composable
private fun ModeToggle(s: UiState, onOptimize: (Optimize) -> Unit) {
    val now = LocalTime.now()
    Row(Modifier.fillMaxWidth().selectableGroup(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        for ((o, label) in listOf(Optimize.TIME to "Schnellste", Optimize.DISTANCE to "Kürzeste")) {
            val on = o == s.optimize
            val detail = when (val r = s.routes[o]) {
                is RouteResult.Ok -> "${Format.duration(r.route.durationS)} · ${Format.distance(r.route.distanceM)} · ${Format.arrival(now, r.route.durationS)}"
                is RouteResult.Failed -> "keine Route"
                null -> "…"
            }
            Column(
                Modifier
                    .weight(1f)
                    .height(60.dp)
                    .background(if (on) C.routeDark else C.surface, RoundedCornerShape(12.dp))
                    .border(2.dp, if (on) C.route else C.border, RoundedCornerShape(12.dp))
                    .selectable(selected = on, role = Role.RadioButton) { onOptimize(o) },
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.Center,
            ) {
                Text(label, fontSize = 16.sp, fontWeight = FontWeight.Bold)
                Text(detail, fontSize = 13.sp, color = C.muted)
            }
        }
    }
}
