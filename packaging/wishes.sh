#!/bin/bash
# What people ask macOS for: less transparency and more contrast, the keyboard, VoiceOver's names.
[ "${CI:-}" = true ] || { echo "only for CI"; exit 1; }
. packaging/desk.sh
id=app.tonearm.desktop
defaults delete $id 2> /dev/null || true; defaults write $id Toured -bool true
wish() { defaults write com.apple.universalaccess "$1" -bool "$2" || sudo defaults write com.apple.universalaccess "$1" -bool "$2" || echo "::warning::NOT CHECKED: this Mac doesn't let a script set $1"; }
wish reduceTransparency true; open $app; sleep 5
press Rooms; shot wish-solid; quit
wish reduceTransparency false; wish increaseContrast true; open $app; sleep 5
press Rooms; shot wish-contrast; press Settings; shot wish-contrast-settings
ui 'get {role, description, value} of UI elements' | tee dist/voiceover.txt
need "every control has a name" is "$(ui 'count of (UI elements whose role is not "AXStaticText" and role is not "AXImage" and role is not "AXToolbar" and role is not "AXGroup" and subrole is not "AXCloseButton" and subrole is not "AXMinimizeButton" and subrole is not "AXFullScreenButton" and description is "" and name is "")')" 0
osascript -e 'tell application "System Events" to keystroke "1" using command down'; sleep 1
need "Command-1 goes back to the room" not has "Show Introduction"
osascript -e 'tell application "System Events" to keystroke "2" using command down'; sleep 1
need "Command-2 opens the rooms" has Night
quit
wish increaseContrast false
if grep CRASH ~/Library/Logs/Tonearm/log.txt; then exit 1; fi
