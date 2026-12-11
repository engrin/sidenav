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
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Button
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.OutlinedTextField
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
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import net.sidenav.app.UiState
import net.sidenav.app.core.Format
import net.sidenav.app.core.Place
import net.sidenav.app.core.Side

private val sideHint = mapOf(
    Side.RIGHT to "Sie kommen so an, dass das Ziel rechts liegt: aussteigen auf der Gehwegseite, ohne Gegenverkehr zu kreuzen.",
    Side.LEFT to "Das Ziel liegt links. Die Route fährt dafür eventuell eine Schleife um den Block.",
    Side.ANY to "Kürzeste Ankunft. Die Ansage sagt trotzdem, auf welcher Seite das Ziel liegt.",
)

/** Zielsuche: type, pick a result, pick the side, compute. */
@Composable
fun SearchScreen(
    s: UiState,
    onQuery: (String) -> Unit,
    onChoose: (Place) -> Unit,
    onSide: (Side) -> Unit,
    onPlan: () -> Unit,
    onEditStart: (Boolean) -> Unit,
    onUseGps: () -> Unit,
    /** Opens "maps", "corrections", "voice" or "licences". */
    onOpen: (String) -> Unit,
) {
    Column(Modifier.fillMaxSize().padding(16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text("Wohin?", Modifier.weight(1f), fontSize = 28.sp, fontWeight = FontWeight.Bold)
            Box {
                var menu by remember { mutableStateOf(false) }
                TextButton(onClick = { menu = true }) { Text("Menü ▾", fontSize = 15.sp, color = C.muted) }
                DropdownMenu(expanded = menu, onDismissRequest = { menu = false }) {
                    listOf("maps" to "Karten", "corrections" to "Korrekturen", "voice" to "Sprachausgabe", "licences" to "Lizenzen").forEach { (id, label) ->
                        DropdownMenuItem(text = { Text(label, fontSize = 17.sp) }, onClick = { menu = false; onOpen(id) })
                    }
                }
            }
        }
        BackHandler(enabled = s.editingStart) { onEditStart(false) }
        if (s.editingStart) {
            // picking the start: own search, the GPS position first
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text("Start wählen", Modifier.weight(1f), fontSize = 17.sp, fontWeight = FontWeight.SemiBold)
                TextButton(onClick = { onEditStart(false) }) { Text("Abbrechen", fontSize = 15.sp) }
            }
            OutlinedTextField(
                value = s.startQuery,
                onValueChange = onQuery,
                placeholder = { Text("Start: Adresse oder Ort") },
                singleLine = true,
                modifier = Modifier.fillMaxWidth(),
            )
            LazyColumn(Modifier.weight(1f)) {
                item {
                    Row(
                        Modifier.fillMaxWidth().heightIn(min = 56.dp).clickable(onClick = onUseGps).padding(horizontal = 12.dp, vertical = 8.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Column {
                            Text("◎ Mein Standort (GPS)", fontSize = 17.sp, fontWeight = FontWeight.SemiBold, color = C.route)
                            if (s.position == null) Text("Noch kein GPS-Signal", fontSize = 14.sp, color = C.muted)
                        }
                    }
                }
                items(s.results) { p -> ResultRow(p, s, onChoose) }
            }
            return@Column
        }
        Row(
            Modifier.fillMaxWidth().background(C.surface, RoundedCornerShape(12.dp)).padding(start = 12.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Column(Modifier.weight(1f).padding(vertical = 8.dp)) {
                Text("Start", fontSize = 13.sp, color = C.muted)
                Text(
                    s.start?.label?.substringBefore(", ")
                        ?: if (s.position != null) "Mein Standort (GPS)" else "Mein Standort (GPS) · kein Signal",
                    fontSize = 16.sp, maxLines = 1, overflow = TextOverflow.Ellipsis,
                )
            }
            TextButton(onClick = { onEditStart(true) }) { Text("Ändern", fontSize = 15.sp) }
        }
        OutlinedTextField(
            value = s.query,
            onValueChange = onQuery,
            placeholder = { Text("Ziel: Adresse oder Ort") },
            singleLine = true,
            modifier = Modifier.fillMaxWidth(),
        )
        LazyColumn(Modifier.weight(1f)) {
            items(s.results) { p -> ResultRow(p, s, onChoose) }
        }
        s.destination?.let { d ->
            Text("Ziel auf welcher Straßenseite?", fontSize = 15.sp, color = C.muted)
            SidePicker(s.side, onSide)
            Text(sideHint.getValue(s.side), fontSize = 14.sp, color = C.muted)
            if (d.targetStreet == null) {
                Text("Für einen Ort gibt es keine Straße: die Route endet an der nächsten Straße.", fontSize = 14.sp, color = C.muted)
            }
        }
        val haveStart = s.start != null || s.position != null
        Button(
            onClick = onPlan,
            enabled = s.destination != null && haveStart && !s.routing,
            modifier = Modifier.fillMaxWidth().height(60.dp),
            shape = RoundedCornerShape(16.dp),
        ) {
            Text(
                when {
                    s.routing -> "Route wird berechnet …"
                    s.destination != null && !haveStart -> "Warte auf GPS … oder Start wählen"
                    else -> "Route berechnen"
                },
                fontSize = 18.sp,
                fontWeight = FontWeight.Bold,
            )
        }
    }
}

@Composable
private fun ResultRow(p: Place, s: UiState, onChoose: (Place) -> Unit) {
    val chosen = p == (if (s.editingStart) s.start else s.destination)
    Row(
        Modifier
            .fillMaxWidth()
            .heightIn(min = 56.dp)
            .background(if (chosen) C.routeDark else C.bg, RoundedCornerShape(12.dp))
            .clickable { onChoose(p) }
            .padding(horizontal = 12.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f)) {
            Text(p.label.substringBefore(", "), fontSize = 17.sp, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis)
            val town = listOfNotNull(p.postcode, p.city).joinToString(" ")
            Text(listOf(town, Format.kind(p)).filter { it.isNotEmpty() }.joinToString(" · "), fontSize = 14.sp, color = C.muted, maxLines = 1)
        }
        s.position?.let { Text(Format.distance(Format.metres(it, p.point)), fontSize = 14.sp, color = C.muted) }
    }
}

