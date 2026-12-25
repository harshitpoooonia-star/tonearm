#!/bin/bash
# Runs the real app on a real Mac desktop with a fake player. Fails when it is over budget.
set -eu
secs() { ps -o time= -p "$1" | awk -F: '{ t = 0; for (i = 1; i <= NF; i++) t = t * 60 + $i; print t }'; }
osascript -e 'tell application "System Events" to set visible of every process whose name is not "Finder" to false' || true
ws=$(pgrep -x WindowServer)
w0=$(secs "$ws"); sleep 20; w1=$(secs "$ws")
open dist/Tonearm.app; sleep 5
app=$(pgrep -x tonearm)
target/release/examples/fake_player tests/covers/sun.png 60 & sleep 10
screencapture -x dist/playing.png || true
a0=$(secs "$app"); d0=$(secs "$ws"); sleep 30; a1=$(secs "$app"); d1=$(secs "$ws")
mb=$(footprint -p "$app" | awk '/phys_footprint:/ { v = $2; if ($3 == "KB") v /= 1024; if ($3 == "GB") v *= 1024; print v; exit }')
wait; sleep 6
r0=$(secs "$app"); sleep 20; r1=$(secs "$app")
screencapture -x dist/stopped.png || true
osascript -e 'tell application "System Events" to tell process "tonearm"
  click menu bar item 1 of menu bar 1
  click (first menu item of menu 1 of menu bar item 1 of menu bar 1 whose name starts with "Settings")
  delay 2
  return name of windows
end tell' > dist/settings.txt 2>&1 || true
screencapture -x dist/settings.png || true; cat dist/settings.txt
kill "$app"
awk -v a="$a0" -v b="$a1" -v c="$d0" -v d="$d1" -v e="$w0" -v f="$w1" -v n="$(sysctl -n hw.ncpu)" -v m="$mb" -v r="$r0" -v s="$r1" 'BEGIN {
  cpu = (b - a) / 30 / n * 100; sys = ((d - c) / 30 - (f - e) / 20) / n * 100
  printf "app CPU %.3f%%  window server +%.3f%%  memory %.1f MB  CPU while stopped %.2fs\n", cpu, sys, m, s - r
  exit (cpu > 0.1 || sys > 1 || m > 60 || m == "" || s - r > 0.02) }' | tee dist/budget.txt
exit "${PIPESTATUS[0]}"
