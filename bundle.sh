#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")"
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
cargo build --release --locked --workspace
app=dist/Skerry.app
rm -rf "$app"
mkdir -p "$app/Contents/"{MacOS,Frameworks,Resources}
sed "s/VERSION/$version/g" Info.plist > "$app/Contents/Info.plist"
cp assets/skerry.icns "$app/Contents/Resources/"
cp target/release/skerry "$app/Contents/MacOS/"
cp target/release/libskerry_media.dylib "$app/Contents/Frameworks/"
codesign --force --options runtime --sign - "$app/Contents/Frameworks/libskerry_media.dylib"
codesign --force --options runtime --entitlements Entitlements.plist --sign - "$app"
codesign --verify --strict "$app"
echo "$app"
if [ "${1:-}" = --dmg ]; then
  rm -rf target/dmg
  mkdir -p target/dmg
  cp -R "$app" target/dmg/
  ln -s /Applications target/dmg/Applications
  hdiutil create -volname Skerry -srcfolder target/dmg -format UDZO -ov "dist/Skerry-$version.dmg"
fi
