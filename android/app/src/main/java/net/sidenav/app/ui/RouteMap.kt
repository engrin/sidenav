package net.sidenav.app.ui

import android.content.Context
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Path
import android.graphics.PointF
import android.os.SystemClock
import android.util.Log
import android.graphics.Typeface
import android.view.Gravity
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.compose.LocalLifecycleOwner
import net.sidenav.app.BuildConfig
import net.sidenav.app.core.AutoZoom
import net.sidenav.app.core.Format
import net.sidenav.app.core.LatLon
import net.sidenav.app.core.Region
import net.sidenav.app.core.Route
import net.sidenav.app.core.Traffic
import kotlin.math.abs
import org.json.JSONArray
import org.json.JSONObject
import org.maplibre.android.MapLibre
import org.maplibre.android.camera.CameraPosition
import org.maplibre.android.camera.CameraUpdateFactory
import org.maplibre.android.geometry.LatLng
import org.maplibre.android.geometry.LatLngBounds
import org.maplibre.android.gestures.MoveGestureDetector
import org.maplibre.android.gestures.StandardScaleGestureDetector
import org.maplibre.android.maps.MapLibreMap
import org.maplibre.android.maps.MapView
import org.maplibre.android.maps.Style
import org.maplibre.android.style.layers.CircleLayer
import org.maplibre.android.style.layers.LineLayer
import org.maplibre.android.style.layers.SymbolLayer
import org.maplibre.android.style.layers.Property
import org.maplibre.android.style.layers.PropertyFactory.circleColor
import org.maplibre.android.style.layers.PropertyFactory.circleRadius
import org.maplibre.android.style.layers.PropertyFactory.circleStrokeColor
import org.maplibre.android.style.layers.PropertyFactory.circleStrokeWidth
import org.maplibre.android.style.layers.PropertyFactory.iconAllowOverlap
import org.maplibre.android.style.layers.PropertyFactory.iconIgnorePlacement
import org.maplibre.android.style.layers.PropertyFactory.iconImage
import org.maplibre.android.style.layers.PropertyFactory.iconPitchAlignment
import org.maplibre.android.style.layers.PropertyFactory.iconRotate
import org.maplibre.android.style.layers.PropertyFactory.iconRotationAlignment
import org.maplibre.android.style.layers.PropertyFactory.lineCap
import org.maplibre.android.style.layers.PropertyFactory.lineColor
import org.maplibre.android.style.layers.PropertyFactory.lineJoin
import org.maplibre.android.style.layers.PropertyFactory.lineWidth
import org.maplibre.android.style.sources.GeoJsonSource

/**
 * While driving: where the car is, the direction it faces, its speed (m/s), the camera's direction ([view], turning
 * into the next piece of the route ahead of the car), and the next manoeuvre ([next] its step index, [toNext] metres).
 */
data class Follow(
    val at: LatLon,
    val bearing: Double,
    val speed: Double,
    val view: Double = bearing,
    val next: Int = 0,
    val toNext: Double = Double.MAX_VALUE,
)

/** The driving camera's state between fixes (not Compose state: changed by map listeners and the fix effect). */
private class Cam {
    val zoom = AutoZoom()
    var fixAt = 0L
    var last: Follow? = null
    /** The camera is on the car (a follow step ran): the arrow is drawn at the camera's target, moving with it. */
    var locked = false
    /** Until then (elapsedRealtime): not following (the user moved the map) or keeping the user's zoom. */
    var panUntil = 0L
    var zoomUntil = 0L
    /** A finger gesture is in progress. */
    var gesture = false
    var listening = false
    var style: Style? = null
}

/**
 * The region's offline map (Protomaps PMTiles, if present) with the route and the destination on top, [dark] or
 * light. With [follow] the map follows the car, turned to its direction and tilted, the car shown as an arrow; else it
 * shows the whole route.
 */
