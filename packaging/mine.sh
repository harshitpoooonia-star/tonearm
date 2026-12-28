#!/bin/bash
# Uses what is the user's own in the real app, with a real mouse and keyboard: notes, a side, the wall, the diary.
# Clears Tonearm's settings and notes, so it only runs on a machine that is thrown away afterwards. Needs tour.sh to have installed it.
[ "${CI:-}" = true ] || { echo "only for CI"; exit 1; }
. packaging/desk.sh
id=app.tonearm.desktop
files="$HOME/Library/Application Support/Tonearm"
kept() { grep -qF "$2" "$files/$1.txt" 2> /dev/null; }
keys() { osascript -e "tell application \"System Events\" to $1"; sleep 1; }
defaults delete $id 2> /dev/null || true; defaults write $id Toured -bool true
rm -f "$files/notes.txt" "$files/diary.txt"
open --env TONEARM_HURRY=44 $app; sleep 5 # a side takes half a minute
target/release/examples/fake_player tests/covers/tide.png 400 & player=$!
sleep 3
press "Sleeve Notes"; press "Notes about this record"
keys 'keystroke "Bought in the rain."'; keys 'key code 36'; keys 'keystroke "The second side is better."'
need "a sleeve note is saved while it is typed" kept notes 'Bought in the rain.\nThe second side is better.'
need "without the name of the record" not kept notes "Test Pressing"
need "or of the artist" not kept notes Nobody
shot mine-sleeve
press "I love this record"; shot mine-loved
need "the record is loved" kept notes loved
press "Notes about this record"; keys 'key code 53'
need "Esc goes from the note back to the room" not has "I love this record"

press "Your Things"
pick "Words on the wall" "My words"; press "Your words for the wall"; keys 'keystroke "Be here now"'; shot mine-words
need "words for the wall are saved" kept notes "Be here now"
pick "Words on the wall" "A question"; shot mine-question
press "Take Your Time"; shot mine-listen
press "The room follows my day"; shot mine-daylight
need "the choice of light is saved" is "$(defaults read $id DayLight)" 1
press "The room follows my day"
press "What is it for?"; keys 'keystroke "Reading"'; press "Play Side A"; sleep 1; shot mine-side
need "a side runs" has "Let the Music Go On"
sleep 32; shot mine-side-over
need "the side is over and can be turned" has "Play Side B"
press "That Was Enough"; press "Wind Down"; sleep 36; shot mine-evening; sleep 8; shot mine-good-night
press "Bring the Light Back"

need "nothing was written down while the diary was off" not test -e "$files/diary.txt"
press Settings; press "Keep a listening diary"; shot mine-settings
need "the diary is on" is "$(defaults read $id Diary)" 1
sleep 35; quit
need "the diary has the song" kept diary "Test Pressing"
open $app; sleep 5
press "Listening Diary"; press "A line about this day"; keys 'keystroke "A quiet day."'; shot mine-diary
need "and a line about the day" kept notes "A quiet day."
press Settings; press "Keep a listening diary"; shot mine-diary-off
need "switched off, it asks what to do with what is there" has "Delete What Was Saved"
press "Delete What Was Saved"
need "deleting asks once more" test -e "$files/diary.txt"
press "Yes, Delete"
need "and then everything is gone" not test -e "$files/diary.txt"
need "but not the sleeve notes" kept notes "Bought in the rain."
quit; kill $player 2> /dev/null || true
if grep CRASH ~/Library/Logs/Tonearm/log.txt; then exit 1; fi
