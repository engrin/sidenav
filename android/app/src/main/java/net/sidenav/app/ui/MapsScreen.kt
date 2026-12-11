package net.sidenav.app.ui

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.OutlinedButton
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
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import net.sidenav.app.MapsUi
import net.sidenav.app.core.MapRegion
import net.sidenav.app.mb

/** Karten: the regions to download, with their state on the phone. */
@Composable
fun MapsScreen(
    m: MapsUi,
    onRefresh: () -> Unit,
    onDownload: (MapRegion) -> Unit,
    onCancel: () -> Unit,
    onDelete: (String) -> Unit,
    onBack: () -> Unit,
) {
    BackHandler(onBack = onBack)
    LaunchedEffect(Unit) { onRefresh() }
    Column(Modifier.fillMaxSize()) {
        TextButton(onClick = onBack, modifier = Modifier.padding(4.dp)) { Text("‹ Zurück", fontSize = 16.sp) }
        LazyColumn(
            Modifier.fillMaxSize().padding(horizontal = 16.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            item {
                Text("Karten", fontSize = 26.sp, fontWeight = FontWeight.Bold)
                Text(
                    "Eine Region enthält Routen, Suche und Karte. Der Download läuft auch weiter, wenn die App " +
                        "geschlossen ist.",
                    fontSize = 15.sp, color = C.muted,
                )
            }
            m.error?.let { e -> item { Text(e, fontSize = 15.sp, color = C.error) } }
            when {
                m.catalog == null && m.loading -> item { Text("Kartenliste wird geladen …", fontSize = 16.sp, color = C.muted) }
                m.catalog == null -> item { OutlinedButton(onClick = onRefresh) { Text("Erneut versuchen", fontSize = 16.sp) } }
                m.catalog.isEmpty() -> item { Text("Noch keine Karten verfügbar.", fontSize = 16.sp, color = C.muted) }
                else -> items(m.catalog, key = { it.id }) { r -> RegionCard(r, m, onDownload, onCancel, onDelete) }
            }
            item {
                Text(
                    "Kartendaten © OpenStreetMap-Mitwirkende, Open Database License (ODbL).",
                    Modifier.padding(vertical = 12.dp), fontSize = 13.sp, color = C.muted,
                )
            }
        }
    }
}

@Composable
private fun RegionCard(
    r: MapRegion,
    m: MapsUi,
    onDownload: (MapRegion) -> Unit,
    onCancel: () -> Unit,
    onDelete: (String) -> Unit,
) {
    val have = m.installed[r.id]
    val manual = r.id in m.manual
    val progress = m.progress?.takeIf { it.regionId == r.id }
    var confirmDelete by remember { mutableStateOf(false) }
    if (confirmDelete) {
        AlertDialog(
            onDismissRequest = { confirmDelete = false },
            title = { Text("${r.name} löschen?") },
            text = { Text("Routen, Suche und Karte dieser Region werden vom Telefon entfernt.") },
            confirmButton = { TextButton(onClick = { confirmDelete = false; onDelete(r.id) }) { Text("Löschen") } },
            dismissButton = { TextButton(onClick = { confirmDelete = false }) { Text("Abbrechen") } },
        )
    }
    Column(
        Modifier.fillMaxWidth().background(C.surface, RoundedCornerShape(14.dp)).padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(r.name, Modifier.weight(1f), fontSize = 19.sp, fontWeight = FontWeight.Bold)
            Text(mb(r.size), fontSize = 15.sp, color = C.muted)
        }
        Text(
            when {
                have != null && have.date == r.date -> "Installiert, Stand ${date(have.date)}"
                have != null -> "Installiert: Stand ${date(have.date)} · neu: Stand ${date(r.date)}"
                manual -> "Von Hand kopiert (Stand unbekannt) · verfügbar: Stand ${date(r.date)}"
                else -> "Stand ${date(r.date)}"
            },
            fontSize = 15.sp, color = C.muted,
        )
        when {
            progress != null || (m.installing && m.progress?.regionId == r.id) -> {
                val p = progress
                val f = if (p == null || p.total == 0L) 0f else (p.done.toFloat() / p.total).coerceIn(0f, 1f)
                LinearProgressIndicator(progress = { f }, modifier = Modifier.fillMaxWidth().height(6.dp))
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text(
                        if (m.installing) "Wird geprüft und installiert …" else "${mb(p?.done ?: 0)} von ${mb(r.size)}",
                        Modifier.weight(1f), fontSize = 15.sp,
                    )
                    if (!m.installing) TextButton(onClick = onCancel) { Text("Abbrechen", fontSize = 15.sp) }
                }
            }
            m.progress != null -> Text("Ein anderer Download läuft.", fontSize = 14.sp, color = C.muted)
            else -> Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                if (have == null || have.date != r.date) {
                    Button(onClick = { onDownload(r) }, modifier = Modifier.height(48.dp)) {
                        Text(if (have != null || manual) "Aktualisieren" else "Herunterladen", fontSize = 16.sp)
                    }
                }
                if (have != null || manual) {
                    OutlinedButton(onClick = { confirmDelete = true }, modifier = Modifier.height(48.dp)) {
                        Text("Löschen", fontSize = 16.sp)
                    }
                }
            }
        }
    }
}

/** 2026-12-10 → 10.12.2026 */
private fun date(iso: String): String = iso.split("-").reversed().joinToString(".")
