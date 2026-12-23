package com.lastgig.android

import android.content.Context
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import android.net.TrafficStats
import android.os.Process
import app.tauri.plugin.JSObject
import java.net.HttpURLConnection
import java.net.URL

/** Cloudflare's speed test sends exactly as many bytes as it is asked for. */
private const val SOURCE = "https://speed.cloudflare.com/__down?bytes="
private const val LARGEST = 100_000_000L

/** Downloads a file of known size inside this app and throws it away. */
class TestDownload(private val context: Context) {
    fun run(bytes: Long): JSObject {
        require(bytes in 1..LARGEST) { "Test size out of range" }
        val url = "$SOURCE$bytes"
        val uid = Process.myUid()
        val networkBefore = network()
        val counterBefore = TrafficStats.getUidRxBytes(uid)
        val startedAt = System.currentTimeMillis()

        var received = 0L
        val connection = URL(url).openConnection() as HttpURLConnection
        try {
            connection.connectTimeout = 30_000
            connection.readTimeout = 30_000
            connection.useCaches = false
            connection.setRequestProperty("Accept-Encoding", "identity")
            val status = connection.responseCode
            check(status == 200) { "The test server answered $status" }
            connection.inputStream.use { input ->
                val buffer = ByteArray(64 * 1024)
                while (true) {
                    val count = input.read(buffer)
                    if (count < 0) break
                    received += count
                }
            }
        } finally {
            connection.disconnect()
        }
        check(received == bytes) { "Got $received of $bytes bytes" }

        val endedAt = System.currentTimeMillis()
        val counterAfter = TrafficStats.getUidRxBytes(uid)
        val result = JSObject()
        result.put("url", url)
        result.put("uid", uid)
        result.put("bytes", received)
        result.put("startedAt", startedAt)
        result.put("endedAt", endedAt)
        result.put("networkBefore", networkBefore)
        result.put("networkAfter", network())
        // The kernel's running counter, to compare the stored totals against.
        if (counterBefore >= 0 && counterAfter >= 0) {
            result.put("liveCounter", counterAfter - counterBefore)
        }
        return result
    }

    private fun network(): String {
        val manager = context.getSystemService(Context.CONNECTIVITY_SERVICE) as ConnectivityManager
        val caps = manager.getNetworkCapabilities(manager.activeNetwork) ?: return "none"
        val kinds = mutableListOf<String>()
        if (caps.hasTransport(NetworkCapabilities.TRANSPORT_WIFI)) kinds.add("Wi-Fi")
        if (caps.hasTransport(NetworkCapabilities.TRANSPORT_CELLULAR)) kinds.add("mobile")
        if (caps.hasTransport(NetworkCapabilities.TRANSPORT_ETHERNET)) kinds.add("Ethernet")
        if (caps.hasTransport(NetworkCapabilities.TRANSPORT_VPN)) kinds.add("VPN")
        return if (kinds.isEmpty()) "other" else kinds.joinToString(" + ")
    }
}
