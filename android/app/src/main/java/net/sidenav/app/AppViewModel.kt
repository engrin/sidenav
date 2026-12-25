package net.sidenav.app

import android.annotation.SuppressLint
import android.app.Application
import android.content.Context
import android.hardware.Sensor
import android.hardware.SensorEvent
import android.hardware.SensorEventListener
import android.hardware.SensorManager
import android.location.Location
import android.location.LocationListener
import android.location.LocationManager
import android.os.Looper
import android.util.Log
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import net.sidenav.app.core.Corrections
import net.sidenav.app.core.CorrectionsCheck
import net.sidenav.app.core.Destinations
import net.sidenav.app.core.Engine
import net.sidenav.app.core.Fix
import net.sidenav.app.core.Format
import net.sidenav.app.core.NavState
import net.sidenav.app.core.Navigator
import net.sidenav.app.core.Route
import net.sidenav.app.core.Voice
import net.sidenav.app.core.LatLon
import net.sidenav.app.core.MapMode
import net.sidenav.app.core.MapTheme
import net.sidenav.app.core.Optimize
import net.sidenav.app.core.OverSpeed
import net.sidenav.app.core.Place
import net.sidenav.app.core.Region
import net.sidenav.app.core.Reroute
import net.sidenav.app.core.RerouteCause
import net.sidenav.app.core.RouteRequest
import net.sidenav.app.core.RouteResult
import net.sidenav.app.core.Saved
import net.sidenav.app.core.Side
import net.sidenav.app.core.SpeedLimit
import net.sidenav.app.core.LocalTraffic
import net.sidenav.app.core.Traffic
import net.sidenav.app.core.TrafficEvent
import java.io.File
import kotlin.math.roundToInt

/** Where the region files live: the app's own folder on shared storage, reachable over USB and `adb push`. */
fun dataDir(c: Context): File = c.getExternalFilesDir(null) ?: c.filesDir

sealed interface Data {
    data object Loading : Data
    /** No region in [dir]: the screen explains how to copy the files there. */
    data class Missing(val dir: File) : Data
    data class Failed(val message: String) : Data
    data class Ready(val region: Region) : Data
}

data class UiState(
    val data: Data = Data.Loading,
    val position: LatLon? = null,
    /** GPS bearing while moving, for the start direction. */
    val heading: Double? = null,
    val query: String = "",
    val results: List<Place> = emptyList(),
    val destination: Place? = null,
    /** Start picked by hand; null = the phone's GPS position. */
    val start: Place? = null,
    /** The search field is picking the start, not the destination. */
    val editingStart: Boolean = false,
    val startQuery: String = "",
    val side: Side = Side.RIGHT,
    val optimize: Optimize = Optimize.TIME,
    /** Both routes, so the overview can show time and distance of each (Schnellste / Kürzeste). */
    val routes: Map<Optimize, RouteResult> = emptyMap(),
    val routing: Boolean = false,
    /** Favourites and recent destinations, shown while the search field is empty. */
    val saved: Destinations = Destinations(),
    /** Points of [saved] that lie outside the open region (search knows nothing within 500 m). */
    val offMap: Set<LatLon> = emptySet(),
)

/** Korrekturen screen: the file being edited, its check against the region, and loading it from a web address. */
data class CorrectionsUi(
    val text: String = "",
    /** The text as saved on the phone; [text] differs while there are unsaved edits. */
    val saved: String = "",
    val url: String = "",
    val loadedAt: Long = 0,
    /** Whether routes use the saved file. */
    val enabled: Boolean = true,
    val check: CorrectionsCheck? = null,
    val busy: Boolean = false,
    /** Result of the last load or save, for the user. */
    val message: String? = null,
    val failed: Boolean = false,
)

/** Live traffic ("Verkehrsmeldungen (online)"): the switch and the last data, kept in memory only. */
data class TrafficUi(
    val enabled: Boolean = true,
    /** When the data in use was fetched (ms since 1970); 0 = none. */
    val fetchedAt: Long = 0,
    val events: List<TrafficEvent> = emptyList(),
    /** The last fetch brought nothing (offline): routes are computed without traffic. */
    val failed: Boolean = false,
)

