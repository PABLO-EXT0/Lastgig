package com.lastgig.android

import android.app.Activity
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.graphics.Color
import android.net.Uri
import android.os.Build
import android.provider.Settings
import android.webkit.WebView
import androidx.core.view.WindowCompat
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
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

/** The phone side of Lastgig. */
@TauriPlugin
class LastgigPlugin(private val activity: Activity) : Plugin(activity) {
    private val usage = Usage(activity)

    /**
     * The screen is dark whatever the phone's theme, so the system bars need light
     * icons. MainActivity's enableEdgeToEdge() picks them by the phone's theme.
     */
    override fun load(webView: WebView) {
        super.load(webView)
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
