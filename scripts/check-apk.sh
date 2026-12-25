#!/usr/bin/env bash
# Fails if the release APK lost a class that is only built by reflection. Debug
# builds are not minified, so nothing else catches this before a phone does.
# Usage: scripts/check-apk.sh <apk>   (needs aapt2 or aapt, and dexdump)
set -euo pipefail

apk=$1
tool() { command -v "$1" || find "${ANDROID_HOME:?}/build-tools" -name "$1" | sort -V | tail -n 1; }
dexdump=$(tool dexdump)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

aapt=$(tool aapt2)
if [ -n "$aapt" ]; then
  "$aapt" dump xmltree --file AndroidManifest.xml "$apk" > "$work/manifest"
else
  "$(tool aapt)" dump xmltree "$apk" AndroidManifest.xml > "$work/manifest"
fi
unzip -q "$apk" 'classes*.dex' -d "$work"
for dex in "$work"/classes*.dex; do "$dexdump" "$dex"; done > "$work/dex"

# Every class that has a constructor taking nothing.
awk -F"'" '
  /Class descriptor/ { class = $2 }
  /^ +name +:/ { name = $2 }
  /^ +type +:/ && name == "<init>" && $2 == "()V" { print class }
' "$work/dex" > "$work/buildable"

registrars=$(grep -oE 'com\.google\.firebase\.components:[A-Za-z0-9_.$]+' "$work/manifest" | cut -d: -f2 | sort -u)
grep -q 'BarcodeRegistrar$' <<< "$registrars" || { echo "The code scanner is missing from the manifest" >&2; exit 1; }
failed=0
for class in $registrars; do
  if ! grep -qxF "L${class//.//};" "$work/buildable"; then
    echo "$class cannot be built: its constructor was removed" >&2
    failed=1
  fi
done
exit "$failed"