/** A drive in progress ("Fahrt"): the route being followed and where the driver is on it. */
data class NavUi(
    val route: Route,
    val dest: Place,
    val side: Side,
    val optimize: Optimize,
    /** null until the first fix. */
    val state: NavState? = null,
    val rerouting: Boolean = false,
    /** No GPS fix for a few seconds (tunnel, indoors). */
    val gpsLost: Boolean = false,
    /** The route is played instead of GPS, [speedup] times as fast as its average speed. */
    val simulating: Boolean = false,
    val speedup: Int = 1,
    val lastSaid: String? = null,
    /** The speed limit sign at the position (null: none to show), and whether the driver is too fast for it. */
    val limit: Int? = null,
    val overLimit: Boolean = false,
    /** The town at the position (reverse search), for the street pill; null until known. */
    val town: String? = null,
)

class AppViewModel(app: Application) : AndroidViewModel(app) {
    private val savedPrefs = app.getSharedPreferences("destinations", Context.MODE_PRIVATE)
    private val _state = MutableStateFlow(UiState(saved = Destinations.parse(savedPrefs.getString("json", null))))
    val state: StateFlow<UiState> = _state
    private val _corrections = MutableStateFlow(CorrectionsUi())
    val corrections: StateFlow<CorrectionsUi> = _corrections
    private val store = Corrections(app, File(dataDir(app), "corrections.toml"))
    private var engine: Engine? = null
    private var searchJob: Job? = null
    private var checkJob: Job? = null

    private val _nav = MutableStateFlow<NavUi?>(null)
    val nav: StateFlow<NavUi?> = _nav
    val voice = Voice(app)
    private val voicePrefs = app.getSharedPreferences("voice", Context.MODE_PRIVATE)
    private val _voiceOn = MutableStateFlow(voicePrefs.getBoolean("on", true))
    val voiceOn: StateFlow<Boolean> = _voiceOn
    private val _lanesOn = MutableStateFlow(voicePrefs.getBoolean("lanes", true))
    val lanesOn: StateFlow<Boolean> = _lanesOn
    private var navigator: Navigator? = null
    private var overSpeed = OverSpeed()
    private var navJobs: List<Job> = emptyList()
    private var lastFixAt = 0L
    private var lastMoveAt = 0L // last fix or coasting step
    private var lastReroute = 0L
    private var lastRerouteSaid = 0L // when "Route wurde neu berechnet" was last said
    private var lastFix: Fix? = null
    private var townAt: LatLon? = null // where the town was last looked up
    private var townJob: Job? = null

    private val trafficPrefs = app.getSharedPreferences("traffic", Context.MODE_PRIVATE)
    private val _traffic = MutableStateFlow(TrafficUi(enabled = trafficPrefs.getBoolean("on", true)))
    val traffic: StateFlow<TrafficUi> = _traffic
    private var trafficAnswers: String? = null // the answers in use, handed to the engine again when it reopens
    private var roads: List<String>? = null // the region's motorways

    private val theme = MapTheme()
    private val mapPrefs = app.getSharedPreferences("map", Context.MODE_PRIVATE)
    private val _mapMode = MutableStateFlow(MapMode.of(mapPrefs.getString("mode", null)))
    /** Automatisch, Hell or Dunkel (Menü → Karte). */
    val mapMode: StateFlow<MapMode> = _mapMode
    private val _mapDark = MutableStateFlow(
        if (_mapMode.value == MapMode.AUTO) theme.update(System.currentTimeMillis(), null, null, false) else _mapMode.value == MapMode.DARK,
    )
    /** The map's look: dark at night, in tunnels and while it is dark around the phone (core/MapTheme.kt), or as chosen. */
    val mapDark: StateFlow<Boolean> = _mapDark
    private var lux: Float? = null
    private var themeJob: Job? = null
    private var themeShown = false // between startMapTheme and stopMapTheme
    private val lightListener = object : SensorEventListener {
        override fun onSensorChanged(e: SensorEvent) {
            lux = e.values[0]
        }

        override fun onAccuracyChanged(s: Sensor?, accuracy: Int) {}
    }

