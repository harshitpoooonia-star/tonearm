#!/bin/bash
# What hangs on the wall and how near the desktop looks, in the real app: lettering, a photo picked in the Mac's own dialog, views.
# Clears Tonearm's settings and notes, so it only runs on a machine that is thrown away afterwards. Needs tour.sh to have installed it.
[ "${CI:-}" = true ] || { echo "only for CI"; exit 1; }
. packaging/desk.sh
id=app.tonearm.desktop
files="$HOME/Library/Application Support/Tonearm"
keys() { osascript -e "tell application \"System Events\" to $1"; sleep 1; }
start() { open $app; sleep 5; }
words() { mkdir -p "$files"; printf 'words\t%s\n' "$1" > "$files/notes.txt"; }
photo() { # by the dialog's own shortcut for typing a path
  press "Choose a photo for the wall"; $desk dialog; sleep 2
  keys 'keystroke "g" using {command down, shift down}'; sleep 1; keys "keystroke \"$PWD/tests/photo.jpg\""; keys 'key code 36'; sleep 1; [ -z "${1:-}" ] || screencapture -x "dist/$1.png"; keys 'key code 36'; sleep 2
}
defaults delete $id 2> /dev/null || true; defaults write $id Toured -bool true; defaults write $id Wall -int 1
rm -f "$files/photo.rgb"
words "مرحبا بك  नमस्ते  สวัสดี  שלום  愛してる"
target/release/examples/fake_player tests/covers/sun.png 300 & player=$!
start; shot wall-scripts; quit
words "There is a light that never goes out"
start; press "Your Things"; shot wall-clean
for l in Chalk Print Neon; do pick "Lettering on the wall" $l; shot "wall-$(echo $l | tr '[:upper:]' '[:lower:]')"; done
need "the lettering is saved" is "$(defaults read $id Lettering)" 2

need "nothing to take down yet" not has "Take Down"
photo wall-dialog
need "the photo is kept as a copy" test -e "$files/photo.rgb"
need "and stands upright" is "$(od -An -tu4 -N8 "$files/photo.rgb" | xargs)" "800 533"
shot wall-photo
quit; start; shot wall-photo-again; press "Your Things"
press "Take Down"
need "the photo can be taken down" not test -e "$files/photo.rgb"
press "Choose a photo for the wall"; $desk dialog; sleep 1; keys 'key code 53'
need "and choosing none leaves the wall as it is" not test -e "$files/photo.rgb"
photo

press Rooms; press "Turntable on my desktop"; sleep 2; pick "View of the room" Closer; shut; screencapture -x dist/wall-closer.png
start; press "Record Players"; press Horn; shut; sleep 1; screencapture -x dist/wall-closer-horn.png; start; press "Record Players"; press Classic
press Rooms; pick "View of the room" Close-up; shut; screencapture -x dist/wall-close-up.png
need "the view is saved" is "$(defaults read $id Framing)" 2
start; press Settings; press "Keep my wallpaper behind it"; press Rooms; pick "Size on the desktop" Small; shut; screencapture -x dist/wall-small.png
need "the small turntable stands on the desktop" on_desktop
start; press Settings; press "Snow around the Dock"; shut; sleep 3; screencapture -x dist/snow.png
$desk sweep; sleep 1; screencapture -x dist/snow-swept.png
need "the snow is saved" is "$(defaults read $id Snow)" 1
quit; kill $player 2> /dev/null || true
if grep CRASH ~/Library/Logs/Tonearm/log.txt; then exit 1; fi
