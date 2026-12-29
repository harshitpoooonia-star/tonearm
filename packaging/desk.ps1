# What the checks on real Windows desktops share: screenshots, finding Tonearm's windows, a real mouse.
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type -Name U -Namespace W -MemberDefinition @'
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindow(string c, string t);
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowEx(IntPtr p, IntPtr a, string c, string t);
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern bool SystemParametersInfo(uint a, uint b, string c, uint f);
[DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
[DllImport("user32.dll")] public static extern IntPtr SendMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
[DllImport("user32.dll")] public static extern IntPtr GetDlgItem(IntPtr h, int id);
[DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
[DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out R r);
[DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr h, out R r);
[DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr h, ref P p);
[DllImport("user32.dll")] public static extern IntPtr WindowFromPoint(P p);
[DllImport("user32.dll")] public static extern IntPtr GetAncestor(IntPtr h, uint f);
[DllImport("user32.dll")] public static extern bool IsZoomed(IntPtr h);
[DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int c);
[DllImport("user32.dll")] public static extern bool MoveWindow(IntPtr h, int x, int y, int w, int t, bool r);
[DllImport("user32.dll")] public static extern int GetWindowLong(IntPtr h, int i);
[DllImport("user32.dll")] public static extern int SetWindowLong(IntPtr h, int i, int v);
[DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
[DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
[DllImport("user32.dll")] public static extern void mouse_event(uint f, uint x, uint y, uint d, UIntPtr e);
public struct R { public int L, T, R_, B; }
public struct P { public int X, Y; }
'@
[W.U]::SetProcessDPIAware() | Out-Null
$none = [IntPtr]::Zero
$any = [NullString]::Value # a plain $null becomes an empty title, which matches nothing
$key = 'HKCU:\Software\Tonearm'
New-Item -ItemType Directory -Force dist | Out-Null

# Windows on ARM translates the program at its very first start, which has taken from 5 to over 8 seconds there
function Starts { @(@(Get-Content "$env:LOCALAPPDATA\Tonearm\log.txt" -ErrorAction SilentlyContinue) -match ' running$').Count }
function Open-Tonearm { $n = Starts; $script:app = Start-Process dist\Tonearm.exe -PassThru; foreach ($i in 1..40) { if ((Starts) -gt $n) { break }; Start-Sleep 1 }; "started after $i s" | Out-Host; Start-Sleep 3; & "$PSScriptRoot\clear.ps1" }
function Quit-Tonearm { Tell 0x111 8 0; if (-not $app.WaitForExit(5000)) { throw 'Quit did not end the app' } }
function App { [W.U]::FindWindow('TonearmWindow', $any) }
function Running { @(Get-Process Tonearm -ErrorAction SilentlyContinue).Count }
# the turntable on the desktop hangs in Progman or in one of the WorkerW windows, whichever this Windows uses
function Room {
  $hosts = @([W.U]::FindWindow('Progman', $any)); $w = $none
  while (($w = [W.U]::FindWindowEx($none, $w, 'WorkerW', $any)) -ne $none) { $hosts += $w }
  foreach ($h in $hosts) { if ([W.U]::FindWindowEx($h, $none, 'TonearmRoom', $any) -ne $none) { return $true } }
  $false
}
# a command from pages.rs, as the tray menu sends it
function Tell($message, $w, $l) { [W.U]::PostMessage([W.U]::FindWindow('Tonearm', 'Tonearm'), $message, [IntPtr]$w, [IntPtr]$l) | Out-Null; Start-Sleep 3 }
function CloseApp { [W.U]::PostMessage((App), 0x10, $none, $none) | Out-Null; Start-Sleep 2 }
function Saved($name) { (Get-ItemProperty $key -ErrorAction SilentlyContinue).$name }
function Login { [bool](Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' -Name Tonearm -ErrorAction SilentlyContinue) }

function Shot($name, $window) {
  $b = [Windows.Forms.SystemInformation]::VirtualScreen
  if ($window) { $r = New-Object W.U+R; [W.U]::GetWindowRect($window, [ref]$r) | Out-Null; $b = [Drawing.Rectangle]::FromLTRB($r.L, $r.T, $r.R_, $r.B) }
  $i = New-Object Drawing.Bitmap $b.Width, $b.Height
  [Drawing.Graphics]::FromImage($i).CopyFromScreen($b.Location, [Drawing.Point]::Empty, $b.Size)
  $i.Save("$PWD\dist\$name.png"); $i.Dispose()
}
function Mouse($x, $y) {
  [W.U]::SetCursorPos([int]$x, [int]$y) | Out-Null; Start-Sleep -Milliseconds 100
  [W.U]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); [W.U]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep 1
}
# clicks a place of the 2880 x 1800 room on the desktop
function ClickDesk($x, $y, $near = 1, $cx = 1440, $cy = 900) {
  $b = [Windows.Forms.Screen]::PrimaryScreen.Bounds; $s = [Math]::Max($b.Width / 2880, $b.Height / 1800) * $near
  Mouse ($b.Width / 2 + ($x - $cx) * $s) ($b.Height / 2 + ($y - $cy) * $s)
}
# where a place of the room is in Tonearm's window, which it fills
function Spot($x, $y) {
  $h = App; $r = New-Object W.U+R; [W.U]::GetClientRect($h, [ref]$r) | Out-Null
  $p = New-Object W.U+P; [W.U]::ClientToScreen($h, [ref]$p) | Out-Null
  $s = $r.R_ / 2880
  [int]($p.X + $x * $s); [int]($p.Y + $y * $s)
}
# a click on Tonearm's window, once the build machine's own notices are out of its way
function Click($x, $y) {
  $p = New-Object W.U+P; $p.X = $x; $p.Y = $y
  foreach ($i in 1..5) {
    if ([W.U]::GetAncestor([W.U]::WindowFromPoint($p), 2) -eq (App)) { return Mouse $x $y }
    & "$PSScriptRoot\clear.ps1"
  }
  Need $false 'nothing covers the window'
}
function ClickRoom($x, $y) { $p = Spot $x $y; Click $p[0] $p[1] }
function Color($x, $y) {
  $p = Spot $x $y; $i = New-Object Drawing.Bitmap 1, 1
  [Drawing.Graphics]::FromImage($i).CopyFromScreen($p[0], $p[1], 0, 0, $i.Size); $c = $i.GetPixel(0, 0); $i.Dispose(); $c
}
# a control in the window, by its command in pages.rs
function Control($id) {
  foreach ($n in 1..20) { $c = [W.U]::GetDlgItem((App), 3000 + $id); if ($c -ne $none) { break }; Start-Sleep -Milliseconds 500 } # a page opens slowly on a slow machine
  if ($c -eq $none) { Shot 'missing'; throw "the window has no control $id" }
  $c
}
function Has($id) { [W.U]::GetDlgItem((App), 3000 + $id) -ne $none }
function Press($id) { $r = New-Object W.U+R; [W.U]::GetWindowRect((Control $id), [ref]$r) | Out-Null; Click (($r.L + $r.R_) / 2) (($r.T + $r.B) / 2) }
# pasted, since the dialog's own suggestions eat letters that are typed while a slow machine still looks for them
function Choose-File($path) { Set-Clipboard $path; [Windows.Forms.SendKeys]::SendWait('^v'); Start-Sleep 1; [Windows.Forms.SendKeys]::SendWait('{ENTER}') }
function Checked($id) { [W.U]::SendMessage((Control $id), 0xF0, $none, $none) -eq [IntPtr]1 }
function Need($ok, $what) { "$(if ($ok) { 'ok  ' } else { 'FAIL' }) $what" | Tee-Object dist\checks.txt -Append | Out-Host; if (-not $ok) { Shot 'failed'; Get-Content "$env:LOCALAPPDATA\Tonearm\log.txt" -ErrorAction SilentlyContinue | Out-Host; throw $what } }
