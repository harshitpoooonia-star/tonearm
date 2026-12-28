#!/bin/bash
# Runs the real app on a real Mac desktop with a fake player. Fails when it is over budget. Needs tour.sh to have installed it.
. packaging/desk.sh
secs() { ps -o time= -p "$1" | awk -F: '{ t = 0; for (i = 1; i <= NF; i++) t = t * 60 + $i; print t }'; }
osascript -e 'tell application "System Events" to set visible of every process whose name is not "Finder" to false' || true
ws=$(pgrep -x WindowServer)
w0=$(secs "$ws"); sleep 20; w1=$(secs "$ws")
defaults delete app.tonearm.desktop 2> /dev/null || true; defaults write app.tonearm.desktop Toured -bool true
open $app; sleep 5
target/release/examples/fake_player tests/covers/sun.png 330 & player=$!
sleep 10
over=0
# once WHAT LIMIT: the clock and the slider in an open window cost AppKit more than the whole room does
once() {
  a0=$(secs "$pid"); d0=$(secs "$ws"); sleep 30; a1=$(secs "$pid"); d1=$(secs "$ws")
  mb=$(footprint -p "$pid" | awk '/phys_footprint:/ { v = $2; if ($3 == "KB") v /= 1024; if ($3 == "GB") v *= 1024; print v; exit }')
  awk -v a="$a0" -v b="$a1" -v c="$d0" -v d="$d1" -v e="$w0" -v f="$w1" -v n="$(sysctl -n hw.ncpu)" -v m="$mb" -v w="$1" -v l="$2" 'BEGIN {
    cpu = (b - a) / 30 / n * 100; sys = ((d - c) / 30 - (f - e) / 20) / n * 100
    printf "%s: app CPU %.3f%%  window server +%.3f%%  memory %.1f MB\n", w, cpu, sys, m
    exit (cpu > l || sys > 1 || m > 60 || m == "") }' | tee -a dist/budget.txt
  return "${PIPESTATUS[0]}"
}
# A busy moment of the build machine is not the app: over budget means twice in a row. Both measurements are printed.
measure() { once "$1" "$2" || once "$1, again" "$2" || { over=1; vmmap --summary "$pid" > "dist/over-$1.txt"; }; }
pid=$(pgrep -x tonearm)
shot main; measure window 0.2
press "Turntable on the Desktop"; sleep 2; measure "window and desktop" 0.2
shut; screencapture -x dist/playing.png; measure desktop 0.1
# the player with the most to draw, with its lights that count
open $app; sleep 2; press "Record Players"; press Club; press Close; $desk room 1532 1101; shut; sleep 3
screencapture -x dist/playing-club.png; measure "desktop, Club" 0.1
wait $player; sleep 6
r0=$(secs "$pid"); sleep 20; r1=$(secs "$pid")
screencapture -x dist/stopped.png
quit
cat ~/Library/Logs/Tonearm/log.txt; if grep -q CRASH ~/Library/Logs/Tonearm/log.txt; then exit 1; fi
awk -v r="$r0" -v s="$r1" 'BEGIN { printf "CPU while stopped %.2fs\n", s - r; exit (s - r > 0.02) }' | tee -a dist/budget.txt
[ "${PIPESTATUS[0]}" = 0 ] && [ $over = 0 ] || { echo "over budget"; exit 1; }
