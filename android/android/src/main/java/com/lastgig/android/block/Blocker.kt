package com.lastgig.android.block

import android.content.Context
import android.content.Intent

/**
 * What the rest of the app may ask of whatever does the blocking. This folder
 * uses nothing from the rest of the plugin, so another app can take it whole.
 * Call every function on the main thread.
 */
interface Blocker {
    fun status(): BlockStatus

    /** True when a VPN that isn't ours is up, or when that can't be ruled out. */
    fun otherVpnActive(context: Context): Boolean

    /**
     * Android's VPN question, or null when it was already answered. Asking can by
     * itself disconnect another VPN app, so call this only after the user asked
     * to pause and, if [otherVpnActive], agreed to lose the other VPN.
     */
    fun consentIntent(context: Context): Intent?

    /**
     * Cuts internet for exactly [apps] (package names), replacing the earlier
     * list. An empty list switches off. [done] gets null, or why it failed; after
     * a failure nothing is paused.
     */
    fun block(context: Context, apps: Set<String>, done: (String?) -> Unit)

    /** Lifts every pause and gives the VPN slot back. */
    fun unblock()
}

/**
 * [apps] are the ones cut off right now. [endedBy] says why pausing last ended
 * without the user asking for it: "revoked" (another VPN, or switched off in
 * Android's settings), "destroyed" or "failed".
 */
data class BlockStatus(val apps: List<String>, val endedBy: String?)
