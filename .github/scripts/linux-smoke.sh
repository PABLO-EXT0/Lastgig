#!/usr/bin/env bash
# Starts the built app and passes only if its window appears and it stays up.
# Needs an X display (run it under xvfb-run).
set -euo pipefail

WEBKIT_DISABLE_DMABUF_RENDERER=1 target/release/lastgig &
APP=$!
trap 'kill "$APP" 2>/dev/null || true' EXIT

# The title, not the class: GTK also makes a hidden helper window with that class.
window() {
  xwininfo -root -tree | grep -E '^ *0x[0-9a-f]+ "Lastgig":'
}

for _ in $(seq 60); do
  window >/dev/null && break
  sleep 1
done
sleep 5
kill -0 "$APP"
window
echo "Window is open"
