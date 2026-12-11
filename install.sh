#!/bin/sh
# Installs the latest nospace release into /Applications (macOS).
#   curl -fsSL https://raw.githubusercontent.com/ayushd03/nospace/main/install.sh | sh
# Set NOSPACE_DIR to install somewhere else.
set -eu

REPO="https://github.com/ayushd03/nospace"
URL="${NOSPACE_URL:-$REPO/releases/latest/download/nospace-macos-universal.tar.gz}"
DEST="${NOSPACE_DIR:-/Applications}"

if [ "$(uname -s)" != "Darwin" ]; then
  echo "This script installs the macOS app. On other systems, build from source: $REPO#from-source" >&2
  exit 1
fi

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

echo "Downloading nospace..."
if ! curl -fsSL "$URL" -o "$tmp/nospace.tar.gz"; then
  echo "Could not download a release. Build from source instead: $REPO#from-source" >&2
  exit 1
fi
tar -xzf "$tmp/nospace.tar.gz" -C "$tmp"

if [ ! -d "$tmp/nospace.app" ]; then
  echo "The download did not contain nospace.app." >&2
  exit 1
fi

mkdir -p "$DEST"
rm -rf "$DEST/nospace.app"
mv "$tmp/nospace.app" "$DEST/nospace.app"

echo "Installed $DEST/nospace.app"
open "$DEST/nospace.app" 2>/dev/null || true
