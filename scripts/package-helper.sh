#!/usr/bin/env bash
# Packs the Linux helper and its install scripts into one download.
# Usage: scripts/package-helper.sh <version> <lastgig-helper binary> <out folder>
set -euo pipefail

VERSION=$1
BINARY=$2
OUT=$3
HERE=$(dirname "$0")

WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
DIR="$WORK/lastgig-helper-$VERSION"
mkdir "$DIR"
install -m 755 "$BINARY" "$DIR/lastgig-helper"
install -m 755 "$HERE/helper-linux/install.sh" "$HERE/helper-linux/uninstall.sh" "$DIR/"
mkdir -p "$OUT"
tar -czf "$OUT/lastgig-helper-$VERSION-linux-x86_64.tar.gz" --owner=0 --group=0 \
  -C "$WORK" "lastgig-helper-$VERSION"
