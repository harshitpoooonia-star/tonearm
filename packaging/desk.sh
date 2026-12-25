# What the checks on real Macs share. Read by them, not run.
set -eu
app=/Applications/Tonearm.app
desk=target/desk
[ -x $desk ] || swiftc -O -o $desk packaging/desk.swift
ui() { osascript -e 'tell application "System Events" to tell process "tonearm" to tell window "Tonearm"' -e "$1" -e 'end tell'; }
named() { echo "(first UI element whose (name is \"$1\" or description is \"$1\" or value is \"$1\"))"; }
has() { [ "$(ui "exists $(named "$1")")" = true ]; }
value() { ui "get value of $(named "$1")"; }
# a real click in the middle of a control
press() {
  has "$1" || { echo "the window has no \"$1\""; screencapture -x dist/missing.png; ui 'get {role, name, description} of UI elements'; exit 1; }
  # shellcheck disable=SC2046
  set -- $(ui "set e to $(named "$1")
    set {x, y} to position of e
    set {w, h} to size of e
    return ((x + w div 2) as text) & \" \" & ((y + h div 2) as text)")
  $desk click "$1" "$2"; sleep 1
}
shot() { screencapture -x -o -l "$($desk window)" "dist/$1.png"; }
shut() { osascript -e 'tell application "System Events" to tell process "tonearm" to click (first button of window "Tonearm" whose subrole is "AXCloseButton")' > /dev/null; sleep 2; }
quit() { osascript -e "tell application \"$app\" to quit"; sleep 2; if pgrep -x tonearm; then echo "Quit did not end the app"; exit 1; fi; }
# need WHAT COMMAND...: says whether it holds, and stops if not
need() {
  what=$1; shift
  if "$@"; then echo "ok   $what"; else echo "FAIL $what"; screencapture -x dist/failed.png; cat ~/Library/Logs/Tonearm/log.txt; exit 1; fi | tee -a dist/checks.txt
  return "${PIPESTATUS[0]}"
}
not() { ! "$@"; }
is() { [ "$1" = "$2" ]; }
on_desktop() { is "$($desk on-desktop)" yes; }
opened() { [ -n "$($desk window)" ]; }
running() { pgrep -x tonearm > /dev/null; }
