#!/usr/bin/env bash
# Builds the stand-alone command, dist/eyerobot-VERSION-linux-x86_64-cli.tar.gz.
# Run after the web build, which writes the license file.
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
version="$(cat "$root/VERSION")"
folder="eyerobot-$version"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

(cd "$root" && cargo build --release --locked -p eyerobot-cli)

mkdir -p "$work/$folder" "$root/dist"
cp "$root/target/release/eyerobot" "$root/LICENSE" "$work/$folder/"
cp "$root/client/web/public/licenses.txt" "$work/$folder/THIRD_PARTY_LICENSES.txt"
cat > "$work/$folder/README.txt" <<TXT
EyeRobot $version command line, for Ubuntu 26.04 on x86-64.

    ./eyerobot --help
    ./eyerobot enhance photo.jpg

It uses the system's libgomp1 and Vulkan drivers.
Guide: https://jwkunz.github.io/EyeRobot/practice/command-line.html
TXT
cp "$root/client/web/public/licenses.txt" "$root/dist/eyerobot-$version-licenses.txt"
tar -C "$work" -czf "$root/dist/eyerobot-$version-linux-x86_64-cli.tar.gz" "$folder"
ls -lh "$root/dist/eyerobot-$version-linux-x86_64-cli.tar.gz"