    init {
        loadRegion()
    }

    fun loadRegion() {
        _state.update { it.copy(data = Data.Loading) }
        viewModelScope.launch {
            val dir = dataDir(getApplication())
            val data = withContext(Dispatchers.IO) {
                val region = Region.find(dir) ?: return@withContext Data.Missing(dir)
                try {
                    engine?.close()
                    roads = null
                    engine = Engine.open(region, store.enabled).also { e ->
                        trafficAnswers?.takeIf { _traffic.value.enabled }?.let { runCatching { e.setTraffic(it) } }
                    }
                    Data.Ready(region)
                } catch (e: Exception) {
                    Data.Failed(e.message ?: e.toString())
                }
            }
            _state.update { it.copy(data = data) }
            checkOffMap()
        }
    }

    /** Search as the user types (destination, or the start while picking it); earlier searches are dropped. */
    fun query(text: String) {
        val picking = _state.value.editingStart
        _state.update { if (picking) it.copy(startQuery = text) else it.copy(query = text) }
        searchJob?.cancel()
        val e = engine ?: return
        if (text.isBlank()) {
            _state.update { it.copy(results = emptyList()) }
            return
        }
        searchJob = viewModelScope.launch {
            delay(150) // typing
            val st = _state.value
            val near = if (picking) st.position else st.start?.point ?: st.position
            val found = withContext(Dispatchers.Default) { e.search(text, near) }
            _state.update { it.copy(results = found) }
        }
    }

    fun choose(p: Place) = _state.update {
        if (it.editingStart) it.copy(start = p, editingStart = false, results = emptyList(), routes = emptyMap())
        else it.copy(destination = p, routes = emptyMap())
    }

    /** Opens or closes picking the start; closing shows the destination results again. */
    fun editStart(on: Boolean) {
        _state.update { it.copy(editingStart = on, startQuery = "", results = emptyList()) }
        if (!on) query(_state.value.query)
    }

    /** Back to the GPS position as start. */
    fun useGps() {
        _state.update { it.copy(start = null, editingStart = false, results = emptyList(), routes = emptyMap()) }
        query(_state.value.query)
    }

    fun side(s: Side) = _state.update { it.copy(side = s, routes = emptyMap()) }

    fun optimize(o: Optimize) = _state.update { it.copy(optimize = o) }

    /** Computes the fastest and the shortest route from the start picked by hand, or else the GPS position. */
    fun plan() {
        val s = _state.value
        val e = engine ?: return
        val from = s.start?.point ?: s.position ?: return
        val heading = if (s.start == null) s.heading else null // the GPS bearing says nothing about another start
        val to = s.destination ?: return
        _state.update { it.copy(routing = true) }
        viewModelScope.launch {
            refreshTraffic(TRAFFIC_FRESH_MS)
            val routes = withContext(Dispatchers.Default) {
                Optimize.entries.associateWith { o ->
                    e.route(RouteRequest(from, to.point, to.sideFor(s.side), to.targetStreet, o, heading))
                }
            }
            _state.update { it.copy(routes = routes, routing = false) }
            if (routes.values.any { it is RouteResult.Ok }) save(_state.value.saved.visited(Saved(to, s.side)))
        }
    }

    fun back() = _state.update { it.copy(routes = emptyMap()) }

    // ---- favourites and recent destinations (SharedPreferences "destinations", one JSON text)

    /** A favourite or recent tapped: its place and side, and straight to the route. */
    fun goTo(e: Saved) {
        _state.update { it.copy(destination = e.place, side = e.side, routes = emptyMap()) }
        plan()
    }

    /** Stars [p] as [name], or renames the favourite at its place. */
    fun star(p: Place, side: Side, name: String) = save(_state.value.saved.star(Saved(p, side, name)))

    fun unstar(at: LatLon) = save(_state.value.saved.unstar(at))

    fun forget(at: LatLon) = save(_state.value.saved.forget(at))

