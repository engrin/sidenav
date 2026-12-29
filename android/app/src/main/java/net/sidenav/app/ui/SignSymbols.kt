package net.sidenav.app.ui

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.text.InlineTextContent
import androidx.compose.foundation.text.appendInlineContent
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.rotate
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.Placeholder
import androidx.compose.ui.text.PlaceholderVerticalAlign
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.unit.em
import net.sidenav.app.core.Sign

/**
 * Pictograms for the signs' `destination:symbol` values, drawn here (no icon set): the common ones in Oberbayern.
 * Other values get none. Keys are the icon names, [symbolIcon] maps the OSM values onto them.
 */
private val ICONS = setOf("airport", "industrial", "motorway", "motorroad", "centre", "parking", "hospital", "stadium")

/** The icon for a `destination:symbol` value, or null when there is none. */
fun symbolIcon(symbol: String?): String? = when (symbol) {
    null -> null
    "city" -> "centre"
    "covered_parking", "park_and_ride" -> "parking"
    "clinic" -> "hospital"
    "soccer_stadium", "hockey_stadium" -> "stadium"
    else -> symbol.takeIf { it in ICONS }
}

/** The inline icons for [withSymbols], one per icon, about a letter high. */
val symbolInlines: Map<String, InlineTextContent> = ICONS.associateWith { icon ->
    InlineTextContent(Placeholder(1.35.em, 1.em, PlaceholderVerticalAlign.TextCenter)) {
        // the icon on the left, a gap before the name
        SignSymbol(icon, Modifier.fillMaxHeight().aspectRatio(1f))
    }
}

/** "✈ Hallbergmoos / München-Franz Josef Strauß": the destinations joined, each with its icon in front. */
fun signLine(signs: List<Sign>): AnnotatedString = buildAnnotatedString {
    signs.forEachIndexed { i, s ->
        if (i > 0) append(" / ")
        symbolIcon(s.symbol)?.let { appendInlineContent(it, " ") }
        append(s.name)
    }
}

/**
 * An instruction with the icons of its signs in front of their destinations ("… Richtung Hallbergmoos, ✈
 * München-Franz Josef Strauß"), looked for after "Richtung"; destinations the text leaves out get none.
 */
fun withSymbols(text: String, signs: List<Sign>): AnnotatedString {
    val from = text.indexOf("Richtung").coerceAtLeast(0)
    val at = signs.mapNotNull { s -> symbolIcon(s.symbol)?.let { icon -> text.indexOf(s.name, from).takeIf { it >= 0 }?.let { it to icon } } }
        .distinctBy { it.first }.sortedBy { it.first }
    return buildAnnotatedString {
        var k = 0
        for ((i, icon) in at) {
            append(text.substring(k, i))
            appendInlineContent(icon, " ")
            k = i
        }
        append(text.substring(k))
    }
}

private val SymbolRed = Color(0xFFD7262E)

