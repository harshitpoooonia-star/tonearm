#!/bin/bash
# Opens the app marked as downloaded, to see what macOS tells a person who just got it.
set -u
rm -rf /tmp/got; mkdir /tmp/got; cp dist/Tonearm.dmg /tmp/got/
xattr -w com.apple.quarantine "0083;$(printf %x "$(date +%s)");Safari;" /tmp/got/Tonearm.dmg
hdiutil attach -quiet /tmp/got/Tonearm.dmg; cp -R /Volumes/Tonearm/Tonearm.app /tmp/got/; hdiutil detach -quiet /Volumes/Tonearm
xattr -w com.apple.quarantine "0083;$(printf %x "$(date +%s)");Safari;" /tmp/got/Tonearm.app
spctl --status; spctl --assess --type execute --verbose=4 /tmp/got/Tonearm.app
open /tmp/got/Tonearm.app; sleep 8; screencapture -x dist/gate.png
pgrep -x tonearm && echo "it ran" || echo "macOS did not let it run"
pkill -x tonearm; pkill -x CoreServicesUIAgent; true
