package net.sidenav.app.ui

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import net.sidenav.app.CorrectionsUi
import net.sidenav.app.TrafficUi
import net.sidenav.app.core.Traffic
import net.sidenav.app.core.CorrectionsCheck
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale

private val kindName = mapOf(
    "stop" to "Stoppschild",
    "give_way" to "Vorfahrt achten",
    "signals" to "Ampel",
    "none" to "Kein Schild",
    "delay" to "Wartezeit",
    "avoid" to "Gesperrt",
)

private const val EXAMPLE = """[[correction]]
kind    = "stop"
at      = [48.05375, 10.87182]
heading = 180
note    = "Stoppschild, fehlt in OSM""""

/** Korrekturen: the user's fixes to the map data, loaded from a web address or edited on the phone. */
@Composable
fun CorrectionsScreen(
    c: CorrectionsUi,
    onOpen: () -> Unit,
    onUrl: (String) -> Unit,
    onLoad: () -> Unit,
    onEdit: (String) -> Unit,
    onAdd: () -> Unit,
    onSave: () -> Unit,
    onDiscard: () -> Unit,
    onEnable: (Boolean) -> Unit,
    onDelete: () -> Unit,
    traffic: TrafficUi,
    onTraffic: (Boolean) -> Unit,
    onBack: () -> Unit,
) {
    LaunchedEffect(Unit) { onOpen() }
    val dirty = c.text != c.saved
    var confirmLeave by remember { mutableStateOf(false) }
    var confirmDelete by remember { mutableStateOf(false) }
    if (confirmDelete) {
        AlertDialog(
            onDismissRequest = { confirmDelete = false },
            title = { Text("Alle Korrekturen löschen?") },
            text = { Text("Die Datei auf dem Telefon wird gelöscht. Sie lässt sich aus dem Internet neu laden.") },
            confirmButton = { TextButton(onClick = { confirmDelete = false; onDelete() }) { Text("Löschen") } },
            dismissButton = { TextButton(onClick = { confirmDelete = false }) { Text("Abbrechen") } },
        )
    }
    BackHandler { if (dirty) confirmLeave = true else onBack() }
    if (confirmLeave) {
        AlertDialog(
            onDismissRequest = { confirmLeave = false },
            title = { Text("Änderungen verwerfen?") },
            text = { Text("Die Korrekturen wurden noch nicht gespeichert.") },
            confirmButton = { TextButton(onClick = { confirmLeave = false; onDiscard(); onBack() }) { Text("Verwerfen") } },
            dismissButton = { TextButton(onClick = { confirmLeave = false }) { Text("Weiter bearbeiten") } },
        )
    }
    Column(Modifier.fillMaxSize().imePadding()) {
        TextButton(onClick = { if (dirty) confirmLeave = true else onBack() }, modifier = Modifier.padding(4.dp)) {
            Text("‹ Zurück", fontSize = 16.sp)
        }
        Column(
            Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = 16.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Text("Korrekturen", fontSize = 26.sp, fontWeight = FontWeight.Bold)
            Text(
                "Eigenes Wissen, das der Karte fehlt: Stoppschilder, Vorfahrt achten, Ampeln, Wartezeiten und " +
                    "gesperrte Straßen. Gilt für jede Route und bleibt bei neuen Karten erhalten.",
                fontSize = 15.sp, color = C.muted,
            )
            c.message?.let { Text(it, fontSize = 15.sp, color = if (c.failed) C.error else C.route) }

            Column(Modifier.fillMaxWidth().background(C.surface, RoundedCornerShape(14.dp)).padding(horizontal = 16.dp, vertical = 4.dp)) {
                Row(Modifier.fillMaxWidth().height(60.dp), verticalAlignment = Alignment.CenterVertically) {
                    Text("Korrekturen verwenden", Modifier.weight(1f), fontSize = 18.sp, fontWeight = FontWeight.Bold)
                    SideSwitch(checked = c.enabled, onCheckedChange = onEnable, enabled = !c.busy)
                }
                if (!c.enabled) {
                    Text(
                        "Ausgeschaltet: Routen nutzen nur die Karte. Die Datei bleibt erhalten.",
                        Modifier.padding(bottom = 12.dp), fontSize = 14.sp, color = C.muted,
                    )
                }
            }

            // live traffic: like the corrections an input to every route, but fetched anew, never stored
            Column(Modifier.fillMaxWidth().background(C.surface, RoundedCornerShape(14.dp)).padding(horizontal = 16.dp, vertical = 4.dp)) {
                Row(Modifier.fillMaxWidth().heightIn(min = 60.dp).padding(vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                    Column(Modifier.weight(1f).padding(end = 12.dp)) {
                        Text("Verkehrsmeldungen (online)", fontSize = 18.sp, fontWeight = FontWeight.Bold)
                        Text(
                            "Staus und Sperrungen auf den Autobahnen der Region: abgerufen bei jeder Route und während " +
                                "der Fahrt alle 5 Minuten. Ohne Internet wird wie bisher geroutet.",
                            fontSize = 14.sp, color = C.muted,
                        )
                    }
                    SideSwitch(checked = traffic.enabled, onCheckedChange = onTraffic)
                }
                Text(
                    (if (traffic.fetchedAt > 0) "Stand: ${time(traffic.fetchedAt)}. " else "") + Traffic.CREDIT,
                    Modifier.padding(bottom = 12.dp), fontSize = 14.sp, color = C.muted,
                )
            }

            Section("Aus dem Internet laden") {
                OutlinedTextField(
                    value = c.url,
                    onValueChange = onUrl,
                    modifier = Modifier.fillMaxWidth(),
                    singleLine = true,
                    placeholder = { Text("https://…/corrections.toml") },
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri),
                )
                Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    Button(onClick = onLoad, enabled = c.url.isNotBlank() && !c.busy) {
                        Text(if (c.loadedAt > 0 && c.url.isNotBlank()) "Neu laden" else "Laden", fontSize = 16.sp)
                    }
                }
                Text(
                    (if (c.loadedAt > 0) "Zuletzt geladen: ${time(c.loadedAt)}. " else "") +
                        "Ersetzt die Datei auf dem Telefon. GitHub-Dateiseiten werden als Rohdatei geladen.",
                    fontSize = 14.sp, color = C.muted,
                )
            }

            Section("Auf dem Telefon bearbeiten") {
                OutlinedTextField(
                    value = c.text,
                    onValueChange = onEdit,
                    modifier = Modifier.fillMaxWidth(),
                    minLines = 8,
                    textStyle = TextStyle(fontFamily = FontFamily.Monospace, fontSize = 14.sp),
                    placeholder = { Text(EXAMPLE, fontFamily = FontFamily.Monospace, fontSize = 14.sp) },
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Ascii, autoCorrectEnabled = false),
                )
                CheckLine(c.check, c.text.isBlank())
                Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    Button(onClick = onSave, enabled = dirty && !c.busy && c.check?.error == null) {
                        Text("Speichern", fontSize = 16.sp)
                    }
                    OutlinedButton(onClick = onAdd, enabled = !c.busy) { Text("+ Eintrag", fontSize = 16.sp) }
                    if (dirty) TextButton(onClick = onDiscard) { Text("Verwerfen", fontSize = 16.sp) }
                }
                if (c.saved.isNotBlank()) {
                    TextButton(onClick = { confirmDelete = true }, enabled = !c.busy) {
                        Text("Alle löschen", fontSize = 16.sp, color = C.error)
                    }
                }
                Text(
                    "„+ Eintrag“ fügt ein Stoppschild am Start bzw. an Ihrer Position ein.\n" +
                        "kind: stop, give_way, signals, none, delay (mit seconds = …), avoid\n" +
                        "at: [Breite, Länge] der Haltelinie\n" +
                        "heading: Fahrtrichtung in Grad (0 = Nord, 90 = Ost, 180 = Süd, 270 = West)",
                    fontSize = 14.sp, color = C.muted,
                )
            }
            Text(
                "Tipp: Fehlt ein Schild in OpenStreetMap, tragen Sie es dort ein. Dann kommt es mit der nächsten " +
                    "Karte für alle.",
                Modifier.padding(bottom = 24.dp), fontSize = 14.sp, color = C.muted,
            )
        }
    }
}

