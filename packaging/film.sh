#!/bin/bash
# A music video on the sleeve, in the real app. This script plays the browser's extension and says what a tab would say; YouTube's
# player is packaging/youtube.mjs, since YouTube doesn't play for a build machine. What the real one answers here is in the log.
[ "${CI:-}" = true ] || { echo "only for CI"; exit 1; }
. packaging/desk.sh
id=app.tonearm.desktop log=~/Library/Logs/Tonearm/log.txt
say() { curl -s -m 30 -o "${3:-/dev/null}" -w '%{http_code}' -H "Origin: ${4:-chrome-extension://check}" --data-binary "$2" "http://127.0.0.1:47824/$1" || true; }
tab() { v=${3:-AAAAAAAAAAA}; say tab "$(printf 'check\n%s\n%s\n%s\n%s000\n1\n252\n1\n%s\nTest Pressing\nNobody\n' "$v" "$1" "${2:-1}" "$(date +%s)" "https://i.ytimg.com/vi/9bZkp7q19f0/mqdefault.jpg")"; }
engines() { pgrep -f 'com.apple.WebKit.WebContent' | wc -l | tr -d ' '; }
# the top edge of the sleeve: the player is black there, the cover is not
dark() { shot film-look; $desk dark dist/film-look.png 480 450; }
until_() { n=$1; shift; for _ in $(seq "$n"); do "$@" && return; sleep 1; done; false; }
gone() { [ "$(engines)" -le "$before" ]; }
clear_glass
openssl req -x509 -newkey rsa:2048 -nodes -days 30 -subj /CN=www.youtube.com -addext subjectAltName=DNS:www.youtube.com -addext extendedKeyUsage=serverAuth -keyout dist/tube.key -out dist/tube.pem 2> /dev/null
sudo security authorizationdb write com.apple.trust-settings.admin allow 2> /dev/null || true
sudo security add-trusted-cert -d -r trustRoot -k /Library/Keychains/System.keychain dist/tube.pem
cp /etc/hosts dist/hosts; echo "127.0.0.1 www.youtube.com" | sudo tee -a /etc/hosts > /dev/null; sudo dscacheutil -flushcache; sudo killall -HUP mDNSResponder || true
node packaging/youtube.mjs dist/tube.pem dist/tube.key > dist/film-tube.txt 2>&1 & tube=$!
trap 'sudo cp dist/hosts /etc/hosts; kill $tube 2> /dev/null; head -12 dist/film-tube.txt; quit > /dev/null 2>&1 || true' EXIT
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
tab 1 1 blocked0000; echo; sleep 6
need "a video that its owner keeps on YouTube leaves the cover" not dark
need "and the log says why" grep -q "won't play this video here: 150" $log
tab 1; echo
there=no; until_ 20 dark && there=yes; sleep 2; shot film-window
need "the player is on the sleeve" is $there yes
say order check dist/film-order.txt > /dev/null & asks=$!
sleep 1; $desk room 480 700; wait $asks
need "a click on it goes to the page in the browser" is "$(cat dist/film-order.txt)" show
say order check dist/film-order.txt > /dev/null & asks=$!
sleep 1; press Pause; wait $asks
need "the window's buttons work the tab" is "$(cat dist/film-order.txt)" toggle
say order check > /dev/null & # the tab goes on asking
# shellcheck disable=SC2009
ps -axo rss,pcpu,comm | grep -E 'tonearm|WebKit' | grep -v grep | tee dist/film.txt
tab 0; echo; sleep 2; need "pausing brings the cover back" not dark
defaults write $id Desktop -int 1; quit; open $app; sleep 5; shut
tab 1; echo; sleep 6; screencapture -x dist/film-desktop.png
tab 0; echo
need "a minute later nothing of it is left" until_ 75 gone
sudo cp dist/hosts /etc/hosts; sudo dscacheutil -flushcache; sudo killall -HUP mDNSResponder || true # and now the real one
tab 1 30 9bZkp7q19f0; echo; sleep 6; screencapture -x dist/film-real.png; sleep 12; tab 0; echo; tail -3 $log
open $app; sleep 2; press Settings; press "Add to Browser"; sleep 3; screencapture -x dist/film-extension.png
need "the extension is there for the browser to take" test -s "$HOME/Library/Application Support/Tonearm/Tonearm for YouTube/manifest.json"
osascript -e 'tell application "Safari" to quit' || true
# the later checks click the desktop under it
finder() { osascript -e "tell application \"System Events\" to tell process \"Finder\" to $1"; }
finder 'click (first button of window "Tonearm for YouTube" whose subrole is "AXCloseButton")' > /dev/null; sleep 1
need "its folder is closed again" is "$(finder 'exists window "Tonearm for YouTube"')" false
open $app; sleep 2; press "Music videos on the sleeve"; sleep 1
need "switched off, nobody listens" is "$(tab 1)" 000
quit
tail -15 $log
if grep CRASH $log; then exit 1; fi
