package net.sidenav.app

import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.IBinder
import androidx.core.app.NotificationCompat
import androidx.core.app.ServiceCompat
import androidx.core.content.ContextCompat

/**
 * Keeps navigation running while the screen is off or another app is in front: a foreground service of type
 * location, so GPS updates and announcements continue. It does no work itself; [AppViewModel] navigates.
 */
class NavService : Service() {
    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        val nm = getSystemService(NotificationManager::class.java)
        nm.createNotificationChannel(NotificationChannel(CHANNEL, "Navigation", NotificationManager.IMPORTANCE_LOW))
        val open = PendingIntent.getActivity(
            this, 0,
            Intent(this, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP),
            PendingIntent.FLAG_IMMUTABLE,
        )
        val n = NotificationCompat.Builder(this, CHANNEL)
            .setSmallIcon(R.drawable.ic_nav)
            .setContentTitle("Navigation läuft")
            .setContentText(intent?.getStringExtra(EXTRA_TEXT) ?: "SideNav")
            .setContentIntent(open)
            .setOngoing(true)
            .setCategory(NotificationCompat.CATEGORY_NAVIGATION)
            .setForegroundServiceBehavior(NotificationCompat.FOREGROUND_SERVICE_IMMEDIATE)
            .build()
        ServiceCompat.startForeground(this, 1, n, ServiceInfo.FOREGROUND_SERVICE_TYPE_LOCATION)
        return START_NOT_STICKY
    }

    companion object {
        private const val CHANNEL = "nav"
        private const val EXTRA_TEXT = "text"

        /** Call while the app is in front (Android allows starting a location service only then). */
        fun start(c: Context, text: String) =
            ContextCompat.startForegroundService(c, Intent(c, NavService::class.java).putExtra(EXTRA_TEXT, text))

        fun stop(c: Context) = c.stopService(Intent(c, NavService::class.java))
    }
}
