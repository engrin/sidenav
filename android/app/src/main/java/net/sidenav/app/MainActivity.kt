package net.sidenav.app

import android.Manifest
import android.content.pm.PackageManager
import android.content.ActivityNotFoundException
import android.content.Intent
import android.os.Build
import android.os.Bundle
import android.speech.tts.TextToSpeech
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
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.core.content.ContextCompat
import androidx.lifecycle.compose.LifecycleResumeEffect
import androidx.lifecycle.compose.LifecycleStartEffect
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import net.sidenav.app.core.LatLon
import net.sidenav.app.ui.ArrivalScreen
import net.sidenav.app.ui.CorrectionsScreen
import net.sidenav.app.ui.FailedDataScreen
import net.sidenav.app.ui.LicencesScreen
import net.sidenav.app.ui.MapsScreen
import net.sidenav.app.ui.MessageScreen
import net.sidenav.app.ui.MissingDataScreen
import net.sidenav.app.ui.NavScreen
import net.sidenav.app.ui.RouteScreen
import net.sidenav.app.ui.SearchScreen
import net.sidenav.app.ui.SideNavTheme
import net.sidenav.app.ui.TrafficScreen
import net.sidenav.app.ui.VoiceScreen

class MainActivity : ComponentActivity() {
    private val vm: AppViewModel by viewModels()
    private val maps: MapsViewModel by viewModels()
    private val notifications = registerForActivityResult(ActivityResultContracts.RequestPermission()) {}

    /** The "Navigation läuft" notification needs this permission from Android 13 on; navigation runs without it. */
    private fun askNotifications() {
        val p = Manifest.permission.POST_NOTIFICATIONS
        if (Build.VERSION.SDK_INT >= 33 && ContextCompat.checkSelfPermission(this, p) != PackageManager.PERMISSION_GRANTED) {
            notifications.launch(p)
        }
    }

    /** The speech engine's screen for installing voice data; else the system's speech settings. */
    private fun installVoice() {
        val tries = listOf(Intent(TextToSpeech.Engine.ACTION_INSTALL_TTS_DATA), Intent("com.android.settings.TTS_SETTINGS"))
        for (i in tries) {
            try {
                startActivity(i)
                return
            } catch (_: ActivityNotFoundException) {
            }
        }
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        setContent {
            SideNavTheme {
                Surface(Modifier.fillMaxSize().safeDrawingPadding()) {
                    val s by vm.state.collectAsStateWithLifecycle()
                    val m by maps.state.collectAsStateWithLifecycle()
                    val c by vm.corrections.collectAsStateWithLifecycle()
                    val nav by vm.nav.collectAsStateWithLifecycle()
                    val voiceOn by vm.voiceOn.collectAsStateWithLifecycle()
                    val lanesOn by vm.lanesOn.collectAsStateWithLifecycle()
                    val voice by vm.voice.status.collectAsStateWithLifecycle()
                    val mapDark by vm.mapDark.collectAsStateWithLifecycle()
                    val mapMode by vm.mapMode.collectAsStateWithLifecycle()
                    val traffic by vm.traffic.collectAsStateWithLifecycle()
                    LifecycleStartEffect(Unit) {
                        vm.startMapTheme()
                        onStopOrDispose { vm.stopMapTheme() }
                    }
                    // screens on top of the main flow: "licences", "maps", "corrections", "traffic" or "voice"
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
                    // a drive in progress comes first
                    val d0 = s.data
                    // where "Korrektur hier melden" was tapped while driving: the entry to add when Korrekturen opens
                    var reportAt by remember { mutableStateOf<Pair<LatLon, Double>?>(null) }
                    nav?.let { n ->
                        // the drive's "…" sheet opens Sprachausgabe, Verkehr or Korrekturen on top (below)
                        if (n.state?.arrived == true) ArrivalScreen(n, vm::stopNav)
                        else if (overlay == null && d0 is Data.Ready) NavScreen(
                            n, d0.region, mapDark, traffic.events, voiceOn, vm::voiceOn, vm::speedup, vm::stopNav,
                            onOpen = { overlay = it },
                            onReport = {
                                reportAt = n.state?.let { it.snapped to it.bearing }
                                overlay = "corrections"
                            },
                        )
                        if (n.state?.arrived == true || overlay == null) return@Surface
                    }
                    when (overlay) {
                        "voice" -> {
                            LifecycleResumeEffect(Unit) {
                                vm.voice.refresh() // back from installing a voice
                                onPauseOrDispose {}
                            }
                            VoiceScreen(voice, voiceOn, vm::voiceOn, lanesOn, vm::lanesOn, vm::testVoice, ::installVoice) { overlay = null }
                            return@Surface
                        }
                        "traffic" -> {
                            TrafficScreen(traffic, vm::trafficOn) { overlay = null }
                            return@Surface
                        }
                        "licences" -> {
                            LicencesScreen { overlay = null }
                            return@Surface
                        }
                        "corrections" -> {
                            CorrectionsScreen(
                                c, { vm.openCorrections(reportAt?.first, reportAt?.second); reportAt = null }, vm::correctionsUrl, vm::loadCorrections, vm::editCorrections,
                                { vm.addCorrection(s.start?.point ?: s.position) }, vm::saveCorrections,
                                vm::discardCorrections, vm::enableCorrections, vm::deleteCorrections,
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
                        is Data.Failed -> FailedDataScreen(d.message, { overlay = "maps" }, vm::loadRegion)
                        is Data.Ready ->
                            if (s.routes.isEmpty()) {
                                SearchScreen(
                                    s, vm::query, vm::choose, vm::side, vm::plan, vm::editStart, vm::useGps,
                                    vm::goTo, vm::star, vm::unstar, vm::forget, mapMode, vm::mapMode,
                                ) { overlay = it }
                            } else {
                                RouteScreen(
                                    s, d.region, mapDark, traffic, vm::optimize, { sim -> askNotifications(); vm.startNav(sim) },
                                    { name -> s.destination?.let { vm.star(it, s.side, name) } },
                                    { s.destination?.let { vm.unstar(it.point) } }, vm::back,
                                )
                            }
                    }
                }
            }
        }
    }
}
