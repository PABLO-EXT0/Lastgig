#!/bin/sh
# Stops and removes the Lastgig helper. Every pause is lifted.
set -eu

here=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
helper=/usr/local/lib/lastgig/lastgig-helper
# If it is already half removed, the downloaded copy finishes the job.
[ -x "$helper" ] || helper="$here/lastgig-helper"
if [ "$(id -u)" -eq 0 ]; then
  "$helper" uninstall
else
  sudo "$helper" uninstall
fi
echo "The Lastgig helper is removed."
