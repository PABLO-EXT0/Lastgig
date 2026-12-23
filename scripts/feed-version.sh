#!/usr/bin/env bash
# Prints the version the update feed serves, or nothing if there is no feed yet.
# Any other answer is an error, so an outage is never read as "nothing released".
set -euo pipefail
URL="https://github.com/${GITHUB_REPOSITORY}/releases/download/lastgig-channel/latest.json"
FEED=$(mktemp)
trap 'rm -f "$FEED"' EXIT
STATUS=$(curl -sSL --retry 5 -o "$FEED" -w '%{http_code}' "$URL")
case "$STATUS" in
  200) jq -er .version "$FEED" ;;
  404) ;;
  *) echo "The update feed answered $STATUS" >&2; exit 1 ;;
esac