    private fun save(d: Destinations) {
        _state.update { it.copy(saved = d) }
        savedPrefs.edit().putString("json", d.toJson()).apply()
        checkOffMap()
    }

    /** Marks the saved points the open region does not cover (another region was installed). */
    private fun checkOffMap() {
        val e = engine ?: return
        val points = _state.value.saved.let { it.favourites + it.recents }.map { it.place.point }.toSet()
        viewModelScope.launch {
            val off = withContext(Dispatchers.Default) {
                runCatching { points.filter { e.reverse(it, 1).isEmpty() }.toSet() }.getOrNull() // null: region reopening
            } ?: return@launch
            _state.update { it.copy(offMap = off) }
        }
    }

    // ---- navigation ("Losfahren"): follow the chosen route with GPS, or play it ("Simulieren")

    /** Starts the drive on the route shown; with [simulate] the route is played instead of following GPS. */
    fun startNav(simulate: Boolean) {
        val s = _state.value
        val route = (s.routes[s.optimize] as? RouteResult.Ok)?.route ?: return
        val dest = s.destination ?: return
        stopNav()
        lastFix = null
        townAt = null
        navigator = Navigator(route).also { it.sayLanes = _lanesOn.value }
        overSpeed = OverSpeed()
        _nav.value = NavUi(route, dest, s.side, s.optimize, simulating = simulate)
        lastFixAt = System.currentTimeMillis()
        lastMoveAt = lastFixAt
        NavService.start(getApplication(), dest.label.substringBefore(", "))
        navJobs = listOfNotNull(
            viewModelScope.launch { watchGps() },
            viewModelScope.launch { watchTraffic() },
            if (simulate) viewModelScope.launch { simulate(route) } else null,
        )
    }

    fun stopNav() {
        navJobs.forEach { it.cancel() }
        navJobs = emptyList()
        navigator = null
        if (_nav.value != null) {
            _nav.value = null
            voice.stop()
            NavService.stop(getApplication())
        }
    }

    /** Simulation speed: ×1, ×2, ×4, then ×1 again. */
    fun speedup() = _nav.update { it?.copy(speedup = if (it.speedup >= 4) 1 else it.speedup * 2) }

    fun voiceOn(on: Boolean) {
        _voiceOn.value = on
        voicePrefs.edit().putBoolean("on", on).apply()
        if (!on) voice.stop()
    }

    /** "Fahrspur ansagen": speak the lane advice before a manoeuvre; also for the drive under way. */
    fun lanesOn(on: Boolean) {
        _lanesOn.value = on
        voicePrefs.edit().putBoolean("lanes", on).apply()
        navigator?.sayLanes = on
    }

    fun testVoice() = voice.say("In 300 Metern links abbiegen auf die Plinganserstraße, B elf.", interrupt = true)

    private fun onFix(f: Fix, simulated: Boolean) {
        val n = _nav.value ?: return
        val nav = navigator ?: return
        if (n.simulating != simulated) return
        lastFixAt = System.currentTimeMillis()
        lastMoveAt = lastFixAt
        lastFix = f
        val (st, say) = nav.update(f)
        if (_voiceOn.value) say.forEach { voice.say(it) }
        val (limit, over) = limit(nav, st)
        _nav.update { it?.copy(state = st, gpsLost = false, lastSaid = say.lastOrNull() ?: it.lastSaid, limit = limit, overLimit = over) }
        lookUpTown(st.snapped)
        if (st.arrived) {
            navJobs.forEach { it.cancel() }
            navJobs = emptyList()
            NavService.stop(getApplication())
        } else if (st.offRoute) {
            reroute(f, RerouteCause.OFF_ROUTE)
        }
    }

    /** The town for the street pill: a reverse search, again only after [TOWN_EVERY_M]. */
    private fun lookUpTown(at: LatLon) {
        val e = engine ?: return
        val last = townAt
        if (townJob?.isActive == true || (last != null && Format.metres(last, at) < TOWN_EVERY_M)) return
        townAt = at
        townJob = viewModelScope.launch {
            val city = withContext(Dispatchers.Default) { runCatching { e.reverse(at, 1).firstOrNull()?.city }.getOrNull() }
            if (city != null) _nav.update { it?.copy(town = city) }
        }
    }

