#!/bin/bash
# Plays a real track in the real Music app on a build machine, then checks the cover, the needle and pause.
# Changes the machine's privacy settings, so it only runs on one that is thrown away afterwards.
[ "${CI:-}" = true ] || { echo "only for CI"; exit 1; }
. packaging/desk.sh
# what a person allows with one click: Tonearm may control Music
db="$HOME/Library/Application Support/com.apple.TCC/TCC.db"
sqlite3 "$db" "insert or replace into access (service, client, client_type, auth_value, auth_reason, auth_version, indirect_object_identifier_type, indirect_object_identifier, flags) values ('kTCCServiceAppleEvents', 'app.tonearm.desktop', 0, 2, 3, 1, 0, 'com.apple.Music', 0)"
t=$(mktemp -d); trap "screencapture -x dist/music-end.png" EXIT
$desk display 1024 768
say -o "$t/a.aiff" "$(yes 'round and round it goes' | head -60)"
afconvert -f m4af -d aac "$t/a.aiff" "$t/a.m4a"
music() { osascript -e 'with timeout of 40 seconds' -e "tell application \"Music\"" -e "$1" -e 'end tell' -e 'end timeout'; }
open -a Music; sleep 12
$desk click 512 548; sleep 6 # "Start Listening" on its welcome screen, on a 1024 x 768 display
$desk click 325 620; sleep 6 # "Not Now" to its notifications
screencapture -x dist/music-start.png
music "get player state" & sleep 5; $desk click 571 333; wait # "Allow", for this script to control Music
music "add POSIX file \"$t/a.m4a\""; sleep 6
music "set t to last track of library playlist 1
set name of t to \"Real Pressing\"
set artist of t to \"Somebody\"
set data of artwork 1 of t to (read (POSIX file \"$PWD/tests/covers/sun.png\") as picture)
play t"
osascript -e 'tell application "System Events" to set visible of process "Music" to false' || true
rm -f "$HOME/Library/Application Support/Tonearm/notes.txt" # with moments of the other checks
sleep 3; defaults write app.tonearm.desktop Toured -bool true; defaults write app.tonearm.desktop Desktop -int 1
$desk display 1280 800; open --env TONEARM_HURRY=44 $app; sleep 10
screencapture -x dist/music.png; shot music-window
need "the window shows the song" has "Real Pressing"
# a chalk mark, and back to it with the button on the back of the sleeve
press "Mark This Moment"; sleep 8
ms=$(sed -n 's/^chalk\t[0-9a-f]*\t//p' "$HOME/Library/Application Support/Tonearm/notes.txt")
need "the moment is marked" test "${ms:-0}" -gt 0
press "Sleeve Notes"; shot music-marked; before=$(music 'get player position')
press "$((ms / 60000)):$(printf %02d $((ms / 1000 % 60)))"; sleep 1; back=$(music 'get player position'); shot music-again
echo "marked at $ms ms, from $before back to $back"
need "and the needle goes back to it" awk -v m="$ms" -v b="$back" 'BEGIN { exit !(b > m / 1000 - 2 && b < m / 1000 + 5) }'
shut
echo "length $(music 'get duration of current track')  before: $(music 'get player position') $(music 'get player state')"
$desk desktop 1412 1062; sleep 2; at=$(music 'get player position'); len=$(music 'get duration of current track')
$desk desktop 1300 1000; sleep 2; state=$(music 'get player state')
echo "after the needle: $at of $len, after the record: $state"
screencapture -x dist/music-paused.png
# one side, half a minute long here: it starts the paused song and stops it again
music 'set player position to 5' # the click on the needle's path left it two seconds before the end
open $app; sleep 3; press "Take Your Time"; press "Play Side A"; sleep 3; begun=$(music 'get player state'); shot music-side
sleep 34; over=$(music 'get player state'); shot music-side-over
echo "a side starts: $begun, and ends: $over"
need "a side starts the paused player" is "$begun" playing
need "and stops it at the end" is "$over" paused
pkill -x tonearm
awk -v a="$at" -v l="$len" 'BEGIN { exit !(a > l * 0.8) }' || { echo "the needle did not move the track"; exit 1; }
[ "$state" = paused ] || { echo "the record did not pause it"; exit 1; }
