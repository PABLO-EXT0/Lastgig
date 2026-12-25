package com.lastgig.android.block

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import androidx.core.app.NotificationCompat
import androidx.core.app.ServiceCompat
import com.lastgig.android.R

private const val RESUME_ALL = "com.lastgig.android.block.RESUME_ALL_UNDERPASS"
private const val CHANNEL = "pause"
private const val NOTICE = 2
private const val CHECK_MS = 5_000L

/**
 * Keeps this process alive while Underpass pauses apps for us, since the pause
 * ends with the process. It also keeps asking, so the notification never
 * outlives the pause.
 */
class UnderpassPauseService : Service() {
    private val main = Handler(Looper.getMainLooper())
    private val check = object : Runnable {
        override fun run() {
            UnderpassBlocker.refresh(this@UnderpassPauseService) {}
            main.postDelayed(this, CHECK_MS)
        }
    }

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        UnderpassBlocker.service = this
        try {
            // Android wants this soon after the start, even if we then stop at once.
            update()
        } catch (e: Exception) {
            UnderpassBlocker.lost("failed")
            shutDown()
            return START_NOT_STICKY
        }
        if (intent?.action == RESUME_ALL) {
            UnderpassBlocker.unblock()
        } else if (UnderpassBlocker.status().apps.isEmpty()) {
            shutDown()
            return START_NOT_STICKY
        }
        main.removeCallbacks(check)
        main.postDelayed(check, CHECK_MS)
        // Never restarted by the system: a pause ends with the process.
        return START_NOT_STICKY
    }

    /** Shows how many apps are paused now. */
    internal fun update() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            getSystemService(NotificationManager::class.java).createNotificationChannel(
                NotificationChannel(CHANNEL, "Paused apps", NotificationManager.IMPORTANCE_LOW),
            )
        }
        val type = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
            ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE
        } else {
            0
        }
        ServiceCompat.startForeground(this, NOTICE, notice(UnderpassBlocker.status().apps.size), type)
    }

    internal fun shutDown() {
        main.removeCallbacks(check)
        ServiceCompat.stopForeground(this, ServiceCompat.STOP_FOREGROUND_REMOVE)
        stopSelf()
        if (UnderpassBlocker.service === this) UnderpassBlocker.service = null
    }

    override fun onDestroy() {
        main.removeCallbacks(check)
        if (UnderpassBlocker.service === this) {
            UnderpassBlocker.service = null
            UnderpassBlocker.lost("destroyed")
        }
        super.onDestroy()
    }

    private fun notice(count: Int): Notification {
        val flags = PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT
        val resume = PendingIntent.getService(
            this, 0, Intent(this, UnderpassPauseService::class.java).setAction(RESUME_ALL), flags,
        )
        val builder = NotificationCompat.Builder(this, CHANNEL)
            .setSmallIcon(R.drawable.ic_stat_lastgig)
            .setContentTitle(
                if (UnderpassBlocker.unconfirmed) "Can’t confirm the pause"
                else if (count == 1) "1 app paused" else "$count apps paused",
            )
            .setContentText(
                if (UnderpassBlocker.unconfirmed) "Underpass isn’t answering. Apps may still be paused. Trying again."
                else "Paused through Underpass.",
            )
            .setOngoing(true)
            .setOnlyAlertOnce(true)
            .addAction(0, "Resume all", resume)
        val open = packageManager.getLaunchIntentForPackage(packageName)
        if (open != null) builder.setContentIntent(PendingIntent.getActivity(this, 0, open, flags))
        return builder.build()
    }
}
