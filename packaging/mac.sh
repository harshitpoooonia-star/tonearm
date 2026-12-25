#!/bin/sh
# Builds dist/Tonearm.dmg and dist/Tonearm.zip for Apple silicon and Intel. Set SIGN to a Developer ID to sign for others.
set -eu
cd "$(dirname "$0")/.."
export MACOSX_DEPLOYMENT_TARGET=13.0
for t in aarch64 x86_64; do cargo build --release --target $t-apple-darwin; done
app=dist/Tonearm.app
rm -rf "$app"; mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
lipo -create -output "$app/Contents/MacOS/tonearm" target/aarch64-apple-darwin/release/tonearm target/x86_64-apple-darwin/release/tonearm
cp packaging/Info.plist "$app/Contents/"
cp packaging/icon.icns "$app/Contents/Resources/"
codesign --force --sign "${SIGN:--}" "$app"
ditto -c -k --keepParent "$app" dist/Tonearm.zip
# the usual window: the app next to a link to Applications
dmg=$(mktemp -d); cp -R "$app" "$dmg/"; ln -s /Applications "$dmg/Applications"
hdiutil create -quiet -ov -fs HFS+ -format UDZO -volname Tonearm -srcfolder "$dmg" dist/Tonearm.dmg
