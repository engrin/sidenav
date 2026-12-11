package net.sidenav.app

import android.Manifest
import android.content.pm.PackageManager
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.result.contract.ActivityResultContracts
import androidx.activity.viewModels
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.material3.Surface
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.ui.Modifier
import androidx.core.content.ContextCompat
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import net.sidenav.app.ui.CorrectionsScreen
import net.sidenav.app.ui.LicencesScreen
import net.sidenav.app.ui.MapsScreen
import net.sidenav.app.ui.MessageScreen
import net.sidenav.app.ui.MissingDataScreen
import net.sidenav.app.ui.RouteScreen
import net.sidenav.app.ui.SearchScreen
import net.sidenav.app.ui.SideNavTheme

class MainActivity : ComponentActivity() {
    private val vm: AppViewModel by viewModels()
    private val maps: MapsViewModel by viewModels()

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        setContent {
            SideNavTheme {
                Surface(Modifier.fillMaxSize().safeDrawingPadding()) {
                    val s by vm.state.collectAsStateWithLifecycle()
                    val m by maps.state.collectAsStateWithLifecycle()
                    val c by vm.corrections.collectAsStateWithLifecycle()
                    // screens on top of the main flow: "licences", "maps" or "corrections"
                    var overlay by rememberSaveable { mutableStateOf<String?>(null) }
                    // a region was installed or deleted: reopen the data
                    LaunchedEffect(m.changes) { if (m.changes > 0) vm.loadRegion() }
                    val permission = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
                        if (granted) vm.startLocation()
                    }
                    LaunchedEffect(Unit) {
                        val p = Manifest.permission.ACCESS_FINE_LOCATION
                        if (ContextCompat.checkSelfPermission(this@MainActivity, p) == PackageManager.PERMISSION_GRANTED) {
                            vm.startLocation()
                        } else {
                            permission.launch(p)
                        }
                    }
                    when (overlay) {
                        "licences" -> {
                            LicencesScreen { overlay = null }
                            return@Surface
                        }
                        "corrections" -> {
                            CorrectionsScreen(
                                c, vm::openCorrections, vm::correctionsUrl, vm::loadCorrections, vm::editCorrections,
                                { vm.addCorrection(s.start?.point ?: s.position) }, vm::saveCorrections,
                                vm::discardCorrections,
                            ) { overlay = null }
                            return@Surface
                        }
                        "maps" -> {
                            MapsScreen(m, maps::refresh, maps::download, maps::cancel, maps::delete) { overlay = null }
                            return@Surface
                        }
                    }
                    when (val d = s.data) {
                        Data.Loading -> MessageScreen("SideNav", "Kartendaten werden geöffnet …")
                        is Data.Missing -> MissingDataScreen(d.dir.path, { overlay = "maps" }, vm::loadRegion)
                        is Data.Failed -> MessageScreen("Kartendaten defekt", d.message)
                        is Data.Ready ->
                            if (s.routes.isEmpty()) {
                                SearchScreen(s, vm::query, vm::choose, vm::side, vm::plan, vm::editStart, vm::useGps) { overlay = it }
                            } else {
                                RouteScreen(s, d.region, vm::optimize, vm::back)
                            }
                    }
                }
            }
        }
    }
}