@Composable
fun RouteMap(
    region: Region,
    route: Route?,
    dest: LatLon,
    dark: Boolean,
    modifier: Modifier = Modifier,
    follow: Follow? = null,
    /** Jams on the route (live traffic), drawn red over it. */
    jams: List<List<LatLon>> = emptyList(),
    /** While set (with [follow]): the camera shows these points (the rest of the route) instead of following the car. */
    overview: List<LatLon>? = null,
    /** With [follow]: the compass sits at the right edge this far above the bottom (else MapLibre's top right). */
    compassBottom: Dp? = null,
    /** With [follow]: the car stays at least this far above the bottom (clear of the overlays there). */
    carBottom: Dp = 0.dp,
) {
    val density = LocalDensity.current
    val context = LocalContext.current
    val mapView = remember {
        MapLibre.getInstance(context)
        MapLibre.setConnected(false) // offline: never try to fetch tiles, styles or fonts
        MapView(context).apply { onCreate(null) }
    }
    var style by remember { mutableStateOf<Style?>(null) }
    var fitted by remember { mutableStateOf<Route?>(null) } // the route the camera was fitted to
    val cam = remember { Cam() }
    val carClear = with(density) { carBottom.toPx() }

    val lifecycle = LocalLifecycleOwner.current.lifecycle
    DisposableEffect(lifecycle) {
        val observer = LifecycleEventObserver { _, e ->
            when (e) {
                Lifecycle.Event.ON_START -> mapView.onStart()
                Lifecycle.Event.ON_RESUME -> mapView.onResume()
                Lifecycle.Event.ON_PAUSE -> mapView.onPause()
                Lifecycle.Event.ON_STOP -> mapView.onStop()
                else -> {}
            }
        }
        lifecycle.addObserver(observer)
        onDispose {
            lifecycle.removeObserver(observer)
            mapView.onDestroy()
        }
    }

    LaunchedEffect(region) {
        mapView.getMapAsync { map ->
            map.uiSettings.isLogoEnabled = false
            map.uiSettings.isAttributionEnabled = false // shown below as text, always visible
            map.uiSettings.isRotateGesturesEnabled = false
            if (compassBottom != null) with(density) {
                map.uiSettings.compassGravity = Gravity.BOTTOM or Gravity.END
                map.uiSettings.setCompassMargins(0, 0, 20.dp.roundToPx(), compassBottom.roundToPx())
            }
            map.cameraPosition = CameraPosition.Builder().target(LatLng(dest.lat, dest.lon)).zoom(14.0).build()
        }
    }

    // a new style (light / dark) drops the layers added here: they are added again, the camera stays
    LaunchedEffect(region, dark) {
        style = null // the old one is invalid once the new one loads
        mapView.getMapAsync { map ->
            val builder = Style.Builder().fromJson(MapStyle.json(context, region, dark))
            poiIcons(context.resources.displayMetrics.density).forEach { (id, b) -> builder.withImage(id, b) }
            map.setStyle(builder) { st ->
                st.addSource(GeoJsonSource(ROUTE, EMPTY))
                st.addSource(GeoJsonSource(JAMS, EMPTY))
                st.addSource(GeoJsonSource(DEST, EMPTY))
                // the route under the labels (street names stay readable on it), the destination and the car on top
                val below = MapStyle.FIRST_LABEL.takeIf { st.getLayer(it) != null }
                for (layer in listOf(
                    LineLayer("route-casing", ROUTE).withProperties(
                        lineColor("#0b0e13"), lineWidth(11f), lineCap(Property.LINE_CAP_ROUND), lineJoin(Property.LINE_JOIN_ROUND)),
                    LineLayer("route-line", ROUTE).withProperties(
                        lineColor("#3da5ff"), lineWidth(7f), lineCap(Property.LINE_CAP_ROUND), lineJoin(Property.LINE_JOIN_ROUND)),
                    LineLayer("jam-line", JAMS).withProperties(
                        lineColor("#ff3b30"), lineWidth(7f), lineCap(Property.LINE_CAP_ROUND), lineJoin(Property.LINE_JOIN_ROUND)),
                )) if (below != null) st.addLayerBelow(layer, below) else st.addLayer(layer)
                st.addLayer(CircleLayer("dest-point", DEST).withProperties(
                    circleColor("#ffb020"), circleRadius(8f), circleStrokeColor("#0b0e13"), circleStrokeWidth(3f)))
                st.addImage(ME, arrowBitmap())
                st.addSource(GeoJsonSource(ME, EMPTY))
                st.addLayer(SymbolLayer(ME, ME).withProperties(
                    iconImage(ME), iconRotationAlignment(Property.ICON_ROTATION_ALIGNMENT_MAP),
                    // always shown; labels make room for it
                    iconPitchAlignment(Property.ICON_PITCH_ALIGNMENT_MAP), iconAllowOverlap(true), iconIgnorePlacement(false)))
                style = st
                cam.style = st
                cam.locked = false // the arrow is placed again with the next fix
            }
        }
    }

    LaunchedEffect(style, route, dest) {
        val st = style ?: return@LaunchedEffect
        st.getSourceAs<GeoJsonSource>(ROUTE)?.setGeoJson(route?.let { lineJson(it.geometry) } ?: EMPTY)
        st.getSourceAs<GeoJsonSource>(DEST)?.setGeoJson(pointJson(dest))
        val pts = route?.geometry.orEmpty()
        if (follow == null && pts.size >= 2 && fitted != route) {
            fitted = route
            val b = LatLngBounds.Builder()
            pts.forEach { b.include(LatLng(it.lat, it.lon)) }
            mapView.getMapAsync { it.moveCamera(CameraUpdateFactory.newLatLngBounds(b.build(), 80)) }
        }
    }

    LaunchedEffect(style, jams) {
        style?.getSourceAs<GeoJsonSource>(JAMS)?.setGeoJson(if (jams.isEmpty()) EMPTY else linesJson(jams))
    }

    // the overview: north up, flat, the rest of the route between the manoeuvre card and the bottom bar
    LaunchedEffect(style, overview) {
        val pts = overview ?: return@LaunchedEffect
        if (style == null || pts.distinct().size < 2) return@LaunchedEffect
        val b = LatLngBounds.Builder()
        pts.forEach { b.include(LatLng(it.lat, it.lon)) }
        val (side, top, bottom) = with(density) { Triple(90.dp.roundToPx(), 250.dp.roundToPx(), 150.dp.roundToPx()) }
        cam.locked = false
        mapView.getMapAsync {
            it.animateCamera(CameraUpdateFactory.newLatLngBounds(b.build(), 0.0, 0.0, side, top, side, bottom), 900)
        }
    }

    LaunchedEffect(style, follow, overview == null) {
        style ?: return@LaunchedEffect
        val f = follow ?: return@LaunchedEffect
        val now = SystemClock.elapsedRealtime()
        val fresh = f != cam.last // else only the overview started or ended
        val dt = if (cam.fixAt == 0L) 1.0 else (now - cam.fixAt) / 1000.0
        if (fresh) {
            cam.last = f
            cam.fixAt = now
        }
        mapView.getMapAsync { map ->
            if (!cam.listening) {
                cam.listening = true
                listenToGestures(map, cam)
            }
            val w = mapView.width.toFloat()
            val h = mapView.height.toFloat()
            // the car low on the map, so it shows the road ahead; the target sits in the middle of the padded area
            val carY = minOf(h * CAR_Y, h - carClear)
            val top = (2 * carY - h).toDouble().coerceAtLeast(0.0)
            val now0 = map.cameraPosition
            if (fresh) {
                // how far ahead the map shows now, where the look-ahead should end (only in the driving view)
                val pad = now0.padding
                if (cam.locked && abs(now0.tilt - TILT) < 0.5 && pad != null && abs(pad[1] - top) < 2 && h > 0) {
                    val car = map.projection.fromScreenLocation(PointF(w / 2, carY))
                    val ahead = map.projection.fromScreenLocation(PointF(w / 2, h * AHEAD_Y))
                    cam.zoom.measured(now0.zoom, Format.metres(LatLon(car.latitude, car.longitude), LatLon(ahead.latitude, ahead.longitude)))
                }
                cam.zoom.update(f.speed, dt, f.next, f.toNext)
                if (now < cam.zoomUntil) cam.zoom.set(now0.zoom) // the user's zoom, kept for a while
                if (BuildConfig.DEBUG) {
                    Log.d("AutoZoom", "v=%.1f vs=%.1f D=%.0f next=%d toNext=%.0f zt=%.2f z=%.2f cam=%.2f".format(
                        java.util.Locale.ROOT, f.speed, cam.zoom.speed, cam.zoom.lookAhead, f.next,
                        f.toNext.coerceAtMost(99999.0), cam.zoom.target, cam.zoom.zoom, now0.zoom))
                }
            }
            if (overview != null || now < cam.panUntil || cam.gesture) {
                cam.locked = false
                cam.style?.let { showCar(it, f.at, f.bearing) }
                return@getMapAsync
            }
            val pos = CameraPosition.Builder().target(LatLng(f.at.lat, f.at.lon)).bearing(f.view).tilt(TILT)
                .zoom(cam.zoom.zoom).padding(0.0, top, 0.0, 0.0).build()
            if (cam.locked) {
                // linear, as long as fixes come, so the camera glides on without a pulse each second
                val ms = (dt * 1000 + 100).toInt().coerceIn(300, 2500)
                map.easeCamera(CameraUpdateFactory.newCameraPosition(pos), ms, false)
            } else {
                // back to the car (start, after the overview or the user moving the map): one eased move
                cam.style?.let { showCar(it, f.at, f.view) }
                map.easeCamera(CameraUpdateFactory.newCameraPosition(pos), 1000, true, object : MapLibreMap.CancelableCallback {
                    override fun onCancel() {}
                    override fun onFinish() {
                        if (!cam.gesture && SystemClock.elapsedRealtime() >= cam.panUntil) cam.locked = true
                    }
                })
            }
        }
    }

    Box(modifier) {
        AndroidView(factory = { mapView }, modifier = Modifier.fillMaxSize())
        // ODbL: the attribution stays visible on every map; the traffic source while jams are shown
        Text(
            if (jams.isEmpty()) "© OpenStreetMap" else "© OpenStreetMap\n${Traffic.CREDIT}",
            Modifier.align(Alignment.BottomEnd).background(C.bg.copy(alpha = 0.7f)).padding(horizontal = 6.dp, vertical = 2.dp),
            fontSize = 11.sp,
            color = C.muted,
        )
    }
}

