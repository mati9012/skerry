#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")"
set=$(mktemp -d)/skerry.iconset
mkdir -p "$set"
for size in 16 32 128 256 512; do
  sips -s format png -z $size $size icon.svg --out "$set/icon_${size}x$size.png" >/dev/null
  sips -s format png -z $((size * 2)) $((size * 2)) icon.svg --out "$set/icon_${size}x$size@2x.png" >/dev/null
done
iconutil -c icns "$set" -o skerry.icns
cp "$set/icon_256x256.png" icon.png
