package net.sidenav.app.ui

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Fill
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import net.sidenav.app.UiState
import net.sidenav.app.core.Format
import net.sidenav.app.core.LatLon
import net.sidenav.app.core.MapMode
import net.sidenav.app.core.Place
import net.sidenav.app.core.Saved
import net.sidenav.app.core.Side
import kotlin.math.cos
import kotlin.math.sin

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
    /** A favourite or recent destination tapped. */
    onGoTo: (Saved) -> Unit,
    onStar: (Place, Side, String) -> Unit,
    onUnstar: (LatLon) -> Unit,
    onForget: (LatLon) -> Unit,
    mapMode: MapMode,
    onMapMode: (MapMode) -> Unit,
    /** Opens "maps", "corrections", "voice" or "licences". */
    onOpen: (String) -> Unit,
) {
    Column(Modifier.fillMaxSize().padding(16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text("Wohin?", Modifier.weight(1f), fontSize = 28.sp, fontWeight = FontWeight.Bold)
            Box {
                var menu by remember { mutableStateOf(false) }
                var look by remember { mutableStateOf(false) }
                TextButton(onClick = { menu = true }) { Text("Menü ▾", fontSize = 15.sp, color = C.muted) }
                DropdownMenu(expanded = menu, onDismissRequest = { menu = false }) {
                    listOf("maps" to "Karten", "corrections" to "Korrekturen", "traffic" to "Verkehr", "voice" to "Sprachausgabe", "licences" to "Lizenzen").forEach { (id, label) ->
                        DropdownMenuItem(text = { Text(label, fontSize = 17.sp) }, onClick = { menu = false; onOpen(id) })
                    }
                    DropdownMenuItem(text = { Text("Kartenansicht: ${mapMode.label}", fontSize = 17.sp) }, onClick = { menu = false; look = true })
                }
                if (look) MapModeDialog(mapMode, { onMapMode(it); look = false }) { look = false }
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
            if (s.query.isBlank()) {
                // nothing typed: favourites, then the recent destinations
                val sections = listOf("Favoriten" to s.saved.favourites, "Zuletzt" to s.saved.recents).filter { it.second.isNotEmpty() }
                for ((title, list) in sections) {
                    item { SectionTitle(title) }
                    items(list) { e -> SavedRow(e, title == "Favoriten", s, onGoTo, onStar, onUnstar, onForget) }
                }
            }
            items(s.results) { p -> ResultRow(p, s, onChoose) }
        }
        s.destination?.let { d ->
            if (d.sideMatters) {
                Text("Ziel auf welcher Straßenseite?", fontSize = 15.sp, color = C.muted)
                SidePicker(s.side, onSide)
                Text(sideHint.getValue(s.side), fontSize = 14.sp, color = C.muted)
                if (d.targetStreet == null) {
                    Text("Für einen Ort gibt es keine Straße: die Route endet an der nächsten Straße.", fontSize = 14.sp, color = C.muted)
                }
            } else {
                // the point lies on the street or is a town's centre: no side to pick
                Text(
                    if (d.targetStreet == null) "Für einen Ort gibt es keine Straße: die Route endet an der nächsten Straße, Seite egal."
                    else "Nur die Straße ist bekannt, kein Haus: Ankunft auf beliebiger Seite.",
                    fontSize = 14.sp, color = C.muted,
                )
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
            p.hint?.let { Text(it, fontSize = 14.sp, color = C.text, maxLines = 2) }
        }
        s.position?.let { Text(Format.distance(Format.metres(it, p.point)), fontSize = 14.sp, color = C.muted) }
    }
}

@Composable
private fun SectionTitle(text: String) {
    Text(
        text.uppercase(), Modifier.padding(top = 12.dp, bottom = 4.dp),
        fontSize = 14.sp, fontWeight = FontWeight.SemiBold, letterSpacing = 0.84.sp, color = C.dim,
    )
}

/** A favourite or recent destination: tap to route there, long press or ⋮ for star, rename, remove. */
@Composable
private fun SavedRow(
    e: Saved,
    favourite: Boolean,
    s: UiState,
    onGoTo: (Saved) -> Unit,
    onStar: (Place, Side, String) -> Unit,
    onUnstar: (LatLon) -> Unit,
    onForget: (LatLon) -> Unit,
) {
    var menu by remember { mutableStateOf(false) }
    var naming by remember { mutableStateOf(false) }
    val p = e.place
    val off = p.point in s.offMap
    val street = p.label.substringBefore(", ")
    Row(
        Modifier
            .fillMaxWidth()
            .heightIn(min = 56.dp)
            .background(if (p == s.destination) C.routeDark else C.bg, RoundedCornerShape(12.dp))
            .combinedClickable(onLongClick = { menu = true }) { if (!off) onGoTo(e) else menu = true }
            .padding(start = 12.dp, top = 6.dp, bottom = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        if (favourite) StarIcon(true, Modifier.size(20.dp), if (off) C.dim else C.route) else ClockIcon(Modifier.size(20.dp))
        Column(Modifier.weight(1f)) {
            Text(
                e.name ?: street, fontSize = 16.sp, fontWeight = if (favourite) FontWeight.SemiBold else FontWeight.Normal,
                color = if (off) C.muted else C.text, maxLines = 1, overflow = TextOverflow.Ellipsis,
            )
            val town = listOfNotNull(p.postcode, p.city).joinToString(" ")
            val detail = if (off) "Außerhalb der geladenen Karte"
            else listOfNotNull(street.takeIf { favourite && it != e.name }, town.ifEmpty { null }, "Seite ${Format.side(p.sideFor(e.side))}").joinToString(" · ")
            Text(detail, fontSize = 14.sp, color = C.muted, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
        if (!off) s.position?.let { Text(Format.distance(Format.metres(it, p.point)), fontSize = 14.sp, color = C.muted) }
        Box {
            TextButton(onClick = { menu = true }) { Text("⋮", fontSize = 20.sp, color = C.muted) }
            DropdownMenu(expanded = menu, onDismissRequest = { menu = false }) {
                val items = if (favourite) {
                    listOf("Umbenennen" to { naming = true }, "Aus Favoriten entfernen" to { onUnstar(p.point) })
                } else {
                    listOfNotNull(
                        ("Als Favorit speichern" to { naming = true }).takeIf { s.saved.favourite(p.point) == null },
                        "Aus „Zuletzt“ entfernen" to { onForget(p.point) },
                    )
                }
                items.forEach { (label, action) ->
                    DropdownMenuItem(text = { Text(label, fontSize = 17.sp) }, onClick = { menu = false; action() })
                }
            }
        }
    }
    if (naming) {
        FavouriteDialog(e.name ?: street, null, { onStar(p, e.side, it); naming = false }) { naming = false }
    }
}

/** Kartenansicht: light or dark map by itself (Automatisch), or always Hell / Dunkel. */
@Composable
private fun MapModeDialog(mode: MapMode, onPick: (MapMode) -> Unit, onDismiss: () -> Unit) {
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("Kartenansicht", fontWeight = FontWeight.Bold) },
        text = {
            Column(Modifier.selectableGroup()) {
                MapMode.entries.forEach { m ->
                    Row(
                        Modifier.fillMaxWidth().heightIn(min = 56.dp).selectable(selected = m == mode, role = Role.RadioButton) { onPick(m) },
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        RadioButton(selected = m == mode, onClick = null)
                        Text(m.label, Modifier.padding(start = 12.dp), fontSize = 17.sp)
                    }
                }
            }
        },
        confirmButton = { TextButton(onClick = onDismiss) { Text("Schließen", fontSize = 16.sp) } },
    )
}

/** Name a favourite (the address at first); [onRemove] is offered when it is one already. */
@Composable
fun FavouriteDialog(initial: String, onRemove: (() -> Unit)?, onSave: (String) -> Unit, onDismiss: () -> Unit) {
    var name by remember { mutableStateOf(initial) }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("Favorit", fontWeight = FontWeight.Bold) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                OutlinedTextField(name, { name = it }, singleLine = true, label = { Text("Name") }, modifier = Modifier.fillMaxWidth())
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    listOf("Zuhause", "Arbeit").forEach { q ->
                        TextButton(onClick = { name = q }, modifier = Modifier.background(C.raised, RoundedCornerShape(12.dp))) {
                            Text(q, fontSize = 16.sp)
                        }
                    }
                }
            }
        },
        confirmButton = {
            TextButton(onClick = { onSave(name.trim()) }, enabled = name.isNotBlank()) { Text("Speichern", fontSize = 16.sp) }
        },
        dismissButton = {
            Row {
                onRemove?.let { TextButton(onClick = it) { Text("Entfernen", fontSize = 16.sp, color = C.error) } }
                TextButton(onClick = onDismiss) { Text("Abbrechen", fontSize = 16.sp) }
            }
        },
    )
}

