#!/bin/bash
# Opens a diary of a year in the real app: a record from a year ago, the crate, the year in colour, a letter.
# Clears Tonearm's settings and notes, so it only runs on a machine that is thrown away afterwards. Needs tour.sh to have installed it.
[ "${CI:-}" = true ] || { echo "only for CI"; exit 1; }
. packaging/desk.sh
id=app.tonearm.desktop
files="$HOME/Library/Application Support/Tonearm"
defaults delete $id 2> /dev/null || true; defaults write $id Toured -bool true; defaults write $id Diary -int 1
rm -f "$files/notes.txt"
target/release/examples/seed "$files"
open $app; sleep 6; shot crate-year-ago
press "Listening Diary"; pick "What to look at" Crate; shot crate
need "the crate shows the records" has "Evening Sun, The Harbour Four"
need "none of them is out" not has "Look for it in Spotify"
pick "Sort the crate by" Colour; shot crate-colour
press "Evening Sun, The Harbour Four"; shot crate-out
need "one is taken out" has "Look for it in Spotify"
press "Next Page"; shot crate-next
need "the last page has the others" not has "Evening Sun, The Harbour Four"
pick "Sort the crate by" Dusty; shot crate-dusty; pick "Sort the crate by" Latest
pick "What to look at" Year; shot crate-in-colour
month=$(date -u +%B)
name=$(ui 'get description of UI elements' | tr ',' '\n' | sed 's/^ *//' | grep "^$month: ")
press "$name"; shot crate-letter
need "a month opens its letter" has "$month $(date -u +%Y)"
press "Earlier Month"; shot crate-letter-before
press Close; sleep 1; shot crate-closed
target/release/examples/fake_player tests/covers/tide.png 120 & player=$!
sleep 5; shot crate-music
press "Listening Diary"; pick "What to look at" Days; press "Delete All"; press "Yes, Delete"; shot crate-gone
need "deleting everything takes the diary" not test -e "$files/diary.txt"
need "and the covers" is "$(find "$files/covers" -type f 2> /dev/null | wc -l | tr -d ' ')" 0
quit; kill $player 2> /dev/null || true
defaults delete $id Diary; defaults delete $id Book || true
if grep CRASH ~/Library/Logs/Tonearm/log.txt; then exit 1; fi
