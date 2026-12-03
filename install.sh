#!/bin/bash
# Install or update VoxKey on macOS.
#
#   curl -fsSL https://raw.githubusercontent.com/oneill4789/voxkey/main/install.sh | bash
#
# Downloads the latest release, copies VoxKey.app into /Applications and
# opens it. Files fetched with curl are not quarantined by macOS, so there is
# no "Apple could not verify" warning. Read this script before running it.
set -euo pipefail

if [ "$(uname -s)" != "Darwin" ]; then
  echo "This installer is for macOS. On Windows, download VoxKey-Windows-setup.exe from"
  echo "https://github.com/oneill4789/voxkey/releases/latest"
  exit 1
fi

URL="https://github.com/oneill4789/voxkey/releases/latest/download/VoxKey-macOS.dmg"
DEST="/Applications"
[ -w "$DEST" ] || DEST="$HOME/Applications"
mkdir -p "$DEST"

TMP="$(mktemp -d)"
MNT=""
cleanup() {
  [ -n "$MNT" ] && hdiutil detach "$MNT" -quiet || true
  rm -rf "$TMP"
}
trap cleanup EXIT

echo "Downloading VoxKey..."
curl -fL --progress-bar "$URL" -o "$TMP/VoxKey.dmg"

MNT="$TMP/mount"
mkdir -p "$MNT"
hdiutil attach "$TMP/VoxKey.dmg" -nobrowse -readonly -quiet -mountpoint "$MNT"

# The app's process is named "voxkey". A running old copy would otherwise
# receive the new launch and keep running the old version.
if pgrep -x voxkey >/dev/null || pgrep -x VoxKey >/dev/null; then
  echo "Quitting the running copy..."
  osascript -e 'quit app "VoxKey"' >/dev/null 2>&1 || true
  for _ in 1 2 3 4 5 6 7 8 9 10; do
    pgrep -x voxkey >/dev/null || pgrep -x VoxKey >/dev/null || break
    sleep 0.5
  done
  pkill -x voxkey 2>/dev/null || true
  pkill -x VoxKey 2>/dev/null || true
  sleep 0.5
fi

echo "Installing to $DEST/VoxKey.app..."
if [ -d "$DEST/VoxKey.app" ]; then
  mv "$DEST/VoxKey.app" "$TMP/VoxKey-old.app"
fi
ditto "$MNT/VoxKey.app" "$DEST/VoxKey.app"
xattr -dr com.apple.quarantine "$DEST/VoxKey.app" 2>/dev/null || true

open "$DEST/VoxKey.app"
echo
echo "VoxKey is installed and running in your menu bar."
echo "First time? Paste your OpenRouter key in Settings, then allow Microphone and"
echo "Accessibility (System Settings > Privacy & Security) when asked."