    /**
     * Off the route, or a new jam or closure on it: a new one from here, to the same destination and side. A route
     * that differs from the old one is announced ([Reroute.intro], then its first instruction); the same again is not.
     */
    private fun reroute(f: Fix, cause: RerouteCause) {
        val n = _nav.value ?: return
        val e = engine ?: return
        val now = System.currentTimeMillis()
        if (n.rerouting || now - lastReroute < REROUTE_EVERY_MS) return
        lastReroute = now
        _nav.update { it?.copy(rerouting = true) }
        viewModelScope.launch {
            val heading = f.bearing?.takeIf { f.speed > 2 }
            val r = withContext(Dispatchers.Default) {
                runCatching { e.route(RouteRequest(f.at, n.dest.point, n.dest.sideFor(n.side), n.dest.targetStreet, n.optimize, heading)) }.getOrNull()
            }
            if (_nav.value == null) return@launch
            if (r is RouteResult.Ok) {
                val old = navigator
                val intro = Reroute.intro(cause, n.route, n.state?.along ?: 0.0, r.route, System.currentTimeMillis() - lastRerouteSaid)
                if (intro != null) lastRerouteSaid = System.currentTimeMillis()
                if (BuildConfig.DEBUG) Log.d("Reroute", "cause=$cause intro=$intro")
                navigator = Navigator(r.route, announceStart = intro != null, intro = intro, before = old).also { it.sayLanes = _lanesOn.value }
                _nav.update { it?.copy(route = r.route, rerouting = false) }
            } else {
                _nav.update { it?.copy(rerouting = false) }
            }
        }
    }

    // ---- live traffic ("Verkehrsmeldungen (online)")

    /** The switch; off, routes are computed without traffic at once. */
    fun trafficOn(on: Boolean) {
        trafficPrefs.edit().putBoolean("on", on).apply()
        _traffic.value = TrafficUi(enabled = on)
        if (!on) {
            trafficAnswers = null
            val e = engine ?: return
            viewModelScope.launch(Dispatchers.Default) { runCatching { e.setTraffic("[]") } }
        }
    }

    /**
     * Fetches the warnings and closures of the region's motorways unless the data is younger than [maxAgeMs], and
     * hands them to the engine. When nothing comes (offline), the engine routes without traffic, as before.
     */
    private suspend fun refreshTraffic(maxAgeMs: Long) {
        val e = engine ?: return
        val t = _traffic.value
        if (!t.enabled || (t.fetchedAt > 0 && System.currentTimeMillis() - t.fetchedAt < maxAgeMs)) return
        val list = roads ?: withContext(Dispatchers.Default) { runCatching { e.motorways() }.getOrNull() }?.also { roads = it } ?: return
        val answers = withContext(Dispatchers.IO) { LocalTraffic.answers(dataDir(getApplication())) }
            ?: if (list.isEmpty()) null else Traffic.fetch(list, "SideNav/${BuildConfig.VERSION_NAME}")
        val now = System.currentTimeMillis()
        val info = withContext(Dispatchers.Default) { runCatching { e.setTraffic(answers ?: "[]") }.getOrNull() }
        if (!_traffic.value.enabled) { // switched off meanwhile
            withContext(Dispatchers.Default) { runCatching { e.setTraffic("[]") } }
            return
        }
        trafficAnswers = answers.takeIf { info != null }
        _traffic.update {
            if (answers == null || info == null) it.copy(fetchedAt = 0, events = emptyList(), failed = true)
            else it.copy(fetchedAt = now, events = info.events, failed = false)
        }
    }

