package net.sidenav.app.ui

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import net.sidenav.app.core.Traffic

/** Lizenzen: SideNav's own licence (AGPL-3.0-only), the map data credit, and every bundled library with its licence. */
@Composable
fun LicencesScreen(onBack: () -> Unit) {
    BackHandler(onBack = onBack)
    val context = LocalContext.current
    // assets/licenses is written by scripts/licenses.py; split into paragraphs so the list stays light
    val paragraphs by produceState(emptyList<String>()) {
        value = withContext(Dispatchers.IO) {
            listOf("third-party.txt", "agpl-3.0.txt").flatMap { f ->
                val text = context.assets.open("licenses/$f").bufferedReader().use { it.readText() }
                text.split(Regex("\n\\s*\n")).filter { it.isNotBlank() }
            }
        }
    }
    Column(Modifier.fillMaxSize()) {
        TextButton(onClick = onBack, modifier = Modifier.padding(4.dp)) { Text("‹ Zurück", fontSize = 16.sp) }
        LazyColumn(Modifier.fillMaxSize().padding(horizontal = 16.dp)) {
            item {
                Text("Lizenzen", fontSize = 26.sp, fontWeight = FontWeight.Bold)
                Text(
                    "SideNav ist freie Software unter der GNU Affero General Public License, Version 3 " +
                        "(AGPL-3.0-only); der vollständige Text steht am Ende. engrin ist Bevollmächtigter nach " +
                        "Abschnitt 14 der Lizenz und kann spätere Versionen der AGPL für SideNav öffentlich annehmen. " +
                        "SideNav wird ohne jede Gewährleistung bereitgestellt.\n\n" +
                        "Quellcode: https://github.com/engrin/sidenav",
                    Modifier.padding(vertical = 12.dp),
                    fontSize = 15.sp,
                )
                Text("Karten-, Routen- und Suchdaten", fontSize = 18.sp, fontWeight = FontWeight.Bold)
                Text(
                    "© OpenStreetMap-Mitwirkende, verfügbar unter der Open Database License (ODbL), " +
                        "openstreetmap.org/copyright. Die Regionsdateien sind abgeleitete Datenbanken unter der ODbL.",
                    Modifier.padding(vertical = 12.dp),
                    fontSize = 15.sp,
                )
                Text("Verkehrsmeldungen", fontSize = 18.sp, fontWeight = FontWeight.Bold)
                Text(
                    "${Traffic.CREDIT}. Abgerufen von verkehr.autobahn.de, solange „Verkehrsmeldungen (online)“ " +
                        "eingeschaltet ist. Für diese Daten ist keine Lizenz veröffentlicht; SideNav zeigt sie nur in " +
                        "der App an und gibt sie nicht weiter.",
                    Modifier.padding(vertical = 12.dp),
                    fontSize = 15.sp,
                )
                Text("Verwendete Bibliotheken", fontSize = 18.sp, fontWeight = FontWeight.Bold)
            }
            items(paragraphs) { p ->
                Text(p, Modifier.padding(vertical = 6.dp), fontSize = 12.sp, fontFamily = FontFamily.Monospace, color = C.muted)
            }
        }
    }
}
