package com.lastgig.android

import android.view.Gravity
import android.graphics.drawable.LayerDrawable
import android.graphics.drawable.ColorDrawable
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.ViewCompat
import androidx.core.graphics.Insets
import android.view.View
import android.Manifest
import android.app.Activity
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.Color
import android.net.Uri
import android.os.Build
import android.provider.Settings
import android.webkit.WebView
import androidx.activity.result.ActivityResult
import androidx.core.app.ActivityCompat
import androidx.core.content.ContextCompat
import androidx.core.view.WindowCompat
import app.tauri.annotation.ActivityCallback
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import com.lastgig.android.block.Blocker
import com.lastgig.android.block.UnderpassBlocker
import com.lastgig.android.block.VpnBlocker
import com.lastgig.android.block.isSystem
import org.json.JSONArray
import kotlin.concurrent.thread

@InvokeArg
class SnapshotArgs {
    var since: Long = 0
}

@InvokeArg
class DownloadArgs {
    var bytes: Long = 0
}

@InvokeArg
class CopyArgs {
    var text: String = ""
}

@InvokeArg
class FetchArgs {
    var url: String = ""
    var limit: Long = 0
}

@InvokeArg
class InstallArgs {
    var version: String = ""
}

@InvokeArg
class PauseArgs {
    var apps: Array<String> = emptyArray()
    var replaceOtherVpn: Boolean = false
    /** The page skipped the VPN slot question, so the slot must not be taken. */
    var underpassOnly: Boolean = false
}

/** The phone side of Lastgig. */
@TauriPlugin
class LastgigPlugin(private val activity: Activity) : Plugin(activity) {
    private val usage = Usage(activity)
    private val blocker: Blocker = VpnBlocker
    private val underpass = UnderpassBlocker
    private val update = AppUpdate(activity)

    // The app fits between the phone's bars. Drawn under them, the page could be
    // dragged by the height of a bar, with a side bar showing.
    private fun fitScreen(webView: WebView) {
        webView.overScrollMode = View.OVER_SCROLL_NEVER
        webView.isVerticalScrollBarEnabled = false
        webView.isHorizontalScrollBarEnabled = false
        webView.settings.setSupportZoom(false)
        val content = activity.findViewById<View>(android.R.id.content)
        // The app's colour behind the status bar, its tab bar's behind the navigation bar.
        val bars = LayerDrawable(arrayOf(ColorDrawable(Color.parseColor("#0b2430")), ColorDrawable(Color.parseColor("#112d39"))))
        bars.setLayerGravity(1, Gravity.BOTTOM or Gravity.FILL_HORIZONTAL)
        content.background = bars
        ViewCompat.setOnApplyWindowInsetsListener(content) { view, insets ->
            val types = WindowInsetsCompat.Type.systemBars() or
                WindowInsetsCompat.Type.displayCutout() or WindowInsetsCompat.Type.ime()
            val edge = insets.getInsets(types)
            view.setPadding(edge.left, edge.top, edge.right, edge.bottom)
            bars.setLayerHeight(1, insets.getInsets(WindowInsetsCompat.Type.navigationBars()).bottom)
            // Zeroed, not consumed: the page must not leave room for the bars again.
            WindowInsetsCompat.Builder(insets).setInsets(types, Insets.NONE).build()
        }
        content.requestApplyInsets()
    }

