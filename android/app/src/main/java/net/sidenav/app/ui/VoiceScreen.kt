package net.sidenav.app.ui

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import net.sidenav.app.core.VoiceStatus

/** Sprachausgabe: announcements on or off, the lane advice in them, the offline German voice, a test. */
@Composable
fun VoiceScreen(
    status: VoiceStatus,
    on: Boolean,
    onToggle: (Boolean) -> Unit,
    lanes: Boolean,
    onLanes: (Boolean) -> Unit,
    onTest: () -> Unit,
    onInstall: () -> Unit,
    onBack: () -> Unit,
) {
    BackHandler(onBack = onBack)
    Column(Modifier.fillMaxSize()) {
        TextButton(onClick = onBack, modifier = Modifier.padding(4.dp)) { Text("‹ Zurück", fontSize = 16.sp) }
        Column(Modifier.padding(horizontal = 16.dp), verticalArrangement = Arrangement.spacedBy(14.dp)) {
            Text("Sprachausgabe", fontSize = 26.sp, fontWeight = FontWeight.Bold)
            Column(Modifier.fillMaxWidth().background(C.surface, RoundedCornerShape(16.dp)).padding(horizontal = 14.dp, vertical = 4.dp)) {
                Row(Modifier.fillMaxWidth().height(60.dp), verticalAlignment = Alignment.CenterVertically) {
                    Text("Sprachansagen", Modifier.weight(1f), fontSize = 17.sp, fontWeight = FontWeight.SemiBold)
                    SideSwitch(checked = on, onCheckedChange = onToggle)
                }
                Row(Modifier.fillMaxWidth().heightIn(min = 60.dp).padding(vertical = 8.dp), verticalAlignment = Alignment.CenterVertically) {
                    Column(Modifier.weight(1f).padding(end = 12.dp)) {
                        Text("Fahrspur ansagen", fontSize = 17.sp, fontWeight = FontWeight.SemiBold, color = if (on) C.text else C.dim)
                        Text("„Die linke Spur benutzen“ – die Spuren zeigt die Fahrt immer", fontSize = 14.sp, color = if (on) C.muted else C.dim)
                    }
                    SideSwitch(checked = lanes, onCheckedChange = onLanes, enabled = on)
                }
                Column(Modifier.fillMaxWidth().padding(vertical = 12.dp)) {
                    Text("Stimme", fontSize = 17.sp, fontWeight = FontWeight.SemiBold)
                    Text(
                        status.voiceName?.let { "$it · offline installiert" } ?: status.problem ?: "Wird geprüft …",
                        fontSize = 15.sp, color = if (status.ready) C.muted else C.error,
                    )
                }
            }
            if (!status.ready && status.problem != null) {
                Text(
                    "SideNav spricht nur mit einer Stimme, die ohne Internet funktioniert. Installieren Sie in den " +
                        "Einstellungen der Sprachausgabe die Sprachdaten für Deutsch.",
                    fontSize = 15.sp, color = C.muted,
                )
                OutlinedButton(onClick = onInstall) { Text("Sprachdaten installieren", fontSize = 16.sp) }
            }
            OutlinedButton(onClick = onTest, enabled = status.ready, modifier = Modifier.fillMaxWidth().height(56.dp)) {
                Text("Ansage testen", fontSize = 18.sp, fontWeight = FontWeight.Bold)
            }
            Text(
                "Musik und andere Wiedergabe werden während einer Ansage leiser. Die Lautstärke regeln Sie mit den " +
                    "Lautstärketasten während einer Ansage.",
                fontSize = 14.sp, color = C.muted,
            )
        }
    }
}
