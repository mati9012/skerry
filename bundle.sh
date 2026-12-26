#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")"
cargo build --release --workspace
app=dist/Skerry.app
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Frameworks"
cp Info.plist "$app/Contents/"
cp target/release/skerry "$app/Contents/MacOS/"
cp target/release/libskerry_media.dylib "$app/Contents/Frameworks/"
codesign --force --sign - "$app/Contents/Frameworks/libskerry_media.dylib"
codesign --force --sign - "$app"
echo "$app"