    /**
     * The screen is dark whatever the phone's theme, so the system bars need light
     * icons. MainActivity's enableEdgeToEdge() picks them by the phone's theme.
     */
    override fun load(webView: WebView) {
        super.load(webView)
        activity.runOnUiThread { fitScreen(webView) }
        activity.runOnUiThread {
            webView.setBackgroundColor(Color.parseColor("#0b2430"))
            val window = activity.window
            val bars = WindowCompat.getInsetsController(window, window.decorView)
            bars.isAppearanceLightStatusBars = false
            bars.isAppearanceLightNavigationBars = false
            window.navigationBarColor = Color.TRANSPARENT
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                window.isNavigationBarContrastEnforced = false
            }
        }
    }

    @Command
    fun usageAccess(invoke: Invoke) {
        val result = JSObject()
        result.put("granted", usage.granted())
        result.put("device", usage.device())
        invoke.resolve(result)
    }

    @Command
    fun openUsageAccess(invoke: Invoke) {
        val list = Intent(Settings.ACTION_USAGE_ACCESS_SETTINGS)
        val own = Intent(Settings.ACTION_USAGE_ACCESS_SETTINGS)
            .setData(Uri.parse("package:${activity.packageName}"))
        try {
            // Not every phone can open the page for one app.
            try {
                activity.startActivity(own)
            } catch (e: Exception) {
                activity.startActivity(list)
            }
            invoke.resolve()
        } catch (e: Exception) {
            invoke.reject("Open Settings and search for \"Usage access\". ${e.message}")
        }
    }

    @Command
    fun snapshot(invoke: Invoke) {
        val since = invoke.parseArgs(SnapshotArgs::class.java).since
        inBackground(invoke) { usage.snapshot(since) }
    }

    @Command
    fun downloadTestFile(invoke: Invoke) {
        val bytes = invoke.parseArgs(DownloadArgs::class.java).bytes
        inBackground(invoke) { TestDownload(activity).run(bytes) }
    }

    @Command
    fun copyText(invoke: Invoke) {
        val text = invoke.parseArgs(CopyArgs::class.java).text
        activity.runOnUiThread {
            val clipboard = activity.getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
            clipboard.setPrimaryClip(ClipData.newPlainText("Lastgig test", text))
            invoke.resolve()
        }
    }

    // The four below are for the app's own update. Rust calls them; they are not
    // in the plugin's permissions, so the web page can't.

    @Command
    fun fetchText(invoke: Invoke) {
        val args = invoke.parseArgs(FetchArgs::class.java)
        inBackground(invoke) { JSObject().also { it.put("text", update.text(args.url, args.limit)) } }
    }

    @Command
    fun downloadUpdate(invoke: Invoke) {
        val args = invoke.parseArgs(FetchArgs::class.java)
        inBackground(invoke) { JSObject().also { it.put("path", update.download(args.url, args.limit)) } }
    }

    @Command
    fun mayInstall(invoke: Invoke) {
        activity.runOnUiThread {
            try {
                invoke.resolve(JSObject().also { it.put("allowed", update.mayInstall()) })
            } catch (e: Exception) {
                invoke.reject("Allow Lastgig under Settings, Install unknown apps. ${e.message}")
            }
        }
    }

    @Command
    fun installUpdate(invoke: Invoke) {
        val version = invoke.parseArgs(InstallArgs::class.java).version
        activity.runOnUiThread {
            try {
                update.install(version)
                invoke.resolve()
            } catch (e: Exception) {
                invoke.reject("${e.javaClass.simpleName}: ${e.message}")
            }
        }
    }

    @Command
    fun pauseStatus(invoke: Invoke) {
        activity.runOnUiThread { underpass.refresh(activity) { resolvePause(invoke, null) } }
    }

    /** Apps with a launcher icon, which are the ones that can be offered for pausing. */
    @Command
    fun pausableApps(invoke: Invoke) {
        inBackground(invoke) {
            val packages = activity.packageManager
            val launcher = Intent(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_LAUNCHER)
            val rows = JSONArray()
            packages.queryIntentActivities(launcher, 0)
                .map { it.activityInfo.applicationInfo }
                .distinctBy { it.packageName }
                .filter { it.packageName != activity.packageName && !isSystem(it.uid) }
                .map { packages.getApplicationLabel(it).toString() to it }
                .sortedBy { it.first.lowercase() }
                .forEach { (label, app) ->
                    val row = JSObject()
                    row.put("package", app.packageName)
                    row.put("label", label)
                    row.put("uid", app.uid)
                    rows.put(row)
                }
            JSObject().also { it.put("apps", rows) }
        }
    }

    /** The whole list of paused apps. Call it only from something the user tapped. */
    @Command
    fun setPaused(invoke: Invoke) {
        val args = invoke.parseArgs(PauseArgs::class.java)
        activity.runOnUiThread {
            try {
                val apps = args.apps.toSet() - activity.packageName
                if (apps.isEmpty()) {
                    resumeEverything(invoke)
                } else if (blocker.status().apps.isNotEmpty()) {
                    startPause(invoke, apps)
                } else {
                    val wasThroughUnderpass = underpass.status().apps.isNotEmpty()
                    underpass.refresh(activity) {
                        try {
                            when {
                                underpass.available -> pauseThroughUnderpass(invoke, apps)
                                underpass.unconfirmed ->
                                    invoke.reject("Underpass isn’t answering, so the pause can’t be changed. Try again.")
                                // It ended under us: say so, don't take the VPN slot instead.
                                wasThroughUnderpass -> resolvePause(invoke, "off")
                                args.underpassOnly ->
                                    invoke.reject("Underpass is not connected any more. Try again.")
                                else -> pauseBySlot(invoke, apps, args.replaceOtherVpn)
                            }
                        } catch (e: Exception) {
                            invoke.reject("${e.javaClass.simpleName}: ${e.message}")
                        }
                    }
                }
            } catch (e: Exception) {
                invoke.reject("${e.javaClass.simpleName}: ${e.message}")
            }
        }
    }

    private fun pauseBySlot(invoke: Invoke, apps: Set<String>, replaceOtherVpn: Boolean) {
        if (blocker.otherVpnActive(activity) && !replaceOtherVpn) {
            // Stop here: even asking Android for consent can drop the other VPN.
            resolvePause(invoke, "otherVpn")
            return
        }
        val consent = blocker.consentIntent(activity)
        if (consent == null) {
            startPause(invoke, apps)
        } else {
            startActivityForResult(invoke, consent, "vpnConsent")
        }
    }

    private fun pauseThroughUnderpass(invoke: Invoke, apps: Set<String>) {
        // Our own VPN pause cannot be up while Underpass is; this clears its old ending.
        blocker.unblock()
        underpass.block(activity, apps) { error ->
            if (error == null) {
                resolvePause(invoke, "on")
                askToNotify()
            } else {
                invoke.reject(error)
            }
        }
    }

    @ActivityCallback
    fun vpnConsent(invoke: Invoke, result: ActivityResult) {
        if (result.resultCode == Activity.RESULT_OK) {
            val apps = invoke.parseArgs(PauseArgs::class.java).apps.toSet() - activity.packageName
            startPause(invoke, apps)
        } else {
            resolvePause(invoke, "denied")
        }
    }

    @Command
    fun resumeAll(invoke: Invoke) {
        activity.runOnUiThread { resumeEverything(invoke) }
    }

    private fun resumeEverything(invoke: Invoke) {
        blocker.unblock()
        underpass.resume { error ->
            if (error == null) resolvePause(invoke, "off") else invoke.reject(error)
        }
    }

    private fun startPause(invoke: Invoke, apps: Set<String>) {
        underpass.forget()
        blocker.block(activity, apps) { error ->
            if (error == null) {
                resolvePause(invoke, "on")
                askToNotify()
            } else {
                invoke.reject(error)
            }
        }
    }

    private fun resolvePause(invoke: Invoke, outcome: String?) {
        val slot = blocker.status()
        val tunnel = underpass.status()
        val through = tunnel.apps.isNotEmpty()
        val paused = if (through) tunnel.apps else slot.apps
        val result = JSObject()
        result.put("outcome", outcome ?: if (paused.isEmpty()) "off" else "on")
        result.put("paused", JSONArray(paused))
        result.put("underpass", through || underpass.available)
        result.put("unconfirmed", through && underpass.unconfirmed)
        result.put("otherVpn", !(through || underpass.available) && blocker.otherVpnActive(activity))
        if (paused.isEmpty()) (slot.endedBy ?: tunnel.endedBy)?.let { result.put("endedBy", it) }
        invoke.resolve(result)
    }

    /** Without this the "Resume all" notification stays hidden. Pausing works either way. */
    private fun askToNotify() {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) return
        val permission = Manifest.permission.POST_NOTIFICATIONS
        if (ContextCompat.checkSelfPermission(activity, permission) != PackageManager.PERMISSION_GRANTED) {
            ActivityCompat.requestPermissions(activity, arrayOf(permission), 0)
        }
    }

    private fun inBackground(invoke: Invoke, work: () -> JSObject) {
        thread {
            try {
                invoke.resolve(work())
            } catch (e: Exception) {
                invoke.reject("${e.javaClass.simpleName}: ${e.message}")
            }
        }
    }
}
