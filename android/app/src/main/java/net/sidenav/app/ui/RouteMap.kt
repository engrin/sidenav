package net.sidenav.app.ui

import android.content.Context
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Path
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
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.compose.LocalLifecycleOwner
import net.sidenav.app.core.LatLon
import net.sidenav.app.core.Region
import net.sidenav.app.core.Route
import org.json.JSONArray
import org.json.JSONObject
import org.maplibre.android.MapLibre
import org.maplibre.android.camera.CameraPosition
import org.maplibre.android.camera.CameraUpdateFactory
import org.maplibre.android.geometry.LatLng
import org.maplibre.android.geometry.LatLngBounds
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

/** While driving: where the car is, the direction it faces, its speed (m/s, for the zoom). */
data class Follow(val at: LatLon, val bearing: Double, val speed: Double)

/**
 * The region's offline map (Protomaps PMTiles, if present) with the route and the destination on top. With [follow]
 * the map follows the car, turned to its direction and tilted, the car shown as an arrow; else it shows the whole
 * route.
 */
@Composable
fun RouteMap(region: Region, route: Route?, dest: LatLon, modifier: Modifier = Modifier, follow: Follow? = null) {
    val context = LocalContext.current
    val mapView = remember {
        MapLibre.getInstance(context)
        MapLibre.setConnected(false) // offline: never try to fetch tiles, styles or fonts
        MapView(context).apply { onCreate(null) }
    }
    var style by remember { mutableStateOf<Style?>(null) }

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
            map.cameraPosition = CameraPosition.Builder().target(LatLng(dest.lat, dest.lon)).zoom(14.0).build()
            map.setStyle(Style.Builder().fromJson(MapStyle.json(context, region))) { st ->
                st.addSource(GeoJsonSource(ROUTE, EMPTY))
                st.addSource(GeoJsonSource(DEST, EMPTY))
                st.addLayer(LineLayer("route-casing", ROUTE).withProperties(
                    lineColor("#0b0e13"), lineWidth(11f), lineCap(Property.LINE_CAP_ROUND), lineJoin(Property.LINE_JOIN_ROUND)))
                st.addLayer(LineLayer("route-line", ROUTE).withProperties(
                    lineColor("#3da5ff"), lineWidth(7f), lineCap(Property.LINE_CAP_ROUND), lineJoin(Property.LINE_JOIN_ROUND)))
                st.addLayer(CircleLayer("dest-point", DEST).withProperties(
                    circleColor("#ffb020"), circleRadius(8f), circleStrokeColor("#0b0e13"), circleStrokeWidth(3f)))
                st.addImage(ME, arrowBitmap())
                st.addSource(GeoJsonSource(ME, EMPTY))
                st.addLayer(SymbolLayer(ME, ME).withProperties(
                    iconImage(ME), iconRotationAlignment(Property.ICON_ROTATION_ALIGNMENT_MAP),
                    iconPitchAlignment(Property.ICON_PITCH_ALIGNMENT_MAP), iconAllowOverlap(true), iconIgnorePlacement(true)))
                style = st
            }
        }
    }

    LaunchedEffect(style, route, dest) {
        val st = style ?: return@LaunchedEffect
        st.getSourceAs<GeoJsonSource>(ROUTE)?.setGeoJson(route?.let { lineJson(it.geometry) } ?: EMPTY)
        st.getSourceAs<GeoJsonSource>(DEST)?.setGeoJson(pointJson(dest))
        val pts = route?.geometry.orEmpty()
        if (follow == null && pts.size >= 2) {
            val b = LatLngBounds.Builder()
            pts.forEach { b.include(LatLng(it.lat, it.lon)) }
            mapView.getMapAsync { it.moveCamera(CameraUpdateFactory.newLatLngBounds(b.build(), 80)) }
        }
    }

    LaunchedEffect(style, follow) {
        val st = style ?: return@LaunchedEffect
        val f = follow ?: return@LaunchedEffect
        st.getSourceAs<GeoJsonSource>(ME)?.setGeoJson(pointJson(f.at))
        st.getLayerAs<SymbolLayer>(ME)?.setProperties(iconRotate(f.bearing.toFloat()))
        val zoom = when {
            f.speed > 22 -> 15.0 // motorway: see further ahead
            f.speed > 14 -> 16.0
            else -> 17.0
        }
        // the car in the lower third, so more of the road ahead is visible
        val top = mapView.height * 0.45
        val cam = CameraPosition.Builder().target(LatLng(f.at.lat, f.at.lon)).bearing(f.bearing).tilt(50.0).zoom(zoom)
            .padding(0.0, top, 0.0, 0.0).build()
        mapView.getMapAsync { it.animateCamera(CameraUpdateFactory.newCameraPosition(cam), 900) }
    }

    Box(modifier) {
        AndroidView(factory = { mapView }, modifier = Modifier.fillMaxSize())
        // ODbL: the attribution stays visible on every map
        Text(
            "© OpenStreetMap",
            Modifier.align(Alignment.BottomEnd).background(C.bg.copy(alpha = 0.7f)).padding(horizontal = 6.dp, vertical = 2.dp),
            fontSize = 11.sp,
            color = C.muted,
        )
    }
}

private const val ROUTE = "route"
private const val DEST = "dest"
private const val ME = "me"

/** The car: a white arrow with a blue edge, pointing up (the symbol layer turns it to the direction of travel). */
private fun arrowBitmap(): Bitmap {
    val n = 72
    val b = Bitmap.createBitmap(n, n, Bitmap.Config.ARGB_8888)
    val c = Canvas(b)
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
private const val EMPTY = """{"type":"FeatureCollection","features":[]}"""

private fun lineJson(pts: List<LatLon>): String {
    val coords = JSONArray()
    pts.forEach { coords.put(JSONArray().put(it.lon).put(it.lat)) }
    return JSONObject().put("type", "Feature").put("properties", JSONObject())
        .put("geometry", JSONObject().put("type", "LineString").put("coordinates", coords)).toString()
}

private fun pointJson(p: LatLon): String =
    JSONObject().put("type", "Feature").put("properties", JSONObject())
        .put("geometry", JSONObject().put("type", "Point").put("coordinates", JSONArray().put(p.lon).put(p.lat))).toString()

/** The dark driving style (assets/map/dark.json) pointed at the region's PMTiles file; without one, an empty map. */
object MapStyle {
    fun json(c: Context, r: Region): String {
        val pm = r.pmtiles ?: return """{"version":8,"sources":{},"layers":[{"id":"bg","type":"background","paint":{"background-color":"#11161d"}}]}"""
        val template = c.assets.open("map/dark.json").bufferedReader().use { it.readText() }
        return template.replace("{PMTILES}", "pmtiles://file://" + pm.absolutePath)
    }
}
