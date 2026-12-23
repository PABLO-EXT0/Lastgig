#!/bin/sh
# Installs the Lastgig helper for you, for the AppImage. Run it from your own
# account; it asks for your password through sudo.
#
# The helper is installed with --any-app: an AppImage is a file you own, so the
# helper cannot tell it apart from your other programs. Any program you run can
# then read the traffic records and pause apps. Other users cannot.
set -eu

here=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
if [ "$(id -u)" -eq 0 ]; then
  case "${SUDO_UID:-${PKEXEC_UID:-}}" in
    "" | 0)
      echo "Run this from your own account, not from a root login." >&2
      exit 1
      ;;
  esac
  "$here/lastgig-helper" install --any-app
else
  sudo "$here/lastgig-helper" install --any-app
fi
echo "The Lastgig helper is installed. To remove it, run uninstall.sh."
