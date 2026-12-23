#!/usr/bin/env bash
# Checks that the AppImage carries the helper exactly as it was built, where the
# app looks for it. The bundler has tools that rewrite programs.
set -euo pipefail

built=$PWD/target/x86_64-unknown-linux-musl/release/lastgig-helper
images=("$PWD"/target/release/bundle/appimage/*.AppImage)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
cd "$work"
"${images[0]}" --appimage-extract >/dev/null
test -x squashfs-root/usr/bin/lastgig
test -x squashfs-root/usr/share/lastgig-helper/lastgig-helper
cmp "$built" squashfs-root/usr/share/lastgig-helper/lastgig-helper
echo "The AppImage carries the helper"