    /** While driving: new traffic every 5 minutes; a new jam or closure ahead on the route gives a new route. */
    private suspend fun watchTraffic() {
        while (true) {
            delay(TRAFFIC_EVERY_MS)
            if (_nav.value == null) return
            val before = _traffic.value.events
            refreshTraffic(0)
            val n = _nav.value ?: return
            val f = lastFix ?: continue
            // a played route keeps playing the old line: no new route there
            if (n.simulating) continue
            val e = Traffic.newOnRoute(before, _traffic.value.events, n.route.geometry, n.state?.along ?: 0.0) ?: continue
            reroute(f, if (e.jam) RerouteCause.JAM else RerouteCause.CLOSURE)
        }
    }

    private suspend fun watchGps() {
        while (true) {
            delay(1000)
            val n = _nav.value ?: return
            val now = System.currentTimeMillis()
            val lost = !n.simulating && now - lastFixAt > GPS_LOST_MS
            if (lost != n.gpsLost) _nav.update { it?.copy(gpsLost = lost) }
            if (!n.simulating && now - lastFixAt > COAST_AFTER_MS) coast(now)
        }
    }

    /** No fix for a moment (a tunnel): the position moves on along the route, announcements included. */
    private fun coast(now: Long) {
        val nav = navigator ?: return
        val dt = (now - lastMoveAt) / 1000.0
        lastMoveAt = now
        val (st, say) = nav.coast(dt) ?: return
        if (_voiceOn.value) say.forEach { voice.say(it) }
        val (limit, over) = limit(nav, st)
        _nav.update { it?.copy(state = st, lastSaid = say.lastOrNull() ?: it.lastSaid, limit = limit, overLimit = over) }
    }

    /** The limit sign at the (matched or estimated) position, none off the route, and whether the driver is above it. */
    private fun limit(nav: Navigator, st: NavState): Pair<Int?, Boolean> {
        val limit = if (st.offRoute) null else SpeedLimit.at(nav.route.limits, st.along)
        return limit to overSpeed.update(System.currentTimeMillis(), st.speed * 3.6, limit)
    }

    /** Plays the route at its average speed (times the speedup), one fix a second. */
    private suspend fun simulate(route: Route) {
        val g = route.geometry
        if (g.size < 2) return
        val v = (route.distanceM / route.durationS.coerceAtLeast(1.0)).coerceIn(8.0, 36.0)
        var i = 1
        var t = 0.0 // metres into segment i-1 → i
        while (true) {
            val speed = v * (_nav.value?.speedup ?: return)
            var step = speed
            while (i < g.size) {
                val len = Format.metres(g[i - 1], g[i])
                if (t + step <= len) {
                    t += step
                    break
                }
                step -= len - t
                t = 0.0
                i++
            }
            if (i >= g.size) {
                onFix(Fix(g.last(), 0.0, null, 5.0), simulated = true)
                return
            }
            val a = g[i - 1]
            val b = g[i]
            val len = Format.metres(a, b).coerceAtLeast(0.01)
            val k = t / len
            val at = LatLon(a.lat + k * (b.lat - a.lat), a.lon + k * (b.lon - a.lon))
            onFix(Fix(at, speed, Format.bearing(a, b), 5.0), simulated = true)
            delay(1000)
        }
    }

    // ---- light or dark map, while the app is in front

    /**
     * Follows the light sensor (if the phone has one), GPS loss while driving and the time of day; with Hell or
     * Dunkel chosen just that, without the sensor.
     */
    fun startMapTheme() {
        stopMapTheme()
        themeShown = true
        val mode = _mapMode.value
        if (mode != MapMode.AUTO) {
            _mapDark.value = mode == MapMode.DARK
            return
        }
        val sm = getApplication<Application>().getSystemService(SensorManager::class.java)
        sm?.getDefaultSensor(Sensor.TYPE_LIGHT)?.let { sm.registerListener(lightListener, it, SensorManager.SENSOR_DELAY_NORMAL) }
        themeJob?.cancel()
        themeJob = viewModelScope.launch {
            while (true) {
                val s = _state.value
                // the tunnel: no GPS while driving (the light sensor usually notices first)
                val tunnel = _nav.value?.gpsLost == true
                _mapDark.value = theme.update(System.currentTimeMillis(), s.position ?: s.destination?.point, lux, tunnel)
                delay(1000)
            }
        }
    }

