# What the checks on real Macs share. Read by them, not run.
set -eu
app=/Applications/Tonearm.app
desk=target/desk
pkill -x tonearm && sleep 2 || true # a check that failed leaves it open, and its music, which would later say that it stops
pkill -x fake_player || true
[ -x $desk ] || swiftc -O -o $desk packaging/desk.swift
ui() { osascript -e 'tell application "System Events" to tell process "tonearm" to tell window "Tonearm"' -e "$1" -e 'end tell'; }
named() { echo "(first UI element whose (name is \"$1\" or description is \"$1\" or value is \"$1\"))"; }
has() { [ "$(ui "exists $(named "$1")")" = true ]; }
value() { ui "get value of $(control "$1")"; }
# the same without words that only stand there: a control often has the name of its heading
control() { echo "(first UI element whose role is not \"AXStaticText\" and (name is \"$1\" or description is \"$1\" or value is \"$1\"))"; }
# an option of a choice, by both their names
option() { echo "(first UI element of $(control "$1") whose (name is \"$2\" or description is \"$2\"))"; }
press() { click "$(control "$1")"; }
pick() { click "$(option "$1" "$2")"; }
# a real click in the middle of it
click() {
  [ "$(ui "exists $1")" = true ] || { echo "the window has no \"$1\""; screencapture -x "dist/missing-$(basename "$0" .sh).png" || true; ui 'get {role, name, description} of UI elements'; exit 1; }
  # shellcheck disable=SC2046
  set -- $(ui "set e to $1
    set {x, y} to position of e
    set {w, h} to size of e
    return ((x + w div 2) as text) & \" \" & ((y + h div 2) as text)")
  $desk click "$1" "$2"; sleep 1
}
shot() { screencapture -x -o -l "$($desk window)" "dist/$1.png"; }
shut() { osascript -e 'tell application "System Events" to tell process "tonearm" to click (first button of window "Tonearm" whose subrole is "AXCloseButton")' > /dev/null; sleep 2; }
# opens the system's dialog for files; on a slow machine macOS gives up on the first one, and Tonearm says so
ask() {
  for t in 1 2 3; do
    press "$1"; $desk dialog && return
    [ "$(grep -c "didn't open its dialog" ~/Library/Logs/Tonearm/log.txt)" -ge $t ] || return 1
    echo "ok   Tonearm goes on when macOS opens no dialog" | tee -a dist/checks.txt
    osascript -e 'tell application "System Events" to key code 36'
    sample tonearm 2 -mayDie > "dist/over-dialog-$t.txt" 2>&1 || true # the message can hang on the same service of macOS, for minutes
    for _ in $(seq 60); do sleep 2; has "$1" 2> /dev/null && break; done
  done
  false
}
# a slow machine takes a while to read or write a picture
there() { for _ in 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20; do [ -s "$1" ] && return; sleep 1; done; false; }
# slow machines take a moment; ten seconds is a hang
quit() {
  osascript -e "tell application \"$app\" to quit"; sleep 1; for t in 2 3 4 5 6 7 8 9 10; do sleep 1; pgrep -x tonearm > /dev/null || { [ $t = 2 ] || echo "quitting took $t seconds"; return 0; }; done
  sample tonearm 2 -mayDie > dist/over-quit.txt 2>&1 || true; echo "Quit did not end the app"; exit 1
}
# need WHAT COMMAND...: says whether it holds, and stops if not
need() {
  what=$1; shift
  if "$@"; then echo "ok   $what"; else echo "FAIL $what"; screencapture -x "dist/failed-$(basename "$0" .sh).png"; cat ~/Library/Logs/Tonearm/log.txt; exit 1; fi | tee -a dist/checks.txt
  return "${PIPESTATUS[0]}"
}
# sets a wish in Accessibility > Display; the build machines start with less transparency
wish() { defaults write com.apple.universalaccess "$1" -bool "$2" || sudo defaults write com.apple.universalaccess "$1" -bool "$2" || echo "::warning::NOT CHECKED: this Mac doesn't let a script set $1"; }
clear_glass() { wish reduceTransparency false; wish reduceMotion false; defaults read com.apple.universalaccess | grep -E 'reduce|Contrast' || true; }
not() { ! "$@"; }
is() { [ "$1" = "$2" ]; }
on_desktop() { is "$($desk on-desktop)" yes; }
opened() { [ -n "$($desk window)" ]; }
running() { pgrep -x tonearm > /dev/null; }