@Composable
private fun Section(title: String, content: @Composable () -> Unit) {
    Column(
        Modifier.fillMaxWidth().background(C.surface, RoundedCornerShape(14.dp)).padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Text(title, fontSize = 18.sp, fontWeight = FontWeight.Bold)
        content()
    }
}

/** Whether the text parses, and which entries lie on no road. */
@Composable
private fun CheckLine(check: CorrectionsCheck?, blank: Boolean) {
    val (text, color) = when {
        blank -> "Keine Korrekturen" to C.muted
        check == null -> "" to C.muted
        check.error != null -> "Fehler: ${check.error}" to C.error
        check.unmatched.isEmpty() -> "✓ ${count(check.count)}, alle liegen auf einer Straße" to C.route
        else -> "${count(check.count)}, davon ${check.unmatched.size} auf keiner Straße (werden ignoriert):\n" +
            check.unmatched.joinToString("\n") { u ->
                "Nr. ${u.index}: ${kindName[u.kind] ?: u.kind}" + (u.note?.takeIf { it.isNotBlank() }?.let { " – $it" } ?: "")
            } to C.side
    }
    if (text.isNotEmpty()) Text(text, fontSize = 15.sp, color = color)
}

private fun count(n: Int) = if (n == 1) "1 Korrektur" else "$n Korrekturen"

private fun time(ms: Long) = SimpleDateFormat("dd.MM.yyyy HH:mm", Locale.GERMANY).format(Date(ms))