    fun stopMapTheme() {
        themeShown = false
        themeJob?.cancel()
        getApplication<Application>().getSystemService(SensorManager::class.java)?.unregisterListener(lightListener)
        lux = null
    }

    fun mapMode(m: MapMode) {
        _mapMode.value = m
        mapPrefs.edit().putString("mode", m.wire).apply()
        if (themeShown) startMapTheme()
    }

    // ---- corrections (corrections.toml): load from a web address or edit on the phone

    /**
     * Reads the saved file when the Korrekturen screen opens; with [addAt] (from the drive: "Korrektur hier melden")
     * an entry at that position and [heading] is appended to fill in.
     */
    fun openCorrections(addAt: LatLon? = null, heading: Double? = null) {
        viewModelScope.launch {
            val text = withContext(Dispatchers.IO) { store.read() }
            _corrections.value = CorrectionsUi(
                text = text, saved = text, url = store.url, loadedAt = store.loadedAt, enabled = store.enabled,
            )
            if (addAt != null) addCorrection(addAt, heading) else checkCorrections(text)
        }
    }

    fun editCorrections(text: String) {
        _corrections.update { it.copy(text = text, message = null) }
        checkJob?.cancel()
        checkJob = viewModelScope.launch {
            delay(400) // typing
            checkCorrections(text)
        }
    }

    fun correctionsUrl(url: String) = _corrections.update { it.copy(url = url, message = null) }

    /** Appends an entry to fill in, at [at] (the start or GPS position) when known, facing [heading] when known. */
    fun addCorrection(at: LatLon?, heading: Double? = null) {
        val t = _corrections.value.text
        val pos = at?.let { "[%.5f, %.5f]".format(java.util.Locale.ROOT, it.lat, it.lon) } ?: "[48.0, 11.0]"
        val entry = "[[correction]]\nkind    = \"stop\"\nat      = $pos\nheading = ${heading?.roundToInt()?.mod(360) ?: 0}\nnote    = \"\"\n"
        editCorrections(if (t.isBlank()) entry else t.trimEnd() + "\n\n" + entry)
    }

    /** Saves the edited text and reopens the region with it; refused while it does not parse. */
    fun saveCorrections() {
        val text = _corrections.value.text
        viewModelScope.launch {
            _corrections.update { it.copy(busy = true) }
            val check = checkCorrections(text)
            if (check?.error != null) {
                _corrections.update { it.copy(busy = false, message = "Nicht gespeichert: Fehler in der Datei", failed = true) }
                return@launch
            }
            val err = withContext(Dispatchers.IO) { runCatching { store.write(text) }.exceptionOrNull() }
            _corrections.update {
                if (err != null) it.copy(busy = false, message = err.message ?: err.toString(), failed = true)
                else it.copy(busy = false, saved = text, message = "Gespeichert, gilt ab der nächsten Route", failed = false)
            }
            if (err == null) loadRegion()
        }
    }

    fun discardCorrections() = editCorrections(_corrections.value.saved)

    /** Switches the use of the saved file on or off and reopens the region; the file is kept. */
    fun enableCorrections(on: Boolean) {
        store.enabled = on
        _corrections.update {
            it.copy(enabled = on, message = if (on) "Eingeschaltet, gilt ab der nächsten Route" else "Ausgeschaltet, gilt ab der nächsten Route", failed = false)
        }
        loadRegion()
    }

    /** Deletes the saved file (the web address is kept) and reopens the region. */
    fun deleteCorrections() {
        viewModelScope.launch {
            val err = withContext(Dispatchers.IO) { runCatching { store.write("") }.exceptionOrNull() }
            if (err != null) {
                _corrections.update { it.copy(message = err.message ?: err.toString(), failed = true) }
                return@launch
            }
            store.loadedAt = 0
            checkJob?.cancel()
            _corrections.update {
                it.copy(text = "", saved = "", loadedAt = 0, check = null, message = "Alle Korrekturen gelöscht", failed = false)
            }
            loadRegion()
        }
    }