private const val ROUTE = "route"
/** The driving view: tilt, the car's height on the map (share from the top) and where the look-ahead ends. */
private const val TILT = 50.0
private const val CAR_Y = 0.78f
private const val AHEAD_Y = 0.3f
/** After the user zooms or moves the map: keep the zoom / stop following this long. */
private const val PAUSE_MS = 15_000L

private fun showCar(st: Style, at: LatLon, bearing: Double) {
    st.getSourceAs<GeoJsonSource>(ME)?.setGeoJson(pointJson(at))
    st.getLayerAs<SymbolLayer>(ME)?.setProperties(iconRotate(bearing.toFloat()))
}

/**
 * The user's gestures while driving: a pinch (or double tap) keeps the user's zoom for [PAUSE_MS] while the map
 * follows on; moving the map with one finger stops following for as long. While the camera is on the car, the arrow
 * is drawn at the camera's target, so it moves with the camera between fixes.
 */
private fun listenToGestures(map: MapLibreMap, cam: Cam) {
    map.addOnCameraMoveStartedListener { reason ->
        if (reason == MapLibreMap.OnCameraMoveStartedListener.REASON_API_GESTURE) {
            cam.locked = false
            cam.zoomUntil = SystemClock.elapsedRealtime() + PAUSE_MS
            cam.last?.let { f -> cam.style?.let { showCar(it, f.at, f.bearing) } }
        }
    }
    map.addOnScaleListener(object : MapLibreMap.OnScaleListener {
        override fun onScaleBegin(d: StandardScaleGestureDetector) {
            cam.gesture = true
            cam.locked = false
            cam.zoomUntil = SystemClock.elapsedRealtime() + PAUSE_MS
        }
        override fun onScale(d: StandardScaleGestureDetector) {}
        override fun onScaleEnd(d: StandardScaleGestureDetector) {
            cam.gesture = false
            cam.zoomUntil = SystemClock.elapsedRealtime() + PAUSE_MS
        }
    })
    map.addOnMoveListener(object : MapLibreMap.OnMoveListener {
        override fun onMoveBegin(d: MoveGestureDetector) {
            cam.gesture = true
            cam.locked = false
            // two fingers: part of a pinch, the map follows on at the user's zoom
            if (d.pointersCount < 2) cam.panUntil = SystemClock.elapsedRealtime() + PAUSE_MS
        }
        override fun onMove(d: MoveGestureDetector) {}
        override fun onMoveEnd(d: MoveGestureDetector) {
            cam.gesture = false
            if (cam.panUntil > SystemClock.elapsedRealtime()) cam.panUntil = SystemClock.elapsedRealtime() + PAUSE_MS
        }
    })
    map.addOnCameraMoveListener {
        if (!cam.locked) return@addOnCameraMoveListener
        val st = cam.style ?: return@addOnCameraMoveListener
        val p = map.cameraPosition
        val t = p.target ?: return@addOnCameraMoveListener
        // the arrow along the camera's direction: on the car's spot, pointing up the screen
        showCar(st, LatLon(t.latitude, t.longitude), p.bearing)
    }
}
private const val DEST = "dest"
private const val JAMS = "jams"
private const val ME = "me"

