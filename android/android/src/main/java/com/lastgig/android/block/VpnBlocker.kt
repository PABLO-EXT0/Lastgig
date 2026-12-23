package com.lastgig.android.block

import android.content.Context
import android.content.Intent
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import android.net.VpnService
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.Process
import androidx.core.content.ContextCompat

private const val START_LIMIT_MS = 10_000L

/**
 * Blocking by Android's VPN slot: only the paused apps are put in the VPN, and
 * what they send into it goes nowhere. Every other app is outside it.
 *
 * Nothing is saved. If the service or the app's process ends, Android removes
 * the VPN and every app has its internet back.
 */
object VpnBlocker : Blocker {
    /** The list the service is to apply. Empty means off. */
    internal var wanted: Set<String> = emptySet()
        private set
    internal var service: BlockVpnService? = null

    private var applied: List<String> = emptyList()
    private var endedBy: String? = null
    private val waiting = mutableListOf<(String?) -> Unit>()
    private val main = Handler(Looper.getMainLooper())
    private val tooSlow = Runnable { failed("Android did not start the pause service") }

    override fun status() = BlockStatus(applied, endedBy)

    @Suppress("DEPRECATION")
    override fun otherVpnActive(context: Context): Boolean {
        // Android allows one VPN at a time, so while ours is up there is no other.
        if (applied.isNotEmpty()) return false
        return try {
            val manager = context.getSystemService(Context.CONNECTIVITY_SERVICE) as ConnectivityManager
            manager.allNetworks.any {
                val caps = manager.getNetworkCapabilities(it)
                // Ours can linger for a moment after closing. Android 11 on says whose it is.
                val ours = Build.VERSION.SDK_INT >= Build.VERSION_CODES.R && caps?.ownerUid == Process.myUid()
                !ours && caps?.hasTransport(NetworkCapabilities.TRANSPORT_VPN) == true
            }
        } catch (e: Exception) {
            true
        }
    }

    override fun consentIntent(context: Context): Intent? =
        if (applied.isNotEmpty()) null else VpnService.prepare(context)

    override fun block(context: Context, apps: Set<String>, done: (String?) -> Unit) {
        if (apps.isEmpty()) {
            unblock()
            done(null)
            return
        }
        wanted = apps.toSet()
        endedBy = null
        waiting.add(done)
        main.removeCallbacks(tooSlow)
        main.postDelayed(tooSlow, START_LIMIT_MS)
        try {
            val running = service
            if (running != null) {
                running.apply()
            } else {
                ContextCompat.startForegroundService(context, Intent(context, BlockVpnService::class.java))
            }
        } catch (e: Exception) {
            failed("${e.javaClass.simpleName}: ${e.message}")
        }
    }

    override fun unblock() {
        wanted = emptySet()
        applied = emptyList()
        endedBy = null
        service?.shutDown()
        finish("Pausing was switched off")
    }

    internal fun applied(apps: List<String>) {
        applied = apps
        finish(null)
    }

    internal fun failed(why: String) {
        ended("failed", why)
        service?.shutDown()
    }

    /** Pausing stopped by itself. */
    internal fun ended(by: String, why: String) {
        if (applied.isNotEmpty() || wanted.isNotEmpty()) endedBy = by
        wanted = emptySet()
        applied = emptyList()
        finish(why)
    }

    private fun finish(error: String?) {
        main.removeCallbacks(tooSlow)
        val done = waiting.toList()
        waiting.clear()
        for (callback in done) callback(error)
    }
}
