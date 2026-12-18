#!/usr/bin/env bash
# Restore app-icon.png from its base64 sidecar, then regenerate all platform icons.
set -e
cd "$(dirname "$0")/.."

if [ -f app-icon.png ]; then
  echo "app-icon.png already exists — nothing to do."
  exit 0
fi
if [ ! -f app-icon.png.b64 ]; then
  echo "app-icon.png.b64 not found!" >&2
  exit 1
fi

base64 -d app-icon.png.b64 > app-icon.png
echo "app-icon.png restored ($(wc -c < app-icon.png) bytes)."
echo "Now run: npx tauri icon app-icon.png"
