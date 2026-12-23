#!/usr/bin/env bash
# Installs the deb and the helper download on the runner, and checks that the
# service runs and that removing either takes it away.
set -euo pipefail

UNIT=/etc/systemd/system/lastgig-helper.service
BINARY=/usr/local/lib/lastgig/lastgig-helper

running() {
  sleep 3
  systemctl is-active lastgig-helper || {
    sudo journalctl -u lastgig-helper --no-pager | tail -n 40
    return 1
  }
  # What it says it cannot do, if anything.
  sudo journalctl -u lastgig-helper --no-pager | tail -n 20
}
removed() {
  if systemctl is-active lastgig-helper; then return 1; fi
  test ! -e "$UNIT"
  test ! -e "$BINARY"
}

sudo apt-get install -y ./target/release/bundle/deb/*.deb
running
grep -F -- "--uid $(id -u) --app \"/usr/bin/lastgig\"" "$UNIT"
sudo apt-get remove -y lastgig
removed

work=$(mktemp -d)
scripts/package-helper.sh 0.0.0 target/x86_64-unknown-linux-musl/release/lastgig-helper "$work"
tar -xzf "$work"/lastgig-helper-0.0.0-linux-x86_64.tar.gz -C "$work"
"$work"/lastgig-helper-0.0.0/install.sh
running
grep -F -- "--uid $(id -u) --any-app" "$UNIT"
"$work"/lastgig-helper-0.0.0/uninstall.sh
removed

# What the app does for the AppImage, with sudo in place of pkexec.
helper=target/x86_64-unknown-linux-musl/release/lastgig-helper
script=$(grep -v -e '^#' -e '^$' src-tauri/src/helper_setup/setup.sh)
# The redirect is meant to be read as this user, as pkexec is handed it.
# shellcheck disable=SC2024
sudo sh -c "$script" sh "$(sha256sum <"$helper" | cut -d' ' -f1)" <"$helper"
running
grep -F -- "--uid $(id -u) --any-app" "$UNIT"
sudo "$BINARY" uninstall
removed