/**
 * The car: a white arrow with a blue edge, pointing up (the symbol layer turns it to the direction of travel). Drawn on
 * a 72 px grid and scaled by 1.5, so it is 108 px, centred in the bitmap (the symbol's anchor).
 */
private fun arrowBitmap(): Bitmap {
    val scale = 1.5f
    val n = 72
    val b = Bitmap.createBitmap((n * scale).toInt(), (n * scale).toInt(), Bitmap.Config.ARGB_8888)
    val c = Canvas(b)
    c.scale(scale, scale)
    val path = Path().apply {
        moveTo(n / 2f, 6f)
        lineTo(n - 12f, n - 8f)
        lineTo(n / 2f, n - 22f)
        lineTo(12f, n - 8f)
        close()
    }
    c.drawPath(path, Paint(Paint.ANTI_ALIAS_FLAG).apply { color = 0xFF0B0E13.toInt(); style = Paint.Style.STROKE; strokeWidth = 10f; strokeJoin = Paint.Join.ROUND })
    c.drawPath(path, Paint(Paint.ANTI_ALIAS_FLAG).apply { color = 0xFFEEF2F6.toInt() })
    c.drawPath(path, Paint(Paint.ANTI_ALIAS_FLAG).apply { color = 0xFF3DA5FF.toInt(); style = Paint.Style.STROKE; strokeWidth = 4f; strokeJoin = Paint.Join.ROUND })
    return b
}
/**
 * Icons for the driving-relevant POIs in the style (`poi-<kind>`): a white symbol on a slate rounded square, [d] the
 * screen density (the bitmap's density makes it 22 dp).
 */
