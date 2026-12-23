#!/usr/bin/env bash
# Copies the files a release is made of, and nothing else, out of the downloaded
# artifacts (one folder per artifact) into a new folder.
# Usage: RELEASE_VERSION=1.2.3 scripts/collect-release.sh <downloads> <new folder>
set -euo pipefail

SRC=$1
OUT=$2
VERSION=${RELEASE_VERSION:?}

mkdir "$OUT"
take() {
  local file="$SRC/$1/$2"
  if [ -L "$SRC/$1" ] || [ -L "$file" ] || [ ! -f "$file" ] || [ ! -s "$file" ]; then
    echo "Refusing to release: $1/$2 is missing, empty or not a plain file" >&2
    exit 1
  fi
  cp -- "$file" "$OUT/$2"
}

take linux-artifacts "Lastgig_${VERSION}_amd64.AppImage"
take linux-artifacts "Lastgig_${VERSION}_amd64.deb"
take linux-artifacts "lastgig-helper-${VERSION}-linux-x86_64.tar.gz"
take windows-artifacts "Lastgig_${VERSION}_x64-setup.exe"
take android-artifacts "Lastgig-${VERSION}-android-arm64.apk"

# The updater does not carry these two; a checksum is what a download by hand
# can be compared with.
cd "$OUT"
for file in "Lastgig_${VERSION}_amd64.deb" "lastgig-helper-${VERSION}-linux-x86_64.tar.gz"; do
  sha256sum "$file" >"$file.sha256"
done
