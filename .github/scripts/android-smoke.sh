#!/usr/bin/env bash
# Installs the APK on the running emulator and passes only if the app's screen
# comes up and stays up.
set -euo pipefail

APK=$1
adb install "$APK"
adb logcat -c
adb shell am start -W -n com.lastgig.app/.MainActivity
sleep 15
if ! adb shell pidof com.lastgig.app || ! adb shell dumpsys activity activities | grep -E 'ResumedActivity.*com\.lastgig\.app'; then
  adb logcat -d | grep -E -A 30 'FATAL EXCEPTION|RustStdoutStderr|AndroidRuntime' || true
  exit 1
fi
if adb logcat -d | grep -E -A 30 'FATAL EXCEPTION'; then
  exit 1
fi
echo "Screen is open"
