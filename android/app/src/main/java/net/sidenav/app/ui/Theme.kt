package net.sidenav.app.ui

import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color

/** Colours of the design canvas. Amber means the destination side, and nothing else. */
object C {
    val bg = Color(0xFF0B0E13)
    val surface = Color(0xFF141A22)
    val raised = Color(0xFF1F2731)
    val border = Color(0xFF2C3643)
    val text = Color(0xFFEEF2F6)
    val muted = Color(0xFFA3AEBB)
    /** Section titles and small icons ("Zuletzt"). */
    val dim = Color(0xFF8A94A3)
    val route = Color(0xFF3DA5FF)
    val routeDark = Color(0xFF233246)
    val side = Color(0xFFFFB020)
    val onSide = Color(0xFF1A1200)
    val error = Color(0xFFFF8A7A)
    /** Motorway signs (exit number, "A 99"): white on blue as on German signs, the blue a little darker for the night. */
    val signBlue = Color(0xFF1C5BB0)
}

@Composable
fun SideNavTheme(content: @Composable () -> Unit) {
    MaterialTheme(
        colorScheme = darkColorScheme(
            primary = C.route,
            onPrimary = Color(0xFF06121F),
            background = C.bg,
            onBackground = C.text,
            surface = C.surface,
            onSurface = C.text,
            surfaceVariant = C.raised,
            onSurfaceVariant = C.muted,
            outline = C.border,
            error = C.error,
        ),
        content = content,
    )
}

/** A switch whose off position stands out from the dark background (Material's default outline is near-black). */
@Composable
fun SideSwitch(checked: Boolean, onCheckedChange: (Boolean) -> Unit, modifier: Modifier = Modifier, enabled: Boolean = true) =
    Switch(
        checked, onCheckedChange, modifier, enabled = enabled,
        colors = SwitchDefaults.colors(
            uncheckedThumbColor = C.muted,
            uncheckedBorderColor = C.muted,
            uncheckedTrackColor = C.raised,
            disabledUncheckedThumbColor = C.dim.copy(alpha = 0.5f),
            disabledUncheckedBorderColor = C.dim.copy(alpha = 0.5f),
            disabledUncheckedTrackColor = C.surface,
        ),
    )
