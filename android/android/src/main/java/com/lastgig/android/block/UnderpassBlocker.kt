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

private const val STATUS_LIMIT_MS = 5_000L

/** Underpass itself gives a change 20 s. */
private const val CHANGE_LIMIT_MS = 25_000L
private const val RETRY_MS = 5_000L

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

    /** True when [status] lists apps but Underpass did not say whether they are still paused. */
    var unconfirmed = false
        private set

    private var applied: List<String> = emptyList()
    private var endedBy: String? = null
    private var context: Context? = null

    /** A resume is owed until Underpass acknowledges it. */
    private var releasing = false

    /** What [endedBy] becomes once it does. Null when the user asked. */
    private var releaseReason: String? = null

    /** Goes up with every change asked for, so an older answer is ignored. */
    private var turn = 0

    /** Underpass lifts the pause when the process that owns this dies. */
    private val token = Binder()
    private val calls = Executors.newSingleThreadExecutor()
    private val main = Handler(Looper.getMainLooper())

    /** While the service runs it does the asking again; without it, this does. */
    private val retry = Runnable {
        val context = context
        if (service == null && context != null && (releasing || unconfirmed)) refresh(context) {}
    }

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
        if (releasing) {
            release { done() }
            return
        }
        val asked = turn
        call("status") { answer ->
            val reply = answer as? Answer.Reply
            available = reply != null && reply.error == null && reply.connected
            when {
                asked != turn -> done()
                answer is Answer.Gone -> {
                    ended("underpass")
                    done()
                }
                reply == null || reply.error != null -> {
                    unsure()
                    done()
                }
                reply.apps.isNotEmpty() -> {
                    // Also when we thought none were paused: they are, so say so.
                    applied = reply.apps.sorted()
                    unconfirmed = false
                    endedBy = null
                    if (keepService() != null) lost("failed")
                    done()
                }
                applied.isEmpty() -> done()
                reply.connected -> {
                    // Still connected and blocking nothing: the user resumed there.
                    ended("resumed")
                    done()
                }
                else -> {
                    // It may still hold the list for when it is back, so take that away.
                    releasing = true
                    releaseReason = "underpass"
                    release { done() }
                }
            }
        }
    }

    override fun block(context: Context, apps: Set<String>, done: (String?) -> Unit) {
        if (apps.isEmpty()) {
            resume(done)
            return
        }
        this.context = context.applicationContext
        val asked = ++turn
        releasing = false
        call("pause", apps) { answer ->
            val reply = answer as? Answer.Reply
            if (answer is Answer.Gone) {
                ended("underpass")
                done("Underpass is not connected")
                return@call
            }
            if (reply == null || reply.error != null || !reply.connected) {
                val why = reply?.error ?: (answer as? Answer.Silent)?.why ?: "Underpass is not connected"
                if (asked == turn) {
                    // It may have taken the list all the same, so take it back.
                    releaseReason = if (applied.isEmpty()) null else "failed"
                    releasing = true
                    applied = (applied + apps).distinct().sorted()
                    unconfirmed = true
                    keepService()
                    release {}
                }
                done(why)
                return@call
            }
            applied = reply.apps.sorted()
            unconfirmed = false
            endedBy = null
            if (applied.isEmpty()) {
                service?.shutDown()
                done("None of the chosen apps can be paused")
                return@call
            }
            val failed = keepService()
            if (failed == null) {
                done(null)
            } else {
                // Without the service Android could kill us and lift the pause unseen.
                lost("failed")
                done("${failed.javaClass.simpleName}: ${failed.message}")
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
        releasing = true
        releaseReason = null
        release(done)
    }

    /** Another way of pausing has taken over, so an old ending is no longer news. */
    fun forget() {
        endedBy = null
        releaseReason = null
    }

    /** We can't keep the pause up, so it is lifted. */
    internal fun lost(by: String) {
        turn++
        releasing = true
        releaseReason = if (applied.isEmpty()) null else by
        release {}
    }

    /** Asks Underpass to resume. Nothing is called resumed until it says so. */
    private fun release(done: (String?) -> Unit) {
        val asked = turn
        call("resume") { answer ->
            val reply = answer as? Answer.Reply
            // Apps it still lists are paused, also if we thought none were.
            if (asked == turn && reply != null && reply.apps.isNotEmpty()) applied = reply.apps.sorted()
            val ok = answer is Answer.Gone || (reply != null && reply.error == null && reply.apps.isEmpty())
            available = reply != null && reply.error == null && reply.connected
            if (asked == turn) {
                if (ok || applied.isEmpty()) {
                    ended(releaseReason)
                } else {
                    unsure()
                }
            }
            done(if (ok || applied.isEmpty()) null else "Underpass did not confirm, so the apps may still be paused")
        }
    }

    /** Nothing is paused through Underpass any more, and that is known. */
    private fun ended(by: String?) {
        if (applied.isNotEmpty()) endedBy = by
        applied = emptyList()
        releasing = false
        unconfirmed = false
        main.removeCallbacks(retry)
        service?.shutDown()
    }

    /** No usable answer: keep what we had, say it can't be confirmed, and ask again. */
    private fun unsure() {
        if (applied.isEmpty()) return
        unconfirmed = true
        service?.let { runCatching { it.update() } }
        main.removeCallbacks(retry)
        main.postDelayed(retry, RETRY_MS)
    }

    /** Starts or updates the notification that keeps us alive. Null, or why it couldn't. */
    private fun keepService(): Exception? = try {
        val running = service
        if (running != null) {
            running.update()
        } else {
            val app = context!!
            ContextCompat.startForegroundService(app, Intent(app, UnderpassPauseService::class.java))
        }
        null
    } catch (e: Exception) {
        e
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
        val limit = if (method == "status") STATUS_LIMIT_MS else CHANGE_LIMIT_MS
        calls.execute {
            // Counted from here: waiting behind an earlier call is not Underpass being silent.
            main.postDelayed(tooSlow, limit)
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
