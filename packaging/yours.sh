#!/bin/bash
# Puts things on the desk, marks moments on a record, hears an album in the dark and gives away a mixtape, in the real app.
# Clears Tonearm's settings and notes, so it only runs on a machine that is thrown away afterwards. Needs tour.sh to have installed it.
[ "${CI:-}" = true ] || { echo "only for CI"; exit 1; }
. packaging/desk.sh
id=app.tonearm.desktop
files="$HOME/Library/Application Support/Tonearm"
keys() { osascript -e "tell application \"System Events\" to $1"; sleep 1; }
defaults delete $id 2> /dev/null || true; defaults write $id Toured -bool true
rm -f "$files/notes.txt" "$files/mixtape.txt" dist/next.txt "dist/Sunday morning.jpg"
open $app; sleep 5
target/release/examples/fake_player tests/covers/garden.png 400 next=dist/next.txt & player=$!
sleep 3
press "Your Things"
pick "Left on the desk" Plant; pick "In front of the sleeve" Mug; pick "In front of the player" Camera; shot yours-things
need "the things on the desk are saved" is "$(defaults read $id PlaceLeft)$(defaults read $id PlaceMiddle)$(defaults read $id PlaceFront)" 124
pick "Left on the desk" Books; pick "In front of the sleeve" Camera; pick "In front of the player" Plant; shot yours-other-things
for p in "Left on the desk" "In front of the sleeve" "In front of the player"; do pick "$p" Empty; done

press "Mark This Moment"; shot yours-marked
need "a moment is marked" grep -q "^chalk" "$files/notes.txt"
need "without the name of the song" not grep -qE "Pressing|Nobody|Record" "$files/notes.txt"
sleep 8; press "Mark This Moment"; press "Sleeve Notes"; shot yours-marks
need "both moments are on the back of the sleeve" is "$(grep "^chalk" "$files/notes.txt" | tr -cd , | wc -c | tr -d ' ')" 1
press "Your Things"; pick "Left on the desk" Plant
press "Record Players"; press Suitcase; sleep 2; shot yours-suitcase # the marks and a plant beside another player
need "another player is on the desk with them" is "$(defaults read $id Player)" 5
press Classic; press "Your Things"; pick "Left on the desk" Empty
press Mixtape; press "Add This Song"

press "Take Your Time"; press "Listen in the Dark"; sleep 2; shot yours-dark
need "the album is on" has "Only the record"
echo now > dist/next.txt; sleep 8; shot yours-over
need "it ends where another album begins" has "The record is over"
press Done

press Mixtape; press "Add This Song"
press "Title of the mixtape"; keys 'keystroke "Sunday morning"'; press "Who it is for"; keys 'keystroke "Mia"'; shot yours-rings
pick Sleeve Brush; shot yours-brush
pick Sleeve Hills; shot yours-hills
need "the mixtape is saved" grep -q "Sunday morning" "$files/mixtape.txt"
need "with both songs" is "$(grep -c "^song" "$files/mixtape.txt")" 2
press "Save as Picture…"; $desk dialog; sleep 2
keys 'keystroke "g" using {command down, shift down}'; sleep 1; keys "keystroke \"$PWD/dist\""; keys 'key code 36'; sleep 1; screencapture -x dist/yours-dialog.png; keys 'key code 36'; sleep 4
need "its picture is saved" test -s "dist/Sunday morning.jpg"
need "in full size" is "$(sips -g pixelWidth "dist/Sunday morning.jpg" | awk '/pixelWidth/ { print $2 }')" 1600
press "Move Up"; need "a song moves up" is "$(grep -m1 "^song" "$files/mixtape.txt" | cut -f4)" "Second Pressing"
press "Take Off"; need "and one comes off" is "$(grep -c "^song" "$files/mixtape.txt")" 1
press "Start Over"; need "starting over asks once more" test -e "$files/mixtape.txt"
press "Yes, Clear"; need "and then the tape is empty" not test -e "$files/mixtape.txt"
quit; kill $player 2> /dev/null || true
if grep CRASH ~/Library/Logs/Tonearm/log.txt; then exit 1; fi
