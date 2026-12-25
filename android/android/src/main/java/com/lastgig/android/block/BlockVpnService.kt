package com.lastgig.android.block

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Intent
import android.content.pm.PackageManager
import android.content.pm.ServiceInfo
import android.net.VpnService
import android.os.Build
import android.os.ParcelFileDescriptor
import android.os.Process
import androidx.core.app.NotificationCompat
import androidx.core.app.ServiceCompat
import com.lastgig.android.R

private const val RESUME_ALL = "com.lastgig.android.block.RESUME_ALL"
private const val CHANNEL = "pause"
private const val NOTICE = 1

/** Whether the user id is one of Android's own, in any profile. */
internal fun isSystem(uid: Int) = uid % 100_000 < Process.FIRST_APPLICATION_UID

/**
 * Holds the VPN while apps are paused. It reads nothing and sends nothing: the
 * paused apps' packets are left in the interface, where Android drops them.
 */
class BlockVpnService : VpnService() {
    private var tunnel: ParcelFileDescriptor? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        VpnBlocker.service = this
        if (intent?.action == RESUME_ALL) {
            VpnBlocker.unblock()
        } else {
            apply()
        }
        // Never restarted by the system: a pause ends with the process.
        return START_NOT_STICKY
    }

    /** Puts [VpnBlocker.wanted] into effect. */
    internal fun apply() {
        val apps = VpnBlocker.wanted
        try {
            // Android wants this soon after the start, even if we then stop at once.
            foreground(apps.size)
            if (apps.isEmpty()) {
                shutDown()
                return
            }
            val builder = Builder()
                .setSession("Lastgig pause")
                .addAddress("10.111.222.1", 32)
                .addAddress("fd00:1a57:6167::1", 128)
            for (route in internetRoutesV4() + internetRoutesV6()) {
                builder.addRoute(route.address, route.prefix)
            }
            val added = mutableListOf<String>()
            for (app in apps) {
                if (app == packageName) continue
                try {
                    // The system's own parts stay online whatever was asked.
                    if (isSystem(packageManager.getApplicationInfo(app, 0).uid)) continue
                    builder.addAllowedApplication(app)
                    added.add(app)
                } catch (e: PackageManager.NameNotFoundException) {
                    // Uninstalled since it was chosen.
                }
            }
            // With no app named, the VPN would take in every app on the phone.
            if (added.isEmpty()) {
                VpnBlocker.failed("None of the chosen apps can be paused")
                return
            }
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) builder.setMetered(false)
            // The new interface takes over before the old one closes, so nothing
            // leaks while the list changes. Null means we may not hold the slot.
            val next = builder.establish()
            if (next == null) {
                VpnBlocker.failed("Android did not allow the VPN")
                return
            }
            close()
            tunnel = next
            VpnBlocker.applied(added.sorted())
        } catch (e: Exception) {
            VpnBlocker.failed("${e.javaClass.simpleName}: ${e.message}")
        }
    }

    /** Closing the interface is what gives the slot back; stopping alone would not. */
    internal fun shutDown() {
        close()
        ServiceCompat.stopForeground(this, ServiceCompat.STOP_FOREGROUND_REMOVE)
        stopSelf()
        if (VpnBlocker.service === this) VpnBlocker.service = null
    }

    override fun onRevoke() {
        VpnBlocker.ended("revoked", "Another VPN took over, or this one was switched off")
        shutDown()
    }

    override fun onDestroy() {
        close()
        if (VpnBlocker.service === this) {
            VpnBlocker.service = null
            VpnBlocker.ended("destroyed", "The pause service stopped")
        }
        super.onDestroy()
    }

    private fun close() {
        try {
            tunnel?.close()
        } catch (e: Exception) {
            // Already closed.
        }
        tunnel = null
    }

    private fun foreground(count: Int) {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            getSystemService(NotificationManager::class.java).createNotificationChannel(
                NotificationChannel(CHANNEL, "Paused apps", NotificationManager.IMPORTANCE_LOW),
            )
        }
        val type = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
            ServiceInfo.FOREGROUND_SERVICE_TYPE_SYSTEM_EXEMPTED
        } else {
            0
        }
        ServiceCompat.startForeground(this, NOTICE, notice(count), type)
    }

    private fun notice(count: Int): Notification {
        val flags = PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT
        val resume = PendingIntent.getService(
            this, 0, Intent(this, BlockVpnService::class.java).setAction(RESUME_ALL), flags,
        )
        val builder = NotificationCompat.Builder(this, CHANNEL)
            .setSmallIcon(R.drawable.ic_stat_lastgig)
            .setContentTitle(if (count == 1) "1 app paused" else "$count apps paused")
            .setContentText("Lastgig is using the VPN slot to cut their internet.")
            .setOngoing(true)
            .addAction(0, "Resume all", resume)
        val open = packageManager.getLaunchIntentForPackage(packageName)
        if (open != null) builder.setContentIntent(PendingIntent.getActivity(this, 0, open, flags))
        return builder.build()
    }
}
