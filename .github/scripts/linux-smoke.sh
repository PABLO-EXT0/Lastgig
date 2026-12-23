#!/usr/bin/env bash
# Starts the built app and passes only if its window appears and it stays up.
# Needs an X display (run it under xvfb-run).
set -euo pipefail

WEBKIT_DISABLE_DMABUF_RENDERER=1 target/release/lastgig &
APP=$!
trap 'kill "$APP" 2>/dev/null || true' EXIT

for _ in $(seq 60); do
  xwininfo -root -tree | grep -q '"Lastgig"' && break
  sleep 1
done
xwininfo -root -tree | grep '"Lastgig"'
sleep 5
kill -0 "$APP"
echo "Window is open"
