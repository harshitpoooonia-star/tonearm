#!/bin/bash
# Runs the real app on a real Mac desktop with a fake player. Fails when it is over budget. Needs tour.sh to have installed it.
. packaging/desk.sh
secs() { ps -o time= -p "$1" | awk -F: '{ t = 0; for (i = 1; i <= NF; i++) t = t * 60 + $i; print t }'; }
osascript -e 'tell application "System Events" to set visible of every process whose name is not "Finder" to false' || true
caffeinate -du -w $$ & # nothing turns on a display that has gone to sleep
ws=$(pgrep -x WindowServer)
w0=$(secs "$ws"); sleep 20; w1=$(secs "$ws")
defaults delete app.tonearm.desktop 2> /dev/null || true; defaults write app.tonearm.desktop Toured -bool true
# macOS has its own things to do with an app that just opened; those settle first
rm -f dist/turn
play() { open $app; sleep 5; target/release/examples/fake_player tests/covers/sun.png "$1" next=dist/turn & player=$!; sleep 25; pid=$(pgrep -x tonearm); }
over=0
# once WHAT LIMIT SERVER: the clock and the slider in an open window cost AppKit more than the whole room does
once() {
  a0=$(secs "$pid"); d0=$(secs "$ws"); sleep 30; a1=$(secs "$pid"); d1=$(secs "$ws")
  mb=$(footprint -p "$pid" | awk '/phys_footprint:/ { v = $2; if ($3 == "KB") v /= 1024; if ($3 == "GB") v *= 1024; print v; exit }')
  awk -v a="$a0" -v b="$a1" -v c="$d0" -v d="$d1" -v e="$w0" -v f="$w1" -v n="$(sysctl -n hw.ncpu)" -v m="$mb" -v w="$1" -v l="$2" -v o="$3" 'BEGIN {
    cpu = (b - a) / 30 / n * 100; sys = ((d - c) / 30 - (f - e) / 20) / n * 100
    printf "%s: app CPU %.3f%%  window server +%.3f%%  memory %.1f MB\n", w, cpu, sys, m
    exit (cpu > l || sys > o || m > 60 || m == "") }' | tee -a dist/budget.txt
  return "${PIPESTATUS[0]}"
}
# A busy moment of the build machine is not the app: over budget means twice in a row. Both measurements are printed.
measure() { once "$1" "$2" "$3" || once "$1, again" "$2" "$3" || { over=1; screencapture -x "dist/over-$1.png"; { vmmap --summary "$pid"; sample "$pid" 10 1 -mayDie; } > "dist/over-$1.txt" 2>&1 || true; }; }
# These machines have no graphics card of their own. There each of the 30 pictures a second costs the window server a lot,
# however little turns, and on macOS 26 more than on 15. So the limit is two percent over what a bare dot takes.
$desk dot 45 & pid=$!; sleep 5; once "a bare turning dot" 100 100 || true; wait $pid
turning=$(awk -F'[+%]' '/a bare turning dot/ { print $3 + 2 }' dist/budget.txt); window=$(awk "BEGIN { print $turning + 1 }")
echo "limits for the window server: $turning% on the desktop, $window% in the window, which may also have the 1% for its clock and slider"
# They come with Reduce Motion on, and then the record stands still.
wish reduceMotion true; play 240; measure "window, record still" 0.2 1; kill $player || true; quit
wish reduceMotion false; wish reduceTransparency true; play 180; measure "window without glass" 0.2 $window; kill $player || true; quit
wish reduceTransparency false; play 400
shot main; measure window 0.2 $window
press "Turntable on the Desktop"; sleep 2; measure "window and desktop" 0.2 $window
shut; screencapture -x dist/playing.png; measure desktop 0.1 $turning
# the player with the most to draw, with its lights that count, and a new song: the first may be over by now
touch dist/turn
open $app; sleep 2; press "Record Players"; press Club; press Close; $desk room 1532 1101; shut; sleep 3
screencapture -x dist/playing-club.png; measure "desktop, Club" 0.1 $turning
kill $player || true; target/release/examples/fake_player tests/covers/sun.png 0; sleep 6 # it says that the music has stopped
# stopped, nothing may keep coming back; something of the system's own can still fall into one of the measurements
rest() {
  r0=$(secs "$pid"); sleep 20; r1=$(secs "$pid")
  awk -v r="$r0" -v s="$r1" 'BEGIN { printf "CPU while stopped %.2fs\n", s - r; exit (s - r > 0.02) }' | tee -a dist/budget.txt
  return "${PIPESTATUS[0]}"
}
rest || rest || { over=1; sample "$pid" 20 -mayDie > dist/over-stopped.txt 2>&1 || true; }
screencapture -x dist/stopped.png
quit
cat ~/Library/Logs/Tonearm/log.txt; if grep -q CRASH ~/Library/Logs/Tonearm/log.txt; then exit 1; fi
[ $over = 0 ] || { echo "over budget"; exit 1; }