// ---- icons, drawn like those in NavScreen.kt (24 × 24 grid, as in the design canvas)

@Composable
fun StarIcon(filled: Boolean, modifier: Modifier = Modifier.size(26.dp), color: Color = C.route) {
    Canvas(modifier) {
        val s = size.width / 24f
        val star = Path().apply {
            for (i in 0 until 10) {
                val r = (if (i % 2 == 0) 9.5f else 4.2f) * s
                val a = Math.toRadians(-90.0 + i * 36.0)
                val pt = Offset(12 * s + r * cos(a).toFloat(), 12.8f * s + r * sin(a).toFloat())
                if (i == 0) moveTo(pt.x, pt.y) else lineTo(pt.x, pt.y)
            }
            close()
        }
        drawPath(star, color, style = if (filled) Fill else Stroke(2.2f * s, join = StrokeJoin.Round))
    }
}

@Composable
fun ClockIcon(modifier: Modifier = Modifier.size(20.dp), color: Color = C.dim) {
    Canvas(modifier) {
        val s = size.width / 24f
        val stroke = Stroke(2.2f * s, cap = StrokeCap.Round, join = StrokeJoin.Round)
        drawCircle(color, 8 * s, Offset(12 * s, 12 * s), style = stroke)
        drawPath(Path().apply { moveTo(12 * s, 8 * s); lineTo(12 * s, 12 * s); lineTo(15 * s, 14 * s) }, color, style = stroke)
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

/** The region's files cannot be opened: maps of an older format after an app update, or a damaged file. */
@Composable
fun FailedDataScreen(message: String, onMaps: () -> Unit, onRetry: () -> Unit) {
    val oldFormat = "format version" in message
    Column(Modifier.fillMaxSize().padding(16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
        Text(if (oldFormat) "Neue Karte nötig" else "Kartendaten defekt", fontSize = 26.sp, fontWeight = FontWeight.Bold)
        Text(
            if (oldFormat) "Diese Version von SideNav liest Karten in einem neuen Format. Laden Sie die Region neu herunter."
            else "Laden Sie die Region neu herunter.",
            fontSize = 16.sp,
        )
        Button(onClick = onMaps, modifier = Modifier.fillMaxWidth().height(60.dp), shape = RoundedCornerShape(16.dp)) {
            Text("Karte herunterladen", fontSize = 18.sp, fontWeight = FontWeight.Bold)
        }
        Text(message, fontSize = 14.sp, color = C.muted)
        TextButton(onClick = onRetry) { Text("Erneut versuchen", fontSize = 16.sp) }
    }
}

@Composable
fun MessageScreen(title: String, text: String) {
    Column(Modifier.fillMaxSize().padding(16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
        Text(title, fontSize = 26.sp, fontWeight = FontWeight.Bold)
        Text(text, fontSize = 16.sp, color = C.muted)
    }
}
