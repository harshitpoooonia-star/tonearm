#!/bin/bash
# Plays a real track in the real Music app on a build machine, then checks the cover, the needle and pause.
# Changes the machine's privacy settings, so it only runs on one that is thrown away afterwards.
set -eu
[ "${CI:-}" = true ] || { echo "only for CI"; exit 1; }
# what a person allows with one click: Tonearm may control Music
db="$HOME/Library/Application Support/com.apple.TCC/TCC.db"
sqlite3 "$db" "insert or replace into access (service, client, client_type, auth_value, auth_reason, auth_version, indirect_object_identifier_type, indirect_object_identifier, flags) values ('kTCCServiceAppleEvents', 'app.tonearm.desktop', 0, 2, 3, 1, 0, 'com.apple.Music', 0)"
t=$(mktemp -d); trap "screencapture -x dist/music-end.png" EXIT
say -o "$t/a.aiff" "$(yes 'round and round it goes' | head -60)"
afconvert -f m4af -d aac "$t/a.aiff" "$t/a.m4a"
music() { osascript -e 'with timeout of 40 seconds' -e "tell application \"Music\"" -e "$1" -e 'end tell' -e 'end timeout'; }
open -a Music; sleep 12
cat > "$t/click.swift" <<'S'
import AppKit
let b = CGDisplayBounds(CGMainDisplayID()), s = max(b.width / 2880, b.height / 1800)
let v = CommandLine.arguments.dropFirst().map { Double($0)! }
// a place in Tonearm's room, or with a third number a place on the screen
let p = v.count > 2 ? CGPoint(x: v[0], y: v[1]) : CGPoint(x: v[0] * s + (b.width - 2880 * s) / 2, y: v[1] * s + (b.height - 1800 * s) / 2)
for k in [CGEventType.mouseMoved, .leftMouseDown, .leftMouseUp] {
    CGEvent(mouseEventSource: nil, mouseType: k, mouseCursorPosition: p, mouseButton: .left)!.post(tap: .cghidEventTap); usleep(100_000)
}
S
swiftc -o "$t/click" "$t/click.swift"
"$t/click" 512 548 0; sleep 6 # "Start Listening" on its welcome screen, on a 1024 x 768 display
"$t/click" 325 620 0; sleep 6 # "Not Now" to its notifications
screencapture -x dist/music-start.png
music "get player state" & sleep 5; "$t/click" 571 333 0; wait # "Allow", for this script to control Music
music "add POSIX file \"$t/a.m4a\""; sleep 6
music "set t to last track of library playlist 1
set name of t to \"Real Pressing\"
set artist of t to \"Somebody\"
set data of artwork 1 of t to (read (POSIX file \"$PWD/tests/covers/sun.png\") as picture)
play t"
osascript -e 'tell application "System Events" to set visible of process "Music" to false' || true
sleep 3; open /Applications/Tonearm.app; sleep 5
osascript -e 'tell application "System Events" to tell process "tonearm" to click (first button of window "Tonearm" whose subrole is "AXCloseButton")'; sleep 5 # the desktop is what gets clicked here
screencapture -x dist/music.png
echo "length $(music 'get duration of current track')  before: $(music 'get player position') $(music 'get player state')"
"$t/click" 1412 1062; sleep 2; at=$(music 'get player position'); len=$(music 'get duration of current track')
"$t/click" 1300 1000; sleep 2; state=$(music 'get player state')
echo "after the needle: $at of $len, after the record: $state"
screencapture -x dist/music-paused.png
pkill -x tonearm
awk -v a="$at" -v l="$len" 'BEGIN { exit !(a > l * 0.8) }' || { echo "the needle did not move the track"; exit 1; }
[ "$state" = paused ] || { echo "the record did not pause it"; exit 1; }
