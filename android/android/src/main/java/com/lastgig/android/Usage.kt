package com.lastgig.android

import android.Manifest
import android.app.AppOpsManager
import android.app.usage.NetworkStats
import android.app.usage.NetworkStatsManager
import android.content.Context
import android.content.pm.PackageManager
import android.net.ConnectivityManager
import android.os.Build
import android.os.Process
import app.tauri.plugin.JSObject
import org.json.JSONArray

private const val DAY_MS = 24L * 60 * 60 * 1000

/** Per-app totals from Android, read with the user's Usage access. */
class Usage(private val context: Context) {
    fun device(): String =
        "${Build.MANUFACTURER} ${Build.MODEL}, Android ${Build.VERSION.RELEASE} (API ${Build.VERSION.SDK_INT})"

    @Suppress("DEPRECATION")
    fun granted(): Boolean {
        val ops = context.getSystemService(Context.APP_OPS_SERVICE) as AppOpsManager
        val op = AppOpsManager.OPSTR_GET_USAGE_STATS
        val mode = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            ops.unsafeCheckOpNoThrow(op, Process.myUid(), context.packageName)
        } else {
            ops.checkOpNoThrow(op, Process.myUid(), context.packageName)
        }
        if (mode == AppOpsManager.MODE_DEFAULT) {
            return context.checkCallingOrSelfPermission(Manifest.permission.PACKAGE_USAGE_STATS) ==
                PackageManager.PERMISSION_GRANTED
        }
        return mode == AppOpsManager.MODE_ALLOWED
    }

    /**
     * Totals per app since [since], Wi-Fi and mobile apart. The window ends in the
     * future: Android shares a bucket out by time when a window cuts through it.
     */
    @Suppress("DEPRECATION")
    fun snapshot(since: Long): JSObject {
        check(granted()) { "Usage access is not granted" }
        val result = JSObject()
        read(result, "wifi", ConnectivityManager.TYPE_WIFI, since)
        read(result, "mobile", ConnectivityManager.TYPE_MOBILE, since)
        return result
    }

    /** A network that can't be read is reported as an error, never as zero use. */
    private fun read(result: JSObject, name: String, type: Int, since: Long) {
        try {
            val manager = context.getSystemService(Context.NETWORK_STATS_SERVICE) as NetworkStatsManager
            val totals = HashMap<Int, LongArray>()
            // A null subscriber means every SIM from Android 10 on.
            val stats = manager.querySummary(type, null, since, System.currentTimeMillis() + 2 * DAY_MS)
            try {
                val bucket = NetworkStats.Bucket()
                while (stats.hasNextBucket()) {
                    stats.getNextBucket(bucket)
                    val sum = totals.getOrPut(bucket.uid) { LongArray(2) }
                    sum[0] += bucket.rxBytes
                    sum[1] += bucket.txBytes
                }
            } finally {
                stats.close()
            }
            val rows = JSONArray()
            for ((uid, sum) in totals) {
                val row = JSObject()
                row.put("uid", uid)
                row.put("label", label(uid))
                val packages = JSONArray()
                context.packageManager.getPackagesForUid(uid)?.forEach { packages.put(it) }
                row.put("packages", packages)
                row.put("rx", sum[0])
                row.put("tx", sum[1])
                rows.put(row)
            }
            result.put(name, rows)
        } catch (e: Exception) {
            result.put(name, JSONArray())
            result.put("${name}Error", "${e.javaClass.simpleName}: ${e.message}")
        }
    }

    private fun label(uid: Int): String {
        when (uid) {
            NetworkStats.Bucket.UID_REMOVED -> return "Removed apps"
            NetworkStats.Bucket.UID_TETHERING -> return "Hotspot and tethering"
            0 -> return "Android (root)"
            Process.SYSTEM_UID -> return "Android system"
        }
        val packages = context.packageManager
        val names = packages.getPackagesForUid(uid) ?: return "Unnamed app (uid $uid)"
        val first = names.firstOrNull() ?: return "Unnamed app (uid $uid)"
        val title = try {
            packages.getApplicationLabel(packages.getApplicationInfo(first, 0)).toString()
        } catch (e: PackageManager.NameNotFoundException) {
            first
        }
        val others = if (names.size > 1) " and ${names.size - 1} more" else ""
        return "$title ($first$others)"
    }
}
