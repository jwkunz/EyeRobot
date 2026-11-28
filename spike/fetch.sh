#!/usr/bin/env bash
# Downloads the spike's pinned, checksummed dependencies into third_party/ and
# converts the two "compact general" models to ncnn.
#
#   spike/fetch.sh [DEST]        DEST defaults to <repo>/third_party
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
dest="${1:-$here/../third_party}"
ncnn=https://github.com/Tencent/ncnn/releases/download/20261020
esrgan=https://github.com/xinntao/Real-ESRGAN/releases/download/v0.2.5.0

get() { # URL FILE SHA256
  mkdir -p "$(dirname "$2")"
  [ -f "$2" ] || curl -fsSL -o "$2" "$1"
  echo "$3  $2" | sha256sum --check --quiet
}

get "$ncnn/ncnn-20261020-ubuntu-2604.zip" "$dest/ncnn/ncnn.zip" \
  c4d6646e0416f4dc05358910315eb1e9f5c0727e0ab397a72dce6a203dfaa19e
get "$esrgan/realesrgan-ncnn-vulkan-20220424-ubuntu.zip" "$dest/realesrgan-bin/re.zip" \
  e5aa6eb131234b87c0c51f82b89390f5e3e642b7b70f2b9bbe95b6a285a40c96
get "$esrgan/realesr-general-x4v3.pth" "$dest/weights/realesr-general-x4v3.pth" \
  8dc7edb9ac80ccdc30c3a5dca6616509367f05fbc184ad95b731f05bece96292
get "$esrgan/realesr-general-wdn-x4v3.pth" "$dest/weights/realesr-general-wdn-x4v3.pth" \
  1641f8c4464b9f097c9fdda5589273713f67cf59f3d909e0bd688f0cee269dca

unzip -qn "$dest/ncnn/ncnn.zip" -d "$dest/ncnn"
unzip -qn "$dest/realesrgan-bin/re.zip" -d "$dest/realesrgan-bin"

mkdir -p "$dest/converted"
for m in realesr-general-x4v3 realesr-general-wdn-x4v3; do
  python3 -I "$here/../scripts/convert_srvgg.py" "$dest/weights/$m.pth" "$dest/converted/$m"
done