/** One pictogram, white on the banner (on a blue or white square for the motorway, parking and hospital signs). */
@Composable
fun SignSymbol(icon: String, modifier: Modifier = Modifier) {
    Canvas(modifier) {
        // a 24-unit square, centred
        val s = minOf(size.width, size.height) / 24f
        val o = Offset((size.width - 24 * s) / 2, (size.height - 24 * s) / 2)
        fun p(x: Float, y: Float) = Offset(o.x + x * s, o.y + y * s)
        fun Path.mv(x: Float, y: Float) = moveTo(o.x + x * s, o.y + y * s)
        fun Path.ln(x: Float, y: Float) = lineTo(o.x + x * s, o.y + y * s)
        fun Path.cu(x1: Float, y1: Float, x2: Float, y2: Float, x: Float, y: Float) =
            cubicTo(o.x + x1 * s, o.y + y1 * s, o.x + x2 * s, o.y + y2 * s, o.x + x * s, o.y + y * s)
        val white = C.text
        when (icon) {
            "airport" -> rotate(45f, p(12f, 12f)) {
                // an aeroplane from above, nose up
                val plane = Path().apply {
                    mv(12f, 1.5f)
                    cu(13.4f, 1.5f, 13.4f, 3.5f, 13.4f, 5f)
                    ln(13.4f, 9.5f)
                    ln(22f, 14.5f)
                    ln(22f, 16.5f)
                    ln(13.4f, 13.8f)
                    ln(13.4f, 19f)
                    ln(16f, 21f)
                    ln(16f, 22.5f)
                    ln(12f, 21.5f)
                    ln(8f, 22.5f)
                    ln(8f, 21f)
                    ln(10.6f, 19f)
                    ln(10.6f, 13.8f)
                    ln(2f, 16.5f)
                    ln(2f, 14.5f)
                    ln(10.6f, 9.5f)
                    ln(10.6f, 5f)
                    cu(10.6f, 3.5f, 10.6f, 1.5f, 12f, 1.5f)
                    close()
                }
                drawPath(plane, white)
            }
            "industrial" -> {
                // a factory: saw-tooth roof and a chimney
                val f = Path().apply {
                    mv(2f, 21f)
                    ln(2f, 3f)
                    ln(5.5f, 3f)
                    ln(5.5f, 12f)
                    ln(10.5f, 8f)
                    ln(10.5f, 12f)
                    ln(16f, 8f)
                    ln(16f, 12f)
                    ln(22f, 8f)
                    ln(22f, 21f)
                    close()
                }
                drawPath(f, white)
            }
            "motorway" -> {
                // the motorway sign: a bridge over two carriageways, white on blue
                square(o, s, C.signBlue, white)
                val st = Stroke(1.8f * s, cap = StrokeCap.Round, join = StrokeJoin.Round)
                drawLine(white, p(5f, 9f), p(19f, 9f), 2f * s)
                drawLine(white, p(10.5f, 9f), p(6f, 20f), 1.8f * s, StrokeCap.Round)
                drawLine(white, p(13.5f, 9f), p(18f, 20f), 1.8f * s, StrokeCap.Round)
                drawLine(white, p(12f, 12f), p(12f, 20f), 1.2f * s)
                drawPath(Path().apply { mv(5f, 9f); ln(5f, 12f) }, white, style = st)
                drawPath(Path().apply { mv(19f, 9f); ln(19f, 12f) }, white, style = st)
            }
            "motorroad" -> {
                // the Kraftfahrstraße sign: a car from the side, white on blue
                square(o, s, C.signBlue, white)
                val car = Path().apply {
                    mv(4f, 16f)
                    ln(4f, 12.5f)
                    ln(7f, 11.5f)
                    ln(9.5f, 8f)
                    ln(15.5f, 8f)
                    ln(18f, 11.5f)
                    ln(20f, 12.2f)
                    ln(20f, 16f)
                    close()
                }
                drawPath(car, white)
                drawCircle(C.signBlue, 2.2f * s, p(8f, 16.5f))
                drawCircle(C.signBlue, 2.2f * s, p(16.5f, 16.5f))
                drawCircle(white, 1.5f * s, p(8f, 16.5f))
                drawCircle(white, 1.5f * s, p(16.5f, 16.5f))
            }
            "centre" -> {
                // the town centre sign: a ring round a dot
                drawCircle(white, 8.5f * s, p(12f, 12f), style = Stroke(2.4f * s))
                drawCircle(white, 3.2f * s, p(12f, 12f))
            }
            "parking" -> {
                square(o, s, C.signBlue, white)
                val pp = Path().apply {
                    mv(9f, 19f)
                    ln(9f, 5.5f)
                    ln(13f, 5.5f)
                    cu(17.5f, 5.5f, 17.5f, 13f, 13f, 13f)
                    ln(9f, 13f)
                }
                drawPath(pp, white, style = Stroke(2.6f * s, cap = StrokeCap.Butt, join = StrokeJoin.Round))
            }
            "hospital" -> {
                // a red cross on white
                square(o, s, Color.White, Color.White)
                drawRect(SymbolRed, p(10f, 5f), Size(4f * s, 14f * s))
                drawRect(SymbolRed, p(5f, 10f), Size(14f * s, 4f * s))
            }
            "stadium" -> {
                // a stadium from above: an oval ring round the pitch
                drawOval(white, p(2f, 5f), Size(20f * s, 14f * s), style = Stroke(2.2f * s))
                drawRect(white, p(8f, 9.5f), Size(8f * s, 5f * s), style = Stroke(1.5f * s))
                drawLine(white, p(12f, 9.5f), p(12f, 14.5f), 1.2f * s)
            }
        }
    }
}

/** A rounded square filling the 24-unit box, with a thin border (as on the blue signs). */
private fun DrawScope.square(o: Offset, s: Float, fill: Color, border: Color) {
    drawRoundRect(fill, o + Offset(1f * s, 1f * s), Size(22f * s, 22f * s), CornerRadius(3f * s))
    drawRoundRect(border, o + Offset(1f * s, 1f * s), Size(22f * s, 22f * s), CornerRadius(3f * s), style = Stroke(1.2f * s))
}
