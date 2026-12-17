package net.sidenav.app.ui

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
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
import androidx.compose.material3.ButtonDefaults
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
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import net.sidenav.app.NavUi
import net.sidenav.app.core.Format
import net.sidenav.app.core.Lane
import net.sidenav.app.core.Region
import net.sidenav.app.core.Side
import net.sidenav.app.core.Step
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
) {
    KeepScreenOn()
    var confirmStop by remember { mutableStateOf(false) }
    BackHandler { confirmStop = true }
    if (confirmStop) {
        AlertDialog(
            onDismissRequest = { confirmStop = false },
            title = { Text("Navigation beenden?") },
            confirmButton = { TextButton(onClick = { confirmStop = false; onStop() }) { Text("Beenden") } },
            dismissButton = { TextButton(onClick = { confirmStop = false }) { Text("Weiterfahren") } },
        )
    }
    val st = n.state
    val follow = st?.let { Follow(it.snapped, it.bearing, it.speed) }
    Box(Modifier.fillMaxSize()) {
        val jams = remember(n.route, traffic) { traffic.filter { it.jam && Traffic.onRoute(it, n.route.geometry) }.map { it.line } }
        RouteMap(region, n.route, n.dest.point, mapDark, Modifier.fillMaxSize(), follow, jams)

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

        // limit sign and speed (left), voice on/off (right), above the bottom bar
        Row(
            Modifier.align(Alignment.BottomCenter).fillMaxWidth().padding(start = 12.dp, end = 12.dp, bottom = 96.dp),
            verticalAlignment = Alignment.Bottom,
        ) {
            if (st != null) {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp), horizontalAlignment = Alignment.CenterHorizontally) {
                    n.limit?.let { LimitSign(it) }
                    // red while too fast for the sign (core/SpeedLimit.kt OverSpeed)
                    Column(
                        Modifier.background(if (n.overLimit) SignRed else C.bg, RoundedCornerShape(10.dp))
                            .padding(horizontal = 10.dp, vertical = 4.dp),
                        horizontalAlignment = Alignment.CenterHorizontally,
                    ) {
                        Text("${(st.speed * 3.6).roundToInt()}", fontSize = 24.sp, fontWeight = FontWeight.Bold)
                        Text("km/h", fontSize = 12.sp, color = if (n.overLimit) C.text else C.muted)
                    }
                }
            }
            Box(Modifier.weight(1f))
            Box(
                Modifier.size(56.dp).background(C.bg, RoundedCornerShape(16.dp)).clickable { onVoice(!voiceOn) }
                    .semantics { contentDescription = if (voiceOn) "Sprachansagen stummschalten" else "Sprachansagen einschalten" },
                contentAlignment = Alignment.Center,
            ) { SpeakerIcon(voiceOn) }
        }

        BottomBar(n, onSpeedup) { confirmStop = true }
    }
}

private val SignRed = Color(0xFFD7262E)

/** A German speed limit sign: white disc, red ring, black number. */
@Composable
private fun LimitSign(kmh: Int) {
    Box(
        Modifier.size(58.dp).background(Color.White, CircleShape).border(6.dp, SignRed, CircleShape)
            .semantics { contentDescription = "Höchstgeschwindigkeit $kmh" },
        contentAlignment = Alignment.Center,
    ) {
        Text("$kmh", color = Color(0xFF111111), fontSize = if (kmh >= 100) 21.sp else 24.sp, fontWeight = FontWeight.Bold)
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
                Text(
                    if (arrive) "Ziel " + Format.side(n.route.arriveSide) else roadLabel(step.road),
                    fontSize = 21.sp, fontWeight = FontWeight.SemiBold, maxLines = 2, overflow = TextOverflow.Ellipsis,
                    color = if (arrive) C.side else C.text,
                )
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
private fun BottomBar(n: NavUi, onSpeedup: () -> Unit, onStop: () -> Unit) {
    val st = n.state
    Box(Modifier.fillMaxSize()) {
        Row(
            Modifier.align(Alignment.BottomCenter).fillMaxWidth()
                .background(C.bg, RoundedCornerShape(topStart = 20.dp, topEnd = 20.dp))
                .padding(start = 16.dp, end = 12.dp, top = 12.dp, bottom = 14.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(14.dp),
        ) {
            if (st != null) {
                Figure(LocalTime.now().plusSeconds(st.remainingS.toLong()).format(DateTimeFormatter.ofPattern("HH:mm")), "Ankunft")
                Figure(Format.duration(st.remainingS), "noch")
                Figure(Format.distance(st.remainingM), "noch")
            }
            Box(Modifier.weight(1f))
            if (n.simulating) {
                TextButton(onClick = onSpeedup) { Text("Sim ×${n.speedup}", fontSize = 15.sp, color = C.muted) }
            } else if (n.route.arriveSide == Side.RIGHT || n.route.arriveSide == Side.LEFT) {
                Text(
                    "Ziel " + (if (n.route.arriveSide == Side.RIGHT) "R" else "L"),
                    Modifier.background(C.side, RoundedCornerShape(12.dp)).padding(horizontal = 10.dp, vertical = 10.dp),
                    color = C.onSide, fontWeight = FontWeight.Bold, fontSize = 16.sp,
                )
            }
            Button(
                onClick = onStop,
                modifier = Modifier.height(48.dp),
                shape = RoundedCornerShape(12.dp),
                colors = ButtonDefaults.buttonColors(containerColor = C.raised, contentColor = C.text),
            ) { Text("Beenden", fontSize = 16.sp, fontWeight = FontWeight.Bold) }
        }
    }
}

@Composable
private fun Figure(value: String, label: String) {
    Column {
        Text(value, fontSize = 24.sp, fontWeight = FontWeight.Bold, lineHeight = 26.sp)
        Text(label, fontSize = 13.sp, color = C.muted)
    }
}

/** Ankunft: the destination side, large, in amber (amber always and only means the destination side). */
@Composable
fun ArrivalScreen(n: NavUi, onDone: () -> Unit) {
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
        ) { Text("Beenden", fontSize = 18.sp, fontWeight = FontWeight.Bold) }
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
