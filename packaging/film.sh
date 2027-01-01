#!/bin/bash
# A music video on the sleeve, in the real app with YouTube's real player. This script plays the browser's extension and says what
# a tab would say. YouTube may refuse to play for a build machine; that its player lies on the sleeve, and the cover comes back,
# shows all the same.
[ "${CI:-}" = true ] || { echo "only for CI"; exit 1; }
. packaging/desk.sh
id=app.tonearm.desktop
say() { curl -s -m 30 -o "${3:-/dev/null}" -w '%{http_code}' -H "Origin: ${4:-chrome-extension://check}" --data-binary "$2" "http://127.0.0.1:47824/$1" || true; }
tab() { say tab "$(printf 'check\n%s\n%s\n%s\n%s000\n1\n252\n1\nhttps://i.ytimg.com/vi/%s/hqdefault.jpg\nTest Pressing\nNobody\n' "${3:-9bZkp7q19f0}" "$1" "${2:-30}" "$(date +%s)" "${3:-9bZkp7q19f0}")"; }
engines() { pgrep -f 'com.apple.WebKit.WebContent' | wc -l | tr -d ' '; }
# the top edge of the sleeve: the player is black there, the cover is not
dark() { shot film-look; $desk dark dist/film-look.png 480 450; }
until_() { n=$1; shift; for _ in $(seq "$n"); do "$@" && return; sleep 1; done; false; }
gone() { [ "$(engines)" -le "$before" ]; }
clear_glass
defaults delete $id 2> /dev/null || true; defaults write $id Toured -bool true
before=$(engines)
open $app; sleep 5
need "nobody listens for a browser until the user wants it" is "$(tab 1)" 000
press Settings; press "Music videos on the sleeve"
need "the switch is saved" is "$(defaults read $id Film)" 1
need "a web page is not heard" is "$(say tab x /dev/null https://www.youtube.com)" 404
need "the extension is" is "$(tab 0)" 200
sleep 1; shot film-settings
press Close; sleep 3; shot film-cover
need "a paused tab shows its song" has "Test Pressing"
need "with its cover" not dark
tab 1; echo
there=no; until_ 20 dark && there=yes; sleep 2; shot film-window
need "YouTube's player is on the sleeve" is $there yes
say order check dist/film-order.txt > /dev/null & asks=$!
sleep 1; $desk room 480 700; wait $asks
need "a click on it goes to the page in the browser" is "$(cat dist/film-order.txt)" show
say order check dist/film-order.txt > /dev/null & asks=$!
sleep 1; press Pause; wait $asks
need "the window's buttons work the tab" is "$(cat dist/film-order.txt)" toggle
say order check > /dev/null & # the tab goes on asking
tab 0; echo; sleep 2; need "pausing brings the cover back" not dark
defaults write $id Desktop -int 1; quit; open $app; sleep 5; shut
tab 1 60 dQw4w9WgXcQ; echo; sleep 8; screencapture -x dist/film-desktop.png
# shellcheck disable=SC2009
ps -axo rss,pcpu,comm | grep -E 'tonearm|WebKit' | grep -v grep | tee dist/film.txt
tab 0; echo
need "a minute later nothing of it is left" until_ 75 gone
open $app; sleep 2; press Settings; press "Add to Browser"; sleep 3; screencapture -x dist/film-extension.png
need "the extension is there for the browser to take" test -s "$HOME/Library/Application Support/Tonearm/Tonearm for YouTube/manifest.json"
osascript -e 'tell application "Safari" to quit' || true
open $app; sleep 2; press "Music videos on the sleeve"; sleep 1
need "switched off, nobody listens" is "$(tab 1)" 000
quit
tail -15 ~/Library/Logs/Tonearm/log.txt
if grep CRASH ~/Library/Logs/Tonearm/log.txt; then exit 1; fi
