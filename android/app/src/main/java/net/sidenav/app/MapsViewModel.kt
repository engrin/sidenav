package net.sidenav.app

import android.app.Application
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import net.sidenav.app.core.MapProgress
import net.sidenav.app.core.MapRegion
import net.sidenav.app.core.Maps

data class MapsUi(
    /** The downloadable regions; null while loading or after an error. */
    val catalog: List<MapRegion>? = null,
    val loading: Boolean = false,
    val error: String? = null,
    /** Installed regions with their version, by id. */
    val installed: Map<String, MapRegion> = emptyMap(),
    /** Ids of regions on the phone without a recorded version (copied by hand). */
    val manual: Set<String> = emptySet(),
    val progress: MapProgress? = null,
    val installing: Boolean = false,
    /** Counts installs and deletions; the app reopens its region when it changes. */
    val changes: Int = 0,
)

/** The Karten screen: catalog, download, install, delete. Downloads keep running when the screen is closed. */
class MapsViewModel(app: Application) : AndroidViewModel(app) {
    private val maps = Maps(app, dataDir(app))
    private val _state = MutableStateFlow(MapsUi())
    val state: StateFlow<MapsUi> = _state

    init {
        scan()
        // follow a running download, also one started before the app was closed, and install it when complete
        viewModelScope.launch {
            while (true) {
                val p = withContext(Dispatchers.IO) { maps.progress() }
                _state.update { it.copy(progress = p) }
                when {
                    p == null -> {}
                    p.failed -> {
                        withContext(Dispatchers.IO) { maps.cancel() }
                        _state.update { it.copy(progress = null, error = "Download fehlgeschlagen. Bitte erneut versuchen.") }
                    }
                    p.complete && !_state.value.installing -> install()
                }
                delay(if (p == null) 2000 else 500)
            }
        }
    }

    fun refresh() {
        _state.update { it.copy(loading = true, error = null) }
        viewModelScope.launch {
            val result = withContext(Dispatchers.IO) { runCatching { maps.catalog() } }
            _state.update {
                it.copy(
                    loading = false,
                    catalog = result.getOrNull() ?: it.catalog,
                    error = result.exceptionOrNull()?.let { "Kartenliste nicht erreichbar. Besteht eine Internetverbindung?" },
                )
            }
        }
    }

    fun download(r: MapRegion) {
        viewModelScope.launch {
            val free = withContext(Dispatchers.IO) { maps.freeBytes() }
            if (free < r.size) {
                _state.update { it.copy(error = "Zu wenig Speicher: ${mb(r.size)} nötig, ${mb(free)} frei.") }
                return@launch
            }
            withContext(Dispatchers.IO) { maps.start(r) }
            _state.update { it.copy(error = null) }
        }
    }

    fun cancel() {
        viewModelScope.launch {
            withContext(Dispatchers.IO) { maps.cancel() }
            _state.update { it.copy(progress = null) }
        }
    }

    fun delete(id: String) {
        viewModelScope.launch {
            withContext(Dispatchers.IO) { maps.delete(id) }
            scan()
            _state.update { it.copy(changes = it.changes + 1) }
        }
    }

    private suspend fun install() {
        _state.update { it.copy(installing = true) }
        val result = withContext(Dispatchers.IO) { runCatching { maps.install() } }
        scan()
        _state.update {
            it.copy(
                installing = false,
                progress = null,
                changes = it.changes + 1,
                error = result.exceptionOrNull()?.let { e -> "Installation fehlgeschlagen: ${e.message}" },
            )
        }
    }

    private fun scan() {
        val installed = maps.installed()
        val present = dataDir(getApplication()).listFiles { f -> f.extension == "snr" }.orEmpty().map { it.nameWithoutExtension }
        _state.update { it.copy(installed = installed, manual = present.toSet() - installed.keys) }
    }
}

fun mb(bytes: Long): String = "${(bytes + 500_000) / 1_000_000} MB"
