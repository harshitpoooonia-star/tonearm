#!/bin/bash
# Opens the app for the first time on a real Mac, presses its buttons through the tour, and keeps a picture of every page.
set -eu
id=app.tonearm.desktop
fail() { echo "$1"; screencapture -x dist/tour-failed.png; osascript -e 'tell application "System Events" to tell process "tonearm" to return entire contents of window 1' || true; cat ~/Library/Logs/Tonearm/log.txt; exit 1; }
press() { osascript -e "tell application \"System Events\" to tell process \"tonearm\" to click $1 of window \"Tonearm\"" > /dev/null || fail "no $1"; sleep 2; }
saved() { defaults read $id "$1" 2> /dev/null || echo none; }
defaults delete $id 2> /dev/null || true
osascript -e 'tell application "System Events" to set visible of every process whose name is not "Finder" to false' || true
rm -rf /Applications/Tonearm.app; hdiutil attach -quiet dist/Tonearm.dmg; cp -R /Volumes/Tonearm/Tonearm.app /Applications/; hdiutil detach -quiet /Volumes/Tonearm
open /Applications/Tonearm.app; sleep 7
for n in 1 2 3 4 5 6 7; do
  [ $n = 2 ] && press 'button "Play Another Record"'
  [ $n = 3 ] && press 'button "Pause"'
  [ $n = 6 ] && press 'button "Morning"'
  screencapture -x dist/tour-$n.png
  [ $n = 7 ] || press 'button "Continue"'
done
[ "$(saved Scene)" = 1 ] || fail "the tour did not save the room"
[ "$(saved Desktop)" = 0 ] || fail "the desktop must stay as it is until asked for"
[ "$(osascript -e 'tell application "System Events" to tell process "tonearm" to return value of checkbox "Start Tonearm when I log in" of window "Tonearm"')" = 0 ] || fail "start at login must be off until asked for"
press 'button "Start"'; [ "$(saved Welcomed)" = 1 ] || fail "the tour would come back"
press 'button "Night"'; screencapture -x dist/main.png
press 'button "Settings"'; press 'checkbox "Show the turntable on my desktop"'; screencapture -x dist/settings-page.png
[ "$(saved Desktop)" = 1 ] || fail "the desktop was not switched on"
press '(first button whose subrole is "AXCloseButton")'; screencapture -x dist/desktop.png
pgrep -x tonearm > /dev/null || fail "closing the window ended the app"
osascript -e 'tell application "System Events" to tell process "tonearm" to return count of menu bar items of menu bar 2' | grep -qx 1 || fail "no menu bar icon"
open /Applications/Tonearm.app; sleep 3 # opening it again brings the window back
press 'button "Settings"'
# last, because the question stays on the screen: macOS asks, with our reason, only now
osascript -e 'tell application "System Events" to tell process "tonearm" to click last button of (every button of window "Tonearm" whose name is "Allow")' || fail "no Allow button"
sleep 12; screencapture -x dist/permission.png
pkill -x tonearm; sleep 1; pkill -x Music || true; pkill -f UserNotificationCenter || true
cat ~/Library/Logs/Tonearm/log.txt; ! grep -q CRASH ~/Library/Logs/Tonearm/log.txt; rm ~/Library/Logs/Tonearm/log.txt
