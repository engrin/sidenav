package net.sidenav.app.ui

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.ui.draw.clip
import androidx.compose.ui.zIndex
import kotlinx.coroutines.delay
import net.sidenav.app.core.LatLon
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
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
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.rotate
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import net.sidenav.app.NavUi
import net.sidenav.app.core.Format
import net.sidenav.app.core.Lane
import net.sidenav.app.core.Region
import net.sidenav.app.core.RouteBearing
import net.sidenav.app.core.Side
import net.sidenav.app.core.Step
import net.sidenav.app.core.StreetName
import net.sidenav.app.core.Traffic
import net.sidenav.app.core.TrafficEvent
import java.time.LocalTime
import java.time.format.DateTimeFormatter
import kotlin.math.roundToInt

private val Banner = Color(0xFF0F2A45)
private val BannerDark = Color(0xFF0B1D30)
private val BannerText = Color(0xFFCFE4F7)

/** Fahrt: the map following the car, the next manoeuvre on top, arrival time and distance at the bottom. */
@Composable
fun NavScreen(
    n: NavUi,
    region: Region,
    mapDark: Boolean,
    traffic: List<TrafficEvent>,
    voiceOn: Boolean,
    onVoice: (Boolean) -> Unit,
    onSpeedup: () -> Unit,
    onStop: () -> Unit,
    /** Opens another screen from the "…" sheet: "voice" or "traffic". */
    onOpen: (String) -> Unit,
    /** "Korrektur hier melden": the Korrekturen screen with an entry at the position. */
    onReport: () -> Unit,
) {
    KeepScreenOn()
    var confirmStop by remember { mutableStateOf(false) }
    var menu by remember { mutableStateOf(false) }
    var steps by remember { mutableStateOf(false) }
    var arrival by remember { mutableStateOf(false) }
    // the rest of the route while the overview shows, null while following the car
    var overview by remember { mutableStateOf<List<LatLon>?>(null) }
    val st = n.state
    val showOverview = { if (st != null) overview = remaining(n.route.geometry, st.along, st.snapped) }
    LaunchedEffect(overview) {
        if (overview != null) {
            delay(OVERVIEW_MS)
            overview = null
        }
    }
    BackHandler {
        when {
            menu -> menu = false
            overview != null -> overview = null
            else -> confirmStop = true
        }
    }
    if (confirmStop) {
        AlertDialog(
            onDismissRequest = { confirmStop = false },
            title = { Text("Navigation beenden?") },
            confirmButton = { TextButton(onClick = { confirmStop = false; onStop() }) { Text("Beenden") } },
            dismissButton = { TextButton(onClick = { confirmStop = false }) { Text("Weiterfahren") } },
        )
    }
    if (arrival) {
        ArrivalScreen(n, { arrival = false }, done = "Zurück zur Fahrt")
        return
    }
    if (steps) {
        StepsScreen(n) { steps = false }
        return
    }
    val bearings = remember(n.route) { RouteBearing(n.route.geometry) }
    // off the route: the car's own direction, no manoeuvre to close in on
    val follow = st?.let {
        if (it.offRoute) Follow(it.snapped, it.bearing, it.speed)
        else Follow(it.snapped, it.bearing, it.speed, bearings.at(it.along) ?: it.bearing, it.next, it.toNext)
    }
    Box(Modifier.fillMaxSize()) {
        val jams = remember(n.route, traffic) { traffic.filter { it.jam && Traffic.onRoute(it, n.route.geometry) }.map { it.line } }
        // the compass above the right column (behind the manoeuvre card it could not be seen)
        // the car above the street pill and the speed sign (they reach about 160 dp up)
        RouteMap(region, n.route, n.dest.point, mapDark, Modifier.fillMaxSize(), follow, jams, overview, compassBottom = 236.dp, carBottom = 190.dp)

        Column(Modifier.fillMaxWidth().padding(12.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
            if (st == null) {
                Notice(if (n.gpsLost) "Kein GPS-Signal …" else "Warte auf GPS …")
            } else {
                ManeuverCard(n, st.next, st.toNext, st.then, st.speed)
            }
            when {
                n.rerouting -> Notice("Neue Route wird berechnet …")
                st?.offRoute == true -> Notice("Abseits der Route")
                n.gpsLost && st != null -> Notice(if (st.estimated) "Kein GPS-Signal – Position geschätzt" else "Kein GPS-Signal")
            }
        }

        // limit sign and speed (left), the street (middle), overview and voice on/off (right), above the bottom bar
        if (st != null) {
            Column(
                Modifier.align(Alignment.BottomStart).padding(start = 12.dp, bottom = 100.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                n.limit?.let { LimitSign(it, Modifier.zIndex(1f)) }
                // red while too fast for the sign (core/SpeedLimit.kt OverSpeed)
                Column(
                    Modifier.padding(top = if (n.limit != null) 0.dp else 8.dp).offset(y = if (n.limit != null) (-8).dp else 0.dp)
                        .size(64.dp).background(if (n.overLimit) SignRed else C.border, CircleShape)
                        .semantics(mergeDescendants = true) {
                            contentDescription = "${(st.speed * 3.6).roundToInt()} km/h" + if (n.overLimit) ", zu schnell" else ""
                        },
                    horizontalAlignment = Alignment.CenterHorizontally,
                    verticalArrangement = Arrangement.Center,
                ) {
                    Text("${(st.speed * 3.6).roundToInt()}", fontSize = 26.sp, fontWeight = FontWeight.Bold, lineHeight = 26.sp)
                    Text("km/h", fontSize = 12.sp, color = Color(0xFFDFE5EC), lineHeight = 13.sp)
                }
            }
            StreetPill(
                roadLabel(StreetName.at(n.route.names, st.along, n.route.steps.getOrNull(st.next - 1)?.road.orEmpty())),
                n.town,
                Modifier.align(Alignment.BottomCenter).padding(start = 92.dp, end = 92.dp, bottom = 104.dp),
            )
        }
        Column(
            Modifier.align(Alignment.BottomEnd).padding(end = 12.dp, bottom = 100.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            val on = overview != null
            RoundButton(
                if (on) "Zurück zur Fahrt" else "Routenübersicht", if (on) OverviewOn else C.bg,
                { if (on) overview = null else showOverview() },
            ) { OverviewIcon() }
            RoundButton(
                if (voiceOn) "Sprachansagen stummschalten" else "Sprachansagen einschalten", C.bg, { onVoice(!voiceOn) },
            ) { SpeakerIcon(voiceOn) }
        }

        BottomBar(n, { arrival = true }) { menu = true }

        if (menu) {
            MoreSheet(
                n, onSpeedup,
                onClose = { menu = false },
                onOverview = { menu = false; showOverview() },
                onOpen = { menu = false; onOpen(it) },
                onReport = { menu = false; onReport() },
                onSteps = { menu = false; steps = true },
                onStop = { menu = false; confirmStop = true },
            )
        }
    }
}

/** How long the overview shows before the map follows the car again. */
private const val OVERVIEW_MS = 8_000L

private val OverviewOn = Color(0xFF1D4F80)
private val PillBorder = Color(0xFF2C4A6B)
private val PillTown = Color(0xFFA9C4DE)
private val StopBg = Color(0xFF3A1D1B)

/** The route from [along] metres on, starting at [from] (the car). */
private fun remaining(g: List<LatLon>, along: Double, from: LatLon): List<LatLon> {
    var d = 0.0
    for (i in 1 until g.size) {
        d += Format.metres(g[i - 1], g[i])
        if (d > along) return listOf(from) + g.subList(i, g.size)
    }
    return listOf(from) + g.takeLast(1)
}

/** A 56 dp square button over the map. */
@Composable
private fun RoundButton(label: String, bg: Color, onClick: () -> Unit, icon: @Composable () -> Unit) {
    Box(
        Modifier.size(56.dp).background(bg, RoundedCornerShape(16.dp)).clickable(onClick = onClick)
            .semantics { contentDescription = label },
        contentAlignment = Alignment.Center,
    ) { icon() }
}

/** The street being driven on (at the position along the route, see [StreetName]) and the town, centred above the bottom bar. */
@Composable
private fun StreetPill(street: String, town: String?, modifier: Modifier) {
    if (street.isEmpty() && town == null) return
    Box(modifier.fillMaxWidth(), contentAlignment = Alignment.Center) {
        Column(
            Modifier.background(Banner, RoundedCornerShape(12.dp)).border(1.dp, PillBorder, RoundedCornerShape(12.dp))
                .padding(horizontal = 14.dp, vertical = 7.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            if (street.isNotEmpty()) {
                Text(street, fontSize = 17.sp, fontWeight = FontWeight.Bold, maxLines = 1, overflow = TextOverflow.Ellipsis, lineHeight = 20.sp)
            }
            town?.let { Text(it, fontSize = 13.sp, color = PillTown, maxLines = 1, overflow = TextOverflow.Ellipsis, lineHeight = 16.sp) }
        }
    }
}

/** The "…" sheet: overview, voice, traffic, a correction here, the steps, and ending the drive. */
@Composable
private fun MoreSheet(
    n: NavUi,
    onSpeedup: () -> Unit,
    onClose: () -> Unit,
    onOverview: () -> Unit,
    onOpen: (String) -> Unit,
    onReport: () -> Unit,
    onSteps: () -> Unit,
    onStop: () -> Unit,
) {
    Box(Modifier.fillMaxSize()) {
        Box(
            Modifier.fillMaxSize().background(Color.Black.copy(alpha = 0.45f))
                .clickable(interactionSource = remember { MutableInteractionSource() }, indication = null, onClick = onClose),
        )
        Column(
            Modifier.align(Alignment.BottomCenter).fillMaxWidth()
                .background(C.surface, RoundedCornerShape(topStart = 22.dp, topEnd = 22.dp))
                .clickable(interactionSource = remember { MutableInteractionSource() }, indication = null) {}
                .padding(start = 12.dp, end = 12.dp, top = 10.dp, bottom = 18.dp),
            verticalArrangement = Arrangement.spacedBy(4.dp),
        ) {
            Box(Modifier.align(Alignment.CenterHorizontally).padding(bottom = 8.dp).size(width = 40.dp, height = 4.dp).background(C.border, RoundedCornerShape(2.dp)))
            SheetItem("Routenübersicht", C.route, onOverview)
            SheetItem("Sprachausgabe", C.muted) { onOpen("voice") }
            SheetItem("Verkehr", Color(0xFFFF5A4F)) { onOpen("traffic") }
            SheetItem("Korrektur hier melden", C.muted, onReport)
            SheetItem("Schritte der Route", C.muted, onSteps)
            if (n.simulating) SheetItem("Simulation ×${n.speedup} (schneller)", C.dim, onSpeedup)
            Box(
                Modifier.padding(top = 6.dp).fillMaxWidth().height(54.dp).background(StopBg, RoundedCornerShape(14.dp)).clickable(onClick = onStop),
                contentAlignment = Alignment.Center,
            ) { Text("Navigation beenden", color = C.error, fontSize = 18.sp, fontWeight = FontWeight.Bold) }
        }
    }
}

@Composable
private fun SheetItem(label: String, dot: Color, onClick: () -> Unit) {
    Row(
        Modifier.fillMaxWidth().height(54.dp).clip(RoundedCornerShape(12.dp)).clickable(onClick = onClick).padding(horizontal = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        Box(Modifier.size(10.dp).background(dot, CircleShape))
        Text(label, fontSize = 18.sp, fontWeight = FontWeight.SemiBold)
    }
}

/** "Schritte der Route": the manoeuvres still ahead, with the distance to each. */
@Composable
private fun StepsScreen(n: NavUi, onBack: () -> Unit) {
    BackHandler(onBack = onBack)
    val st = n.state
    val from = st?.next ?: 1
    val along = st?.along ?: 0.0
    Column(Modifier.fillMaxSize()) {
        TextButton(onClick = onBack, modifier = Modifier.padding(4.dp)) { Text("‹ Zurück zur Fahrt", fontSize = 16.sp) }
        Text("Schritte der Route", Modifier.padding(horizontal = 16.dp), fontSize = 26.sp, fontWeight = FontWeight.Bold)
        LazyColumn(Modifier.fillMaxSize().padding(top = 8.dp), contentPadding = PaddingValues(horizontal = 16.dp, vertical = 8.dp)) {
            itemsIndexed(n.route.steps.drop(from)) { i, step ->
                val arrive = from + i == n.route.steps.lastIndex
                Row(Modifier.fillMaxWidth().heightIn(min = 60.dp).padding(vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                    ManeuverIcon(step, arrive, Modifier.size(32.dp))
                    Column(Modifier.weight(1f).padding(horizontal = 14.dp)) {
                        Text(
                            if (arrive) AnnotatedString("Ziel " + Format.side(n.route.arriveSide)) else withSymbols(step.text, step.signs),
                            fontSize = 17.sp, color = if (arrive) C.side else C.text, inlineContent = symbolInlines,
                        )
                        val refs = signRefs(step)
                        if (!arrive && (step.exitRef != null || refs.isNotEmpty())) {
                            Row(Modifier.padding(top = 4.dp), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                                step.exitRef?.let { SignBadge(it, motorway = true, small = true) }
                                refs.forEach { SignBadge(it, small = true) }
                            }
                        }
                    }
                    Text(Format.distance((step.atM - along).coerceAtLeast(0.0)), fontSize = 17.sp, fontWeight = FontWeight.Bold, color = C.muted)
                }
                Box(Modifier.fillMaxWidth().height(1.dp).background(C.raised))
            }
        }
    }
}

/** Route overview: a line from a start dot to an end dot, as in the design. */
@Composable
private fun OverviewIcon() {
    Canvas(Modifier.size(26.dp)) {
        val s = size.width / 24f
        val stroke = Stroke(2.2f * s, cap = StrokeCap.Round, join = StrokeJoin.Round)
        drawCircle(C.text, 2.2f * s, Offset(6 * s, 19 * s), style = stroke)
        drawCircle(C.text, 2.2f * s, Offset(18 * s, 5 * s), style = stroke)
        val p = Path().apply {
            moveTo(8 * s, 19 * s); lineTo(15 * s, 19 * s)
            cubicTo(19.7f * s, 19 * s, 19.7f * s, 12 * s, 15 * s, 12 * s)
            lineTo(9 * s, 12 * s)
            cubicTo(4.3f * s, 12 * s, 4.3f * s, 5 * s, 9 * s, 5 * s)
            lineTo(16 * s, 5 * s)
        }
        drawPath(p, C.text, style = stroke)
    }
}

private val SignRed = Color(0xFFD7262E)

/** A German speed limit sign: white disc, red ring, black number. */
@Composable
private fun LimitSign(kmh: Int, modifier: Modifier = Modifier) {
    Box(
        modifier.size(64.dp).background(Color.White, CircleShape).border(7.dp, SignRed, CircleShape)
            .semantics { contentDescription = "Höchstgeschwindigkeit $kmh" },
        contentAlignment = Alignment.Center,
    ) {
        Text("$kmh", color = Color(0xFF111111), fontSize = if (kmh >= 100) 23.sp else 27.sp, fontWeight = FontWeight.Bold)
    }
}

@Composable
private fun KeepScreenOn() {
    val view = LocalView.current
    DisposableEffect(view) {
        view.keepScreenOn = true
        onDispose { view.keepScreenOn = false }
    }
}

@Composable
private fun Notice(text: String) {
    Text(
        text,
        Modifier.fillMaxWidth().background(C.bg.copy(alpha = 0.92f), RoundedCornerShape(14.dp)).padding(12.dp),
        fontSize = 17.sp, fontWeight = FontWeight.SemiBold,
    )
}

@Composable
private fun ManeuverCard(n: NavUi, next: Int, toNext: Double, then: Int?, speed: Double) {
    val step = n.route.steps[next]
    val arrive = next == n.route.steps.lastIndex
    Column(Modifier.fillMaxWidth().background(Banner, RoundedCornerShape(20.dp))) {
        Row(Modifier.padding(start = 16.dp, end = 16.dp, top = 14.dp, bottom = 12.dp), verticalAlignment = Alignment.CenterVertically) {
            ManeuverIcon(step, arrive, Modifier.size(64.dp))
            Column(Modifier.padding(start = 14.dp).weight(1f)) {
                Text(Format.distance(toNext), fontSize = 44.sp, fontWeight = FontWeight.Bold, lineHeight = 46.sp)
                val refs = signRefs(step)
                val signed = !arrive && (step.signs.isNotEmpty() || refs.isNotEmpty())
                val ramp = step.road.startsWith("→ ")
                // at most three lines under the distance: junction, road and signs; or junction and two lines of signs
                if (!arrive && (step.exitRef != null || step.junction != null)) {
                    Row(Modifier.padding(vertical = 2.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        step.exitRef?.let { SignBadge(it, motorway = true) }
                        step.junction?.let { Text(it, fontSize = 17.sp, color = BannerText, maxLines = 1, overflow = TextOverflow.Ellipsis) }
                    }
                }
                // a ramp's label ("Richtung A 96") gives way to its signs; a road's name stays, the signs below it
                // an unnamed road leaves no empty line
                val roadShown = (!signed || !ramp) && (arrive || step.road.isNotEmpty())
                if (roadShown) {
                    Text(
                        if (arrive) "Ziel " + Format.side(n.route.arriveSide) else roadLabel(step.road),
                        fontSize = 21.sp, fontWeight = FontWeight.SemiBold, maxLines = if (signed) 1 else 2, overflow = TextOverflow.Ellipsis,
                        color = if (arrive) C.side else C.text,
                    )
                }
                if (signed) Destinations(step, refs, if (ramp) 21 else 18, if (roadShown) 1 else 2)
            }
        }
        val lanes = step.lanes
        if (!arrive && lanes != null && toNext <= maxOf(LANES_FROM_M, speed * LANES_FROM_S)) {
            LaneStrip(lanes, step.sayLanes)
        }
        if (then != null) {
            val t = n.route.steps[then]
            val thenArrive = then == n.route.steps.lastIndex
            Row(
                Modifier.fillMaxWidth().background(BannerDark, RoundedCornerShape(bottomStart = 20.dp, bottomEnd = 20.dp))
                    .padding(horizontal = 16.dp, vertical = 10.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text("Danach", fontSize = 16.sp, color = BannerText)
                ManeuverIcon(t, thenArrive, Modifier.padding(horizontal = 10.dp).size(24.dp))
                Text(
                    if (thenArrive) "Ziel " + Format.side(n.route.arriveSide) else roadLabel(t.road).ifEmpty { t.text },
                    fontSize = 16.sp, fontWeight = FontWeight.SemiBold, maxLines = 1, overflow = TextOverflow.Ellipsis,
                )
            }
        }
    }
}

/**
 * A road number or exit number as on the signs: white on motorway blue for motorways ("A 99", exit "26"), light on
 * dark for other roads ("B 2").
 */
@Composable
private fun SignBadge(text: String, motorway: Boolean = text.startsWith("A "), small: Boolean = false) {
    val shape = RoundedCornerShape(5.dp)
    Text(
        text,
        Modifier.background(if (motorway) C.signBlue else C.raised, shape).border(1.5.dp, if (motorway) Color.White else C.muted, shape)
            .padding(horizontal = if (small) 5.dp else 7.dp, vertical = 1.dp),
        color = Color.White, fontSize = if (small) 14.sp else 17.sp, fontWeight = FontWeight.Bold, maxLines = 1,
    )
}

/** The signposted road numbers worth a badge: not the one the road's name already shows ("Garmischer Straße (B 2R)"). */
private fun signRefs(step: Step): List<String> =
    if (step.road.startsWith("→ ")) step.destinationRefs.take(2) else step.destinationRefs.filter { it !in step.road }.take(2)

/** Destinations on the card: two at most, as the voice says them. */
private const val CARD_SIGNS = 2

/**
 * The signposted road numbers and destinations of a step, with the signs' icons: "[A 99] Nürnberg / Stuttgart" (at
 * most [CARD_SIGNS]; a long name is cut with "…" after [lines]).
 */
@Composable
private fun Destinations(step: Step, refs: List<String>, size: Int, lines: Int) {
    Row(Modifier.padding(top = 2.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        refs.forEach { SignBadge(it) }
        if (step.signs.isNotEmpty()) {
            Text(
                signLine(step.signs.take(CARD_SIGNS)), Modifier.weight(1f, fill = false),
                fontSize = size.sp, fontWeight = FontWeight.SemiBold, maxLines = lines, overflow = TextOverflow.Ellipsis,
                lineHeight = (size + 3).sp, inlineContent = symbolInlines,
            )
        }
    }
}

/** The lane strip shows from this far before the manoeuvre (or this many seconds at the current speed). */
private const val LANES_FROM_M = 500.0
private const val LANES_FROM_S = 30.0

private val LaneDim = Color(0xFF56708C)
private val LaneDivider = Color(0xFF3A4F66)

/**
 * The lanes before the manoeuvre, as in the design: one box per lane, left to right, with its arrows; the arrow to
 * follow in the lanes to take is white, everything else dim. Next to it the advice in words ("Beide Spuren").
 */
@Composable
private fun LaneStrip(lanes: List<Lane>, say: String) {
    val label = say.removeSuffix(" benutzen").replaceFirstChar { it.titlecase() }
    Row(
        Modifier.fillMaxWidth().padding(start = 16.dp, end = 16.dp, bottom = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Row(
            Modifier.background(BannerDark, RoundedCornerShape(10.dp)).padding(horizontal = 8.dp, vertical = 6.dp)
                .height(IntrinsicSize.Min)
                .semantics { contentDescription = "Fahrspuren: " + label.ifEmpty { "${lanes.count { it.ok }} von ${lanes.size}" } },
            horizontalArrangement = Arrangement.spacedBy(4.dp),
        ) {
            lanes.forEachIndexed { i, lane ->
                if (i > 0) Box(Modifier.width(2.dp).fillMaxHeight().background(LaneDivider))
                Canvas(Modifier.size(width = if (lanes.size > 5) 30.dp else 40.dp, height = 44.dp)) { lane(lane) }
            }
        }
        if (label.isNotEmpty()) {
            Text(label, Modifier.weight(1f), fontSize = 16.sp, fontWeight = FontWeight.SemiBold, color = BannerText, maxLines = 2)
        }
    }
}

/** Angle of a lane arrow, degrees to the right of straight on; null for a U-turn. */
private fun laneAngle(dir: String): Float? = when (dir) {
    "slight_right" -> 45f
    "right" -> 90f
    "sharp_right" -> 135f
    "slight_left" -> -45f
    "left" -> -90f
    "sharp_left" -> -135f
    "merge_to_left" -> -30f
    "merge_to_right" -> 30f
    "reverse" -> null
    else -> 0f // through, none
}

/** One lane's arrows in a 40 × 44 box: dim ones first, the one to follow on top in white. */
private fun DrawScope.lane(lane: Lane) {
    val s = size.height / 44f
    val w = 5f * s
    val cx = size.width / 2
    val mid = Offset(cx, 24f * s)
    val stroke = Stroke(w, cap = StrokeCap.Round, join = StrokeJoin.Round)
    val order = lane.dirs.sortedBy { lane.ok && it == lane.use }
    for (d in order) {
        val color = if (lane.ok && d == lane.use) C.text else LaneDim
        val a = laneAngle(d)
        if (a == null) {
            val p = Path().apply {
                moveTo(cx + 6f * s, 40f * s); lineTo(cx + 6f * s, 18f * s)
                cubicTo(cx + 6f * s, 6f * s, cx - 8f * s, 6f * s, cx - 8f * s, 18f * s); lineTo(cx - 8f * s, 30f * s)
            }
            drawPath(p, color, style = stroke)
            drawPath(Path().apply { moveTo(cx - 14f * s, 24f * s); lineTo(cx - 8f * s, 31f * s); lineTo(cx - 2f * s, 24f * s) }, color, style = stroke)
            continue
        }
        drawLine(color, Offset(cx, 40f * s), mid, w, StrokeCap.Round)
        rotate(a, mid) {
            drawLine(color, mid, Offset(cx, 9f * s), w, StrokeCap.Round)
            drawPath(Path().apply { moveTo(cx - 7f * s, 15f * s); lineTo(cx, 8f * s); lineTo(cx + 7f * s, 15f * s) }, color, style = stroke)
        }
    }
}

/** The router's road label as shown: "→ A 96" (a ramp) becomes "Richtung A 96". */
private fun roadLabel(r: String) = if (r.startsWith("→ ")) "Richtung " + r.removePrefix("→ ") else r

@Composable
private fun BottomBar(n: NavUi, onArrival: () -> Unit, onMore: () -> Unit) {
    val st = n.state
    Box(Modifier.fillMaxSize()) {
        Row(
            Modifier.align(Alignment.BottomCenter).fillMaxWidth()
                .background(C.bg, RoundedCornerShape(topStart = 20.dp, topEnd = 20.dp))
                .padding(start = 16.dp, end = 16.dp, top = 14.dp, bottom = 16.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            val side = n.route.arriveSide
            if (side == Side.RIGHT || side == Side.LEFT) {
                // amber: the destination side; opens the Ankunft screen
                Box(
                    Modifier.height(52.dp).background(C.side, RoundedCornerShape(14.dp)).clickable(onClick = onArrival)
                        .padding(horizontal = 8.dp)
                        .semantics { contentDescription = "Ziel " + (if (side == Side.RIGHT) "rechts" else "links") + " (Ankunft ansehen)" },
                    contentAlignment = Alignment.Center,
                ) {
                    Text("Ziel " + (if (side == Side.RIGHT) "R" else "L"), color = C.onSide, fontWeight = FontWeight.Bold, fontSize = 16.sp, maxLines = 1)
                }
            }
            Row(Modifier.weight(1f), horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.CenterHorizontally)) {
                if (st != null) {
                    Figure(LocalTime.now().plusSeconds(st.remainingS.toLong()).format(DateTimeFormatter.ofPattern("HH:mm")), "Ankunft")
                    Figure(Format.duration(st.remainingS), "noch")
                    Figure(Format.distance(st.remainingM), "noch")
                }
            }
            Box(
                Modifier.size(52.dp).background(C.raised, RoundedCornerShape(14.dp)).clickable(onClick = onMore)
                    .semantics { contentDescription = "Mehr" },
                contentAlignment = Alignment.Center,
            ) {
                Canvas(Modifier.size(26.dp)) {
                    val s = size.width / 24f
                    for (x in listOf(5f, 12f, 19f)) drawCircle(C.text, 2.2f * s, Offset(x * s, 12 * s))
                }
            }
        }
    }
}

@Composable
private fun Figure(value: String, label: String) {
    Column(horizontalAlignment = Alignment.CenterHorizontally) {
        Text(value, fontSize = 22.sp, fontWeight = FontWeight.Bold, lineHeight = 24.sp, maxLines = 1)
        Text(label, fontSize = 13.sp, color = C.muted)
    }
}

/** Ankunft: the destination side, large, in amber (amber always and only means the destination side). */
@Composable
fun ArrivalScreen(n: NavUi, onDone: () -> Unit, done: String = "Beenden") {
    BackHandler(onBack = onDone)
    Column(Modifier.fillMaxSize().padding(16.dp), verticalArrangement = Arrangement.spacedBy(16.dp)) {
        Column(
            Modifier.fillMaxWidth().background(C.side, RoundedCornerShape(20.dp)).padding(18.dp),
            verticalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            Text("Ziel erreicht", fontSize = 17.sp, fontWeight = FontWeight.SemiBold, color = C.onSide)
            Text(
                when (n.route.arriveSide) {
                    Side.RIGHT -> "Rechts"
                    Side.LEFT -> "Links"
                    else -> "Angekommen"
                },
                fontSize = 52.sp, fontWeight = FontWeight.Bold, color = C.onSide, lineHeight = 54.sp,
            )
            Text(n.dest.label.substringBefore(", "), fontSize = 18.sp, fontWeight = FontWeight.SemiBold, color = C.onSide)
        }
        n.lastSaid?.let {
            Row(Modifier.fillMaxWidth().background(C.surface, RoundedCornerShape(14.dp)).padding(12.dp)) {
                SpeakerIcon(true, Modifier.size(22.dp), C.side)
                Text("„$it“", Modifier.padding(start = 10.dp), fontSize = 16.sp, color = C.text)
            }
        }
        Box(Modifier.weight(1f))
        Button(
            onClick = onDone,
            modifier = Modifier.fillMaxWidth().height(60.dp),
            shape = RoundedCornerShape(16.dp),
        ) { Text(done, fontSize = 18.sp, fontWeight = FontWeight.Bold) }
    }
}

// ---- icons, drawn (no icon font: everything offline and in the app's colours)

@Composable
fun SpeakerIcon(on: Boolean, modifier: Modifier = Modifier.size(26.dp), color: Color = if (on) C.text else C.error) {
    Canvas(modifier) {
        val s = size.width / 24f
        val stroke = Stroke(2.2f * s, cap = StrokeCap.Round, join = StrokeJoin.Round)
        val body = Path().apply {
            moveTo(4 * s, 9 * s); lineTo(4 * s, 15 * s); lineTo(8 * s, 15 * s); lineTo(13 * s, 19 * s)
            lineTo(13 * s, 5 * s); lineTo(8 * s, 9 * s); close()
        }
        drawPath(body, color, style = stroke)
        if (on) {
            drawArc(color, -50f, 100f, false, Offset(11 * s, 8 * s), androidx.compose.ui.geometry.Size(8 * s, 8 * s), style = stroke)
        } else {
            drawLine(color, Offset(17 * s, 9 * s), Offset(22 * s, 15 * s), 2.2f * s, StrokeCap.Round)
            drawLine(color, Offset(22 * s, 9 * s), Offset(17 * s, 15 * s), 2.2f * s, StrokeCap.Round)
        }
    }
}

/** The turn arrow for a step, as in the design: a stem from below, bent by the turn's angle, with a head. */
@Composable
fun ManeuverIcon(step: Step, arrive: Boolean, modifier: Modifier) {
    Canvas(modifier.semantics { contentDescription = step.text }) {
        when {
            arrive -> destinationPin()
            step.kind == "roundabout" -> roundabout()
            step.kind == "uturn" || step.modifier == "uturn" -> uturn()
            else -> arrow(
                when (step.modifier) {
                    "slight_right" -> 45f
                    "right" -> 90f
                    "sharp_right" -> 135f
                    "slight_left" -> -45f
                    "left" -> -90f
                    "sharp_left" -> -135f
                    else -> 0f
                },
            )
        }
    }
}

private fun DrawScope.arrow(angle: Float) {
    val s = size.width / 64f
    val w = 7f * s
    val cx = size.width / 2
    val mid = Offset(cx, 30f * s)
    // stem up to the middle, then the turned part
    drawLine(Color(0xFFEEF2F6), Offset(cx, 60f * s), mid, w, StrokeCap.Round)
    rotate(angle, mid) {
        drawLine(Color(0xFFEEF2F6), mid, Offset(cx, 10f * s), w, StrokeCap.Round)
        val head = Path().apply {
            moveTo(cx - 12f * s, 18f * s); lineTo(cx, 4f * s); lineTo(cx + 12f * s, 18f * s)
        }
        drawPath(head, Color(0xFFEEF2F6), style = Stroke(w, cap = StrokeCap.Round, join = StrokeJoin.Round))
    }
}

private fun DrawScope.uturn() {
    val s = size.width / 64f
    val w = 7f * s
    val p = Path().apply {
        moveTo(42f * s, 60f * s); lineTo(42f * s, 26f * s)
        cubicTo(42f * s, 8f * s, 18f * s, 8f * s, 18f * s, 26f * s)
        lineTo(18f * s, 46f * s)
    }
    drawPath(p, Color(0xFFEEF2F6), style = Stroke(w, cap = StrokeCap.Round, join = StrokeJoin.Round))
    val head = Path().apply { moveTo(7f * s, 36f * s); lineTo(18f * s, 50f * s); lineTo(29f * s, 36f * s) }
    drawPath(head, Color(0xFFEEF2F6), style = Stroke(w, cap = StrokeCap.Round, join = StrokeJoin.Round))
}

private fun DrawScope.roundabout() {
    val s = size.width / 64f
    val w = 6f * s
    drawCircle(Color(0xFFEEF2F6), 13f * s, Offset(32f * s, 30f * s), style = Stroke(w))
    drawLine(Color(0xFFEEF2F6), Offset(32f * s, 62f * s), Offset(32f * s, 43f * s), w, StrokeCap.Round)
    drawLine(Color(0xFFEEF2F6), Offset(42f * s, 21f * s), Offset(54f * s, 9f * s), w, StrokeCap.Round)
    val head = Path().apply { moveTo(44f * s, 8f * s); lineTo(55f * s, 8f * s); lineTo(55f * s, 19f * s) }
    drawPath(head, Color(0xFFEEF2F6), style = Stroke(w, cap = StrokeCap.Round, join = StrokeJoin.Round))
}

private fun DrawScope.destinationPin() {
    val s = size.width / 64f
    drawCircle(C.side, 16f * s, Offset(32f * s, 24f * s))
    val tip = Path().apply { moveTo(18f * s, 32f * s); lineTo(32f * s, 58f * s); lineTo(46f * s, 32f * s); close() }
    drawPath(tip, C.side)
    drawCircle(C.onSide, 6f * s, Offset(32f * s, 24f * s))
}
