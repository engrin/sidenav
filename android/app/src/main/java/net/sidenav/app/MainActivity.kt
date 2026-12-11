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
import net.sidenav.app.ui.LicencesScreen
import net.sidenav.app.ui.MessageScreen
import net.sidenav.app.ui.MissingDataScreen
import net.sidenav.app.ui.RouteScreen
import net.sidenav.app.ui.SearchScreen
import net.sidenav.app.ui.SideNavTheme

class MainActivity : ComponentActivity() {
    private val vm: AppViewModel by viewModels()

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        setContent {
            SideNavTheme {
                Surface(Modifier.fillMaxSize().safeDrawingPadding()) {
                    val s by vm.state.collectAsStateWithLifecycle()
                    var licences by rememberSaveable { mutableStateOf(false) }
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
                    if (licences) {
                        LicencesScreen { licences = false }
                        return@Surface
                    }
                    when (val d = s.data) {
                        Data.Loading -> MessageScreen("SideNav", "Kartendaten werden geöffnet …")
                        is Data.Missing -> MissingDataScreen(d.dir.path, vm::loadRegion)
                        is Data.Failed -> MessageScreen("Kartendaten defekt", d.message)
                        is Data.Ready ->
                            if (s.routes.isEmpty()) {
                                SearchScreen(s, vm::query, vm::choose, vm::side, vm::plan) { licences = true }
                            } else {
                                RouteScreen(s, d.region, vm::optimize, vm::back)
                            }
                    }
                }
            }
        }
    }
}