@Composable
fun SidePicker(side: Side, onSide: (Side) -> Unit) {
    Row(Modifier.fillMaxWidth().selectableGroup(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        for ((value, glyph, label) in listOf(Triple(Side.LEFT, "◀ L", "Links"), Triple(Side.ANY, "◆", "Egal"), Triple(Side.RIGHT, "R ▶", "Rechts"))) {
            val on = value == side
            Column(
                Modifier
                    .weight(1f)
                    .height(64.dp)
                    .background(if (on) C.side else C.raised, RoundedCornerShape(12.dp))
                    .then(if (on) Modifier else Modifier.border(1.dp, C.border, RoundedCornerShape(12.dp)))
                    .selectable(selected = on, role = Role.RadioButton) { onSide(value) },
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.Center,
            ) {
                val fg = if (on) C.onSide else C.text
                Text(glyph, color = fg, fontSize = 15.sp, fontWeight = FontWeight.Bold)
                Text(label, color = fg, fontSize = 16.sp, fontWeight = FontWeight.SemiBold)
            }
        }
    }
}

/** No region on the phone yet: download one, or copy the files by hand. */
@Composable
fun MissingDataScreen(dir: String, onMaps: () -> Unit, onRetry: () -> Unit) {
    Column(Modifier.fillMaxSize().padding(16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
        Text("Keine Karte installiert", fontSize = 26.sp, fontWeight = FontWeight.Bold)
        Text("Laden Sie eine Region herunter: sie enthält Routen, Suche und Karte.", fontSize = 16.sp)
        Button(onClick = onMaps, modifier = Modifier.fillMaxWidth().height(60.dp), shape = RoundedCornerShape(16.dp)) {
            Text("Karte herunterladen", fontSize = 18.sp, fontWeight = FontWeight.Bold)
        }
        Text("Oder die Dateien von Hand (USB oder adb) in diesen Ordner kopieren:", fontSize = 15.sp, color = C.muted)
        Text(dir, fontSize = 14.sp, color = C.route)
        Text("<region>.snr, .idx, .pmtiles · corrections.toml (optional)", fontSize = 14.sp, color = C.muted)
        TextButton(onClick = onRetry) { Text("Erneut suchen", fontSize = 16.sp) }
    }
}

@Composable
fun MessageScreen(title: String, text: String) {
    Column(Modifier.fillMaxSize().padding(16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
        Text(title, fontSize = 26.sp, fontWeight = FontWeight.Bold)
        Text(text, fontSize = 16.sp, color = C.muted)
    }
}
