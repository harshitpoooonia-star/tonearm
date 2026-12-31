#!/bin/sh
# Builds dist/Tonearm.dmg and dist/Tonearm.zip for Apple silicon and Intel. To open on other Macs without a warning, set
# SIGN to a "Developer ID Application" certificate and NOTARY to a notarytool keychain profile. Both need Apple's paid program.
set -eu
cd "$(dirname "$0")/.."
export MACOSX_DEPLOYMENT_TARGET=13.0
for t in aarch64 x86_64; do cargo build --release --target $t-apple-darwin; done
app=dist/Tonearm.app
rm -rf "$app"; mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
lipo -create -output "$app/Contents/MacOS/tonearm" target/aarch64-apple-darwin/release/tonearm target/x86_64-apple-darwin/release/tonearm
cp packaging/Info.plist "$app/Contents/"
cp packaging/icon.icns "$app/Contents/Resources/"
(cd assets && find night morning bar -name "*.jpg" | sort | COPYFILE_DISABLE=1 tar --format ustar -cf - -T -) > "$app/Contents/Resources/pictures.tar"
# the colour of switches, unless the user has picked one for all apps
xcrun actool packaging/Assets.xcassets --compile "$app/Contents/Resources" --platform macosx --minimum-deployment-target 13.0 --accent-color AccentColor --output-partial-info-plist "$(mktemp)" > /dev/null
if [ -n "${SIGN:-}" ]; then
  codesign --force --options runtime --timestamp --entitlements packaging/mac.entitlements --sign "$SIGN" "$app"
else
  codesign --force --sign - "$app"
fi
notarize() { [ -z "${NOTARY:-}" ] || xcrun notarytool submit "$1" --keychain-profile "$NOTARY" --wait; }
staple() { [ -z "${NOTARY:-}" ] || xcrun stapler staple "$1"; }
ditto -c -k --keepParent "$app" dist/Tonearm.zip
notarize dist/Tonearm.zip; staple "$app"
ditto -c -k --keepParent "$app" dist/Tonearm.zip
# the usual window: the app next to a link to Applications
dmg=$(mktemp -d); cp -R "$app" "$dmg/"; ln -s /Applications "$dmg/Applications"
# now and then something else on the Mac still looks at the new volume, and hdiutil gives up
for t in 1 2 3 4; do
  hdiutil create -ov -fs HFS+ -format UDZO -volname Tonearm -srcfolder "$dmg" dist/Tonearm.dmg && break
  [ $t -lt 4 ]; sleep 10
done
[ -z "${SIGN:-}" ] || codesign --timestamp --sign "$SIGN" dist/Tonearm.dmg
notarize dist/Tonearm.dmg; staple dist/Tonearm.dmg
