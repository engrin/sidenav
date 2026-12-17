package net.sidenav.app.ui

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import net.sidenav.app.TrafficUi
import net.sidenav.app.core.Traffic
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale

/** Verkehr: live traffic ("Verkehrsmeldungen (online)") on or off, how old the data is and how many reports are used. */
@Composable
fun TrafficScreen(t: TrafficUi, onToggle: (Boolean) -> Unit, onBack: () -> Unit) {
    BackHandler(onBack = onBack)
    Column(Modifier.fillMaxSize()) {
        TextButton(onClick = onBack, modifier = Modifier.padding(4.dp)) { Text("‹ Zurück", fontSize = 16.sp) }
        Column(Modifier.padding(horizontal = 16.dp), verticalArrangement = Arrangement.spacedBy(14.dp)) {
            Text("Verkehr", fontSize = 26.sp, fontWeight = FontWeight.Bold)
            Column(Modifier.fillMaxWidth().background(C.surface, RoundedCornerShape(16.dp)).padding(horizontal = 14.dp, vertical = 4.dp)) {
                Row(Modifier.fillMaxWidth().heightIn(min = 60.dp).padding(vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                    Column(Modifier.weight(1f).padding(end = 12.dp)) {
                        Text("Verkehrsmeldungen (online)", fontSize = 17.sp, fontWeight = FontWeight.SemiBold)
                        Text(
                            "Staus und Sperrungen auf den Autobahnen der Region, abgerufen bei jeder Route und während " +
                                "der Fahrt alle 5 Minuten. Ohne Internet wird wie bisher geroutet.",
                            fontSize = 14.sp, color = C.muted,
                        )
                    }
                    SideSwitch(checked = t.enabled, onCheckedChange = onToggle)
                }
                Info("Stand", stand(t), t.enabled, error = t.enabled && t.failed)
                Info("Meldungen für die Region", if (t.enabled && t.fetchedAt > 0) reports(t) else "–", t.enabled)
            }
            Text(Traffic.CREDIT, fontSize = 14.sp, color = C.muted)
            if (!t.enabled) Text("Ausgeschaltet: Routen werden ohne Verkehrslage berechnet.", fontSize = 14.sp, color = C.muted)
        }
    }
}

@Composable
private fun Info(label: String, value: String, on: Boolean, error: Boolean = false) {
    Column(Modifier.fillMaxWidth().padding(vertical = 10.dp)) {
        Text(label, fontSize = 17.sp, fontWeight = FontWeight.SemiBold, color = if (on) C.text else C.dim)
        Text(value, fontSize = 15.sp, color = if (error) C.error else if (on) C.muted else C.dim)
    }
}

private fun stand(t: TrafficUi) = when {
    !t.enabled -> "–"
    t.failed -> "Nicht abrufbar (offline?)"
    t.fetchedAt == 0L -> "Noch nicht abgerufen: bei der nächsten Route"
    else -> SimpleDateFormat("dd.MM.yyyy HH:mm", Locale.GERMANY).format(Date(t.fetchedAt))
}

/** "3 in Verwendung (2 Staus, 1 Sperrung)": the jams and closures on the region's roads. */
private fun reports(t: TrafficUi): String {
    val jams = t.events.count { it.jam }
    val closures = t.events.size - jams
    if (t.events.isEmpty()) return "Keine Staus oder Sperrungen gemeldet"
    val parts = listOfNotNull(
        jams.takeIf { it > 0 }?.let { if (it == 1) "1 Stau" else "$it Staus" },
        closures.takeIf { it > 0 }?.let { if (it == 1) "1 Sperrung" else "$it Sperrungen" },
    )
    return "${t.events.size} in Verwendung (${parts.joinToString(", ")})"
}