private fun poiIcons(d: Float): List<Pair<String, Bitmap>> {
    fun icon(draw: Canvas.(Paint) -> Unit): Bitmap {
        val n = (22 * d).toInt()
        val b = Bitmap.createBitmap(n, n, Bitmap.Config.ARGB_8888)
        val c = Canvas(b)
        val p = Paint(Paint.ANTI_ALIAS_FLAG)
        c.scale(n / 24f, n / 24f) // drawn on a 24 × 24 grid
        p.color = 0xFFEEF2F6.toInt()
        c.drawRoundRect(0.5f, 0.5f, 23.5f, 23.5f, 5f, 5f, p)
        p.color = 0xFF4A5665.toInt()
        c.drawRoundRect(2f, 2f, 22f, 22f, 4f, 4f, p)
        p.color = 0xFFFFFFFF.toInt()
        c.draw(p)
        return b
    }
    return listOf(
        "poi-fuel" to icon { p ->
            drawRoundRect(6f, 5f, 14f, 19f, 1.5f, 1.5f, p) // pump
            p.color = 0xFF4A5665.toInt()
            drawRect(7.5f, 7f, 12.5f, 10.5f, p) // its display
            p.color = 0xFFFFFFFF.toInt()
            p.style = Paint.Style.STROKE
            p.strokeWidth = 1.6f
            drawPath(Path().apply { moveTo(14f, 9f); lineTo(17f, 11f); lineTo(17f, 16f); lineTo(18.5f, 16f); lineTo(18.5f, 9f) }, p) // hose
        },
        "poi-charging_station" to icon { p ->
            drawPath(Path().apply {
                moveTo(13.5f, 4f); lineTo(7f, 13.5f); lineTo(11.5f, 13.5f); lineTo(10.5f, 20f); lineTo(17f, 10.5f)
                lineTo(12.5f, 10.5f); close()
            }, p)
        },
        "poi-parking" to icon { p ->
            p.typeface = Typeface.DEFAULT_BOLD
            p.textSize = 17f
            p.textAlign = Paint.Align.CENTER
            drawText("P", 12f, 18f, p)
        },
        "poi-supermarket" to icon { p ->
            drawPath(Path().apply { moveTo(5f, 7f); lineTo(19f, 7f); lineTo(17.5f, 14f); lineTo(7.5f, 14f); close() }, p) // basket
            p.style = Paint.Style.STROKE
            p.strokeWidth = 1.5f
            drawLine(3.5f, 5f, 7.5f, 15.5f, p) // handle side
            drawLine(7.5f, 15.5f, 17.5f, 15.5f, p)
            p.style = Paint.Style.FILL
            drawCircle(9f, 18.5f, 1.6f, p)
            drawCircle(16f, 18.5f, 1.6f, p)
        },
    )
}