    /** Downloads the file from the web address, checks it and replaces the one on the phone. */
    fun loadCorrections() {
        val url = _corrections.value.url.trim()
        if (url.isEmpty()) return
        viewModelScope.launch {
            _corrections.update { it.copy(busy = true, message = null) }
            val text = withContext(Dispatchers.IO) { runCatching { Corrections.fetch(url) } }.getOrElse { e ->
                _corrections.update { it.copy(busy = false, message = "Laden fehlgeschlagen: ${e.message ?: e}", failed = true) }
                return@launch
            }
            val check = checkCorrections(text)
            if (check?.error != null) {
                _corrections.update { it.copy(busy = false, message = "Nicht übernommen: die Datei hat Fehler", failed = true) }
                return@launch
            }
            val err = withContext(Dispatchers.IO) { runCatching { store.write(text) }.exceptionOrNull() }
            if (err != null) {
                _corrections.update { it.copy(busy = false, message = err.message ?: err.toString(), failed = true) }
                return@launch
            }
            val now = System.currentTimeMillis()
            store.url = url
            store.loadedAt = now
            checkJob?.cancel()
            _corrections.update {
                it.copy(
                    text = text, saved = text, url = url, loadedAt = now, check = check, busy = false, failed = false,
                    message = "Geladen: ${check?.count ?: 0} Korrekturen, gilt ab der nächsten Route",
                )
            }
            loadRegion()
        }
    }

    /** Checks [text] against the open region and shows the result; null when no region is open. */
    private suspend fun checkCorrections(text: String): CorrectionsCheck? {
        val e = engine ?: return null
        val check = withContext(Dispatchers.Default) {
            try {
                e.checkCorrections(text)
            } catch (_: IllegalStateException) {
                null // the region is being reopened
            } catch (x: Exception) {
                CorrectionsCheck(x.message ?: x.toString(), 0, emptyList())
            }
        } ?: return null
        _corrections.update { if (it.text == text) it.copy(check = check) else it }
        return check
    }

    // ---- position: the phone's GPS only (no network location: offline, and no Google services needed)

    private val listener = LocationListener { l: Location ->
        _state.update {
            it.copy(
                position = LatLon(l.latitude, l.longitude),
                heading = if (l.hasBearing() && l.hasSpeed() && l.speed > 2f) l.bearing.toDouble() else null,
            )
        }
        val speed = if (l.hasSpeed()) l.speed.toDouble() else 0.0
        val bearing = if (l.hasBearing() && speed > 1) l.bearing.toDouble() else null
        onFix(Fix(LatLon(l.latitude, l.longitude), speed, bearing, if (l.hasAccuracy()) l.accuracy.toDouble() else 30.0), simulated = false)
    }

    /** Call once the location permission is granted. */
    @SuppressLint("MissingPermission")
    fun startLocation() {
        val lm = getApplication<Application>().getSystemService(LocationManager::class.java) ?: return
        // the last known position only fills the start; navigation waits for live fixes
        lm.getLastKnownLocation(LocationManager.GPS_PROVIDER)?.let { l ->
            _state.update { it.copy(position = LatLon(l.latitude, l.longitude)) }
        }
        lm.requestLocationUpdates(LocationManager.GPS_PROVIDER, 1000L, 0f, listener, Looper.getMainLooper())
    }

    override fun onCleared() {
        stopNav()
        stopMapTheme()
        voice.shutdown()
        getApplication<Application>().getSystemService(LocationManager::class.java)?.removeUpdates(listener)
        engine?.close()
    }

    private companion object {
        const val REROUTE_EVERY_MS = 8_000L
        /** Traffic younger than this is used as it is for a new route. */
        const val TRAFFIC_FRESH_MS = 60_000L
        const val TRAFFIC_EVERY_MS = 5 * 60_000L
        const val GPS_LOST_MS = 6_000L
        /** Fixes come every second: after this without one, estimate the position along the route. */
        const val COAST_AFTER_MS = 2_500L
        /** The town is looked up again after driving this far. */
        const val TOWN_EVERY_M = 300.0
    }
}
