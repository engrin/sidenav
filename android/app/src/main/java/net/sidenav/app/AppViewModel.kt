package net.sidenav.app

import android.annotation.SuppressLint
import android.app.Application
import android.content.Context
import android.location.Location
import android.location.LocationListener
import android.location.LocationManager
import android.os.Looper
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
import net.sidenav.app.core.Engine
import net.sidenav.app.core.LatLon
import net.sidenav.app.core.Optimize
import net.sidenav.app.core.Place
import net.sidenav.app.core.Region
import net.sidenav.app.core.RouteRequest
import net.sidenav.app.core.RouteResult
import net.sidenav.app.core.Side
import java.io.File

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
    val side: Side = Side.RIGHT,
    val optimize: Optimize = Optimize.TIME,
    /** Both routes, so the overview can show time and distance of each (Schnellste / Kürzeste). */
    val routes: Map<Optimize, RouteResult> = emptyMap(),
    val routing: Boolean = false,
)

class AppViewModel(app: Application) : AndroidViewModel(app) {
    private val _state = MutableStateFlow(UiState())
    val state: StateFlow<UiState> = _state
    private var engine: Engine? = null
    private var searchJob: Job? = null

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
                    engine = Engine.open(region)
                    Data.Ready(region)
                } catch (e: Exception) {
                    Data.Failed(e.message ?: e.toString())
                }
            }
            _state.update { it.copy(data = data) }
        }
    }

    /** Search as the user types; earlier searches still running are dropped. */
    fun query(text: String) {
        _state.update { it.copy(query = text) }
        searchJob?.cancel()
        val e = engine ?: return
        if (text.isBlank()) {
            _state.update { it.copy(results = emptyList()) }
            return
        }
        searchJob = viewModelScope.launch {
            delay(150) // typing
            val found = withContext(Dispatchers.Default) { e.search(text, _state.value.position) }
            _state.update { it.copy(results = found) }
        }
    }

    fun choose(p: Place) = _state.update { it.copy(destination = p, routes = emptyMap()) }

    fun side(s: Side) = _state.update { it.copy(side = s, routes = emptyMap()) }

    fun optimize(o: Optimize) = _state.update { it.copy(optimize = o) }

    /** Computes the fastest and the shortest route from the current position. */
    fun plan() {
        val s = _state.value
        val e = engine ?: return
        val from = s.position ?: return
        val to = s.destination ?: return
        _state.update { it.copy(routing = true) }
        viewModelScope.launch {
            val routes = withContext(Dispatchers.Default) {
                Optimize.entries.associateWith { o ->
                    e.route(RouteRequest(from, to.point, s.side, to.targetStreet, o, s.heading))
                }
            }
            _state.update { it.copy(routes = routes, routing = false) }
        }
    }

    fun back() = _state.update { it.copy(routes = emptyMap()) }

    // ---- position: the phone's GPS only (no network location: offline, and no Google services needed)

    private val listener = LocationListener { l: Location ->
        _state.update {
            it.copy(
                position = LatLon(l.latitude, l.longitude),
                heading = if (l.hasBearing() && l.hasSpeed() && l.speed > 2f) l.bearing.toDouble() else null,
            )
        }
    }

    /** Call once the location permission is granted. */
    @SuppressLint("MissingPermission")
    fun startLocation() {
        val lm = getApplication<Application>().getSystemService(LocationManager::class.java) ?: return
        lm.getLastKnownLocation(LocationManager.GPS_PROVIDER)?.let(listener::onLocationChanged)
        lm.requestLocationUpdates(LocationManager.GPS_PROVIDER, 1000L, 0f, listener, Looper.getMainLooper())
    }

    override fun onCleared() {
        getApplication<Application>().getSystemService(LocationManager::class.java)?.removeUpdates(listener)
        engine?.close()
    }
}
