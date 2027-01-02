#!/bin/bash
# Goes through a first start of the real app with a real mouse, and takes a picture of every screen.
# Clears Tonearm's settings and answers macOS's question about Music, so it only runs on a machine that is thrown away afterwards.
[ "${CI:-}" = true ] || { echo "only for CI"; exit 1; }
. packaging/desk.sh
id=app.tonearm.desktop
desktop="Turntable on my desktop"
button="Turntable on the Desktop"
login="Start Tonearm when I log in"
$desk display 1280 800
clear_glass
osascript -e 'tell application "System Events" to set visible of every process whose name is not "Finder" to false' || true
# from the disk image into Applications, as a person would
hdiutil attach -quiet dist/Tonearm.dmg; cp -R /Volumes/Tonearm/Tonearm.app /Applications/; hdiutil detach -quiet /Volumes/Tonearm
defaults delete $id 2> /dev/null || true

open $app; sleep 6
screencapture -x dist/first-start.png
need "the first start opens a window" opened
need "the first start leaves the desktop alone" not on_desktop
need "the first start shows the introduction" has "Skip Introduction"
ui 'get {role, name, description} of UI elements' > dist/window.txt; cat dist/window.txt
shot tour-1
$desk room 600 480; sleep 3; shot tour-1-after-a-click-on-the-cover
need "a click on the cover puts another one there" not cmp -s dist/tour-1.png dist/tour-1-after-a-click-on-the-cover.png
press Next; shot tour-2
$desk room 1412 1062; sleep 1; shot tour-2-after-a-click-on-the-needle-path
press Next; shot tour-3
press Next; sleep 3; shot tour-4 # between two lines, not in the fade
press Next; shot tour-5
press "Connect Apple Music"
if $desk allow; then
  screencapture -x dist/tour-5-macos-asks.png
  $desk allow yes; sleep 4; shot tour-5-allowed
  need "after Allow the introduction says so" has "Apple Music is connected"
else
  screencapture -x dist/tour-5-macos-asks.png; echo "::warning::macOS showed no question about Music"
fi
pkill -x Music || true; sleep 2
press Next
need "the night room is the first choice" is "$(value Night)" 1
press Morning; sleep 1; shot tour-6
need "picking the morning room saves it" is "$(defaults read $id Scene)" 1
press Next; shot tour-7
need "start at login is off" is "$(value "$login")" 0
need "the turntable on the desktop is off" is "$(value "$desktop")" 0
press "Open Tonearm"; sleep 2; shot main-silent
need "the introduction ends in the main window" has Previous
need "after the introduction the desktop is still untouched" not on_desktop
press Settings; sleep 1; shot settings; press Close
press Rooms; shot rooms; press Close
press "Take Your Time"; shot listen; press Close
press "Record Players"; n=0
for p in Horn Glass Upright Club Suitcase "Lyric speaker" Jukebox Classic; do
  n=$(((n + 1) % 8)); press "$p"; sleep 2; shot "player-${p% *}"
  need "the $p can be picked" is "$(defaults read $id Player)" $n
done
press Close
press "$button"; sleep 2
need "the button at the top puts the turntable on the desktop" on_desktop
shut; screencapture -x dist/desktop.png
need "closing the window keeps Tonearm running" running
need "and the turntable on the desktop" on_desktop
open $app; sleep 3
need "opening it again shows the window" opened
press "$button"; sleep 2
need "pressing it again takes the turntable away" not on_desktop
quit

open $app; sleep 5
need "the second start opens the main window" has Previous
need "without the introduction" not has "Skip Introduction"
need "the second start leaves the desktop alone" not on_desktop
quit

# what 0.4 left behind: the bar, on the desktop, as it always was there
defaults delete $id; defaults write $id Scene -int 2; defaults write $id Place -int 0
open $app; sleep 5
need "after an update from 0.4 the introduction shows" has "Skip Introduction"
need "and the desktop is free" not on_desktop
press "Skip Introduction"; sleep 2; shot updated-from-0.4
press Rooms
need "skipping it keeps the room that was picked in 0.4" is "$(value "Listening bar")" 1
need "and leaves the desktop alone" not on_desktop
quit
if grep CRASH ~/Library/Logs/Tonearm/log.txt; then exit 1; fi