private const val EMPTY = """{"type":"FeatureCollection","features":[]}"""

private fun lineJson(pts: List<LatLon>): String {
    val coords = JSONArray()
    pts.forEach { coords.put(JSONArray().put(it.lon).put(it.lat)) }
    return JSONObject().put("type", "Feature").put("properties", JSONObject())
        .put("geometry", JSONObject().put("type", "LineString").put("coordinates", coords)).toString()
}

private fun linesJson(lines: List<List<LatLon>>): String {
    val coords = JSONArray()
    lines.forEach { l -> coords.put(JSONArray().apply { l.forEach { put(JSONArray().put(it.lon).put(it.lat)) } }) }
    return JSONObject().put("type", "Feature").put("properties", JSONObject())
        .put("geometry", JSONObject().put("type", "MultiLineString").put("coordinates", coords)).toString()
}

private fun pointJson(p: LatLon): String =
    JSONObject().put("type", "Feature").put("properties", JSONObject())
        .put("geometry", JSONObject().put("type", "Point").put("coordinates", JSONArray().put(p.lon).put(p.lat))).toString()

/** The driving style (assets/map/dark.json or light.json) pointed at the region's PMTiles file; without one, an empty map. */
object MapStyle {
    /** The lowest label layer; the route goes below it. */
    const val FIRST_LABEL = "labels-roads-minor"

    fun json(c: Context, r: Region, dark: Boolean): String {
        val pm = r.pmtiles ?: return """{"version":8,"sources":{},"layers":[{"id":"bg","type":"background","paint":{"background-color":"${if (dark) "#11161d" else "#e2dfda"}"}}]}"""
        val template = c.assets.open(if (dark) "map/dark.json" else "map/light.json").bufferedReader().use { it.readText() }
        return template.replace("{PMTILES}", "pmtiles://file://" + pm.absolutePath)
    }
}
