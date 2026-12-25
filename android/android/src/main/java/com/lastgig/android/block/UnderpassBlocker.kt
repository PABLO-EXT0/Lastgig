package com.lastgig.android.block

import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Binder
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import androidx.core.content.ContextCompat
import java.security.MessageDigest
import java.util.concurrent.Executors

private const val PACKAGE = "space.vortexmc.underpass"
private const val AUTHORITY = "$PACKAGE.pause"

/** SHA-256 of the only signing certificate Underpass is trusted with. */
private const val CERTIFICATE = "c2c31d96e1a6df19a58a2f07fa6a1c318102c1c4f0dd97c963acf905b68d1f76"

private const val ANSWER_LIMIT_MS = 5_000L

/**
 * Blocking by asking the Underpass VPN app, which already holds Android's VPN
 * slot, to cut the apps off. Underpass keeps the list only while it stays
 * connected and this process lives, so it is asked again rather than remembered.
 *
 * The calls to Underpass run off the main thread; answers come back on it.
 */
object UnderpassBlocker : Blocker {
    internal var service: UnderpassPauseService? = null

    /** Whether, when last asked, Underpass was connected and able to block. */
    var available = false
        private set

    private var applied: List<String> = emptyList()
    private var endedBy: String? = null
    private var context: Context? = null

    /** Goes up with every change asked for, so an older status answer is ignored. */
    private var turn = 0

    /** Underpass lifts the pause when the process that owns this dies. */
    private val token = Binder()
    private val calls = Executors.newSingleThreadExecutor()
    private val main = Handler(Looper.getMainLooper())

    private sealed class Answer {
        class Reply(val connected: Boolean, val apps: List<String>, val error: String?) : Answer()

        /** No Underpass we trust, or one too old to pause: it is holding nothing for us. */
        object Gone : Answer()

        class Silent(val why: String) : Answer()
    }

    override fun status() = BlockStatus(applied, endedBy)

    // Underpass is the VPN, so there is none to lose and nothing to ask Android.
    override fun otherVpnActive(context: Context) = false

    override fun consentIntent(context: Context): Intent? = null

    /** Finds out what is true now, then calls [done]. */
    fun refresh(context: Context, done: () -> Unit) {
        this.context = context.applicationContext
        val asked = turn
        call("status") { answer ->
            val reply = answer as? Answer.Reply
            available = reply != null && reply.error == null && reply.connected
            if (asked == turn && applied.isNotEmpty()) {
                if (available && reply!!.apps.isNotEmpty()) {
                    applied = reply.apps.sorted()
                    service?.update()
                } else {
                    lost("underpass")
                }
            }
            done()
        }
    }

    override fun block(context: Context, apps: Set<String>, done: (String?) -> Unit) {
        if (apps.isEmpty()) {
            resume(done)
            return
        }
        this.context = context.applicationContext
        turn++
        call("pause", apps) { answer ->
            val reply = answer as? Answer.Reply
            if (reply == null || reply.error != null || !reply.connected) {
                // It may have taken the list all the same, so take it back.
                lost("underpass")
                done(reply?.error ?: (answer as? Answer.Silent)?.why ?: "Underpass is not connected")
                return@call
            }
            applied = reply.apps.sorted()
            endedBy = null
            if (applied.isEmpty()) {
                service?.shutDown()
                done("None of the chosen apps can be paused")
                return@call
            }
            try {
                val running = service
                if (running != null) {
                    running.update()
                } else {
                    val app = context.applicationContext
                    ContextCompat.startForegroundService(app, Intent(app, UnderpassPauseService::class.java))
                }
                done(null)
            } catch (e: Exception) {
                // Without the service Android could kill us and lift the pause unseen.
                lost("failed")
                done("${e.javaClass.simpleName}: ${e.message}")
            }
        }
    }

    override fun unblock() = resume {}

    /** Lifts every pause held by Underpass. [done] gets null, or why it may still hold. */
    fun resume(done: (String?) -> Unit) {
        turn++
        if (context == null) {
            done(null)
            return
        }
        call("resume") { answer ->
            val failed = answer is Answer.Silent || (answer as? Answer.Reply)?.error != null
            if (failed && applied.isNotEmpty()) {
                done("Underpass did not answer, so the apps may still be paused")
            } else {
                applied = emptyList()
                endedBy = null
                service?.shutDown()
                done(null)
            }
        }
    }

    /** Another way of pausing has taken over, so an old ending is no longer news. */
    fun forget() {
        endedBy = null
    }

    /** The pause ended without the user asking. */
    internal fun lost(by: String) {
        turn++
        if (applied.isNotEmpty()) endedBy = by
        applied = emptyList()
        call("resume") {}
        service?.shutDown()
    }

    private fun call(method: String, apps: Set<String>? = null, done: (Answer) -> Unit) {
        val context = context ?: return
        var answered = false
        fun answer(value: Answer) {
            if (answered) return
            answered = true
            done(value)
        }
        val tooSlow = Runnable { answer(Answer.Silent("Underpass did not answer")) }
        main.postDelayed(tooSlow, ANSWER_LIMIT_MS)
        calls.execute {
            val value = ask(context, method, apps)
            main.post {
                main.removeCallbacks(tooSlow)
                answer(value)
            }
        }
    }

    private fun ask(context: Context, method: String, apps: Set<String>?): Answer {
        return try {
            if (!trusted(context.packageManager)) return Answer.Gone
            val extras = apps?.let {
                Bundle().apply {
                    putStringArrayList("apps", ArrayList(it))
                    putBinder("token", token)
                }
            }
            // Unstable: if Underpass dies during a call, we are not killed with it.
            val client = context.contentResolver
                .acquireUnstableContentProviderClient(Uri.parse("content://$AUTHORITY"))
                ?: return Answer.Silent("Underpass could not be reached")
            val reply = try {
                client.call(method, null, extras)
            } finally {
                @Suppress("DEPRECATION")
                client.release()
            }
            if (reply == null || reply.getInt("version") < 1) return Answer.Silent("Underpass did not answer")
            Answer.Reply(
                reply.getBoolean("connected"),
                reply.getStringArrayList("apps").orEmpty(),
                reply.getString("error"),
            )
        } catch (e: Exception) {
            Answer.Silent("${e.javaClass.simpleName}: ${e.message}")
        }
    }

    /** The provider is Underpass's own, and Underpass is signed by who we expect. */
    private fun trusted(packages: PackageManager): Boolean {
        if (packages.resolveContentProvider(AUTHORITY, 0)?.packageName != PACKAGE) return false
        return if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            val digest = CERTIFICATE.chunked(2).map { it.toInt(16).toByte() }.toByteArray()
            packages.hasSigningCertificate(PACKAGE, digest, PackageManager.CERT_INPUT_SHA256)
        } else {
            @Suppress("DEPRECATION")
            val signatures = packages.getPackageInfo(PACKAGE, PackageManager.GET_SIGNATURES).signatures
            signatures?.size == 1 && MessageDigest.getInstance("SHA-256")
                .digest(signatures[0].toByteArray())
                .joinToString("") { "%02x".format(it) } == CERTIFICATE
        }
    }
}
