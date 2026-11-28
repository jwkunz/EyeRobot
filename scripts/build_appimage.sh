#!/usr/bin/env bash
# Builds the desktop download, dist/eyerobot-VERSION-x86_64.AppImage.
# Run on Ubuntu 26.04, after scripts/fetch_deps.py and `npm ci` in client/web.
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
version="$(cat "$root/VERSION")"
bundles="$root/target/release/bundle/appimage"

# The AppImage tool's own `strip` is too old for Ubuntu 26.04's libraries.
export NO_STRIP=true

rm -rf "$bundles"
(cd "$root/client/web" && npm run tauri -- build --bundles appimage)

mkdir -p "$root/dist"
out="$root/dist/eyerobot-$version-x86_64.AppImage"
cp "$bundles"/*.AppImage "$out"
chmod +x "$out"
python3 -I "$root/scripts/appimage_libraries.py" "$out" "$root/dist/eyerobot-$version-appimage-libraries.txt"
ls -lh "$out"
