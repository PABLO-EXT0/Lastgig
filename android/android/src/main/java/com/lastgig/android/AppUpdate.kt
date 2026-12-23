package com.lastgig.android

import android.app.Activity
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.provider.Settings
import androidx.core.content.FileProvider
import java.io.ByteArrayOutputStream
import java.io.File
import java.io.OutputStream
import java.net.HttpURLConnection
import java.net.URL

/** Lets Android's installer read the one folder a downloaded update is in. */
class UpdateProvider : FileProvider()

/**
 * The phone's part of the app's own update. It only fetches and hands over:
 * what may be installed is decided in Rust (`app_update.rs`), and Android
 * refuses anything not signed with this app's certificate.
 */
class AppUpdate(private val activity: Activity) {
    private val folder = File(activity.cacheDir, "update")
    private val apk = File(folder, "Lastgig.apk")

    fun text(url: String, limit: Long): String {
        val bytes = ByteArrayOutputStream()
        fetch(url, limit, bytes)
        return bytes.toString("UTF-8")
    }

    fun download(url: String, limit: Long): String {
        folder.mkdirs()
        apk.delete()
        val part = File(folder, "Lastgig.part")
        try {
            part.outputStream().use { fetch(url, limit, it) }
            check(part.renameTo(apk)) { "The download could not be saved" }
        } finally {
            part.delete()
        }
        return apk.absolutePath
    }

    private fun fetch(address: String, limit: Long, into: OutputStream) {
        val url = URL(address)
        require(url.protocol == "https") { "Updates come over https only" }
        val connection = url.openConnection() as HttpURLConnection
        try {
            connection.connectTimeout = 30_000
            connection.readTimeout = 30_000
            connection.useCaches = false
            val status = connection.responseCode
            check(status == 200) { "The update server answered $status" }
            // GitHub redirects downloads elsewhere; that must be https too.
            check(connection.url.protocol == "https") { "Updates come over https only" }
            connection.inputStream.use { input ->
                val buffer = ByteArray(64 * 1024)
                var received = 0L
                while (true) {
                    val count = input.read(buffer)
                    if (count < 0) break
                    received += count
                    check(received <= limit) { "The download is far too large" }
                    into.write(buffer, 0, count)
                }
            }
        } finally {
            connection.disconnect()
        }
    }

    /** False, with the settings page open, until Lastgig may install apps. */
    fun mayInstall(): Boolean {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O) return true
        if (activity.packageManager.canRequestPackageInstalls()) return true
        val page = Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES)
            .setData(Uri.parse("package:${activity.packageName}"))
        activity.startActivity(page)
        return false
    }

    /** Opens Android's installer, which asks the person before doing anything. */
    fun install(version: String) {
        val info = activity.packageManager.getPackageArchiveInfo(apk.path, 0)
        check(info?.packageName == activity.packageName && info?.versionName == version) {
            "The download is not Lastgig $version"
        }
        val file = FileProvider.getUriForFile(activity, "${activity.packageName}.update", apk)
        val open = Intent(Intent.ACTION_VIEW)
            .setDataAndType(file, "application/vnd.android.package-archive")
            .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK)
        activity.startActivity(open)
    }
}
