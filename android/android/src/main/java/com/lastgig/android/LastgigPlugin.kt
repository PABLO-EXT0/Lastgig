package com.lastgig.android

import android.app.Activity
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Plugin

/** The phone side of Lastgig. It has no commands yet. */
@TauriPlugin
class LastgigPlugin(activity: Activity) : Plugin(activity)
