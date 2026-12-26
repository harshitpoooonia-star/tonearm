# Does to the installed app what real computers do to it. It has to be running, with its window and its room, after each.
$ErrorActionPreference = 'Stop'
$log = "$env:LOCALAPPDATA\Tonearm\log.txt"
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type -Name V -Namespace W -MemberDefinition @'
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindow(string c, string t);
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowEx(IntPtr p, IntPtr a, string c, string t);
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern bool SystemParametersInfo(uint a, uint b, string c, uint f);
[DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
[DllImport("user32.dll")] public static extern bool IsZoomed(IntPtr h);
[DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
[DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
[DllImport("user32.dll")] public static extern void mouse_event(uint f, uint x, uint y, uint d, UIntPtr e);
[StructLayout(LayoutKind.Sequential)] public struct R { public int l, t, r, b; }
[DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out R r);
'@
$none = [IntPtr]::Zero
$any = [NullString]::Value # a plain $null becomes an empty title, which matches nothing
& "$PSScriptRoot\clear.ps1"
function Shot($name) {
  $b = [Windows.Forms.SystemInformation]::VirtualScreen
  $i = New-Object Drawing.Bitmap $b.Width, $b.Height
  [Drawing.Graphics]::FromImage($i).CopyFromScreen($b.Location, [Drawing.Point]::Empty, $b.Size)
  $i.Save("$PWD\dist\$name.png")
}
function Window { [W.V]::FindWindow('TonearmWindow', 'Tonearm') }
# a real click, this far (0..1) into a window or button
function Click($h, $x = 0.5, $y = 0.5) {
  if ($h -eq $none) { throw 'nothing to click' }
  $r = New-Object W.V+R; [W.V]::GetWindowRect($h, [ref]$r) | Out-Null
  [W.V]::SetCursorPos([int]($r.l + ($r.r - $r.l) * $x), [int]($r.t + ($r.b - $r.t) * $y)) | Out-Null; Start-Sleep -Milliseconds 200
  [W.V]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); [W.V]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep 2
}
function Button($text) { [W.V]::FindWindowEx((Window), $none, 'Button', $text) }
function Saved($key) { (Get-ItemProperty HKCU:\Software\Tonearm -ErrorAction SilentlyContinue).$key }
# the desktop's room hangs in Progman or in one of the WorkerW windows, whichever this Windows uses
function Room {
  $hosts = @([W.V]::FindWindow('Progman', $any)); $w = $none
  while (($w = [W.V]::FindWindowEx($none, $w, 'WorkerW', $any)) -ne $none) { $hosts += $w }
  foreach ($h in $hosts) { if ([W.V]::FindWindowEx($h, $none, 'TonearmRoom', $any) -ne $none) { return $true } }
  $false
}
function Tell($message, $w, $l) { [W.V]::PostMessage([W.V]::FindWindow('Tonearm', 'Tonearm'), $message, [IntPtr]$w, [IntPtr]$l) | Out-Null; Start-Sleep 4 }
function Alive($after, $window, $away = $false) {
  $n = @(Get-Process Tonearm -ErrorAction SilentlyContinue).Count
  $room = Room; $open = (Window) -ne $none
  "after ${after}: $n running, on the desktop $room, window $open" | Tee-Object dist\survive.txt -Append
  Shot "after-$($after -replace ' ', '-')"
  if ($n -ne 1 -or $room -eq $away -or ($window -and -not $open)) { Get-Content $log; throw "did not survive $after" }
}
(New-Object -ComObject Shell.Application).MinimizeAll()
Start-Process dist\Tonearm-Setup.exe -ArgumentList '/VERYSILENT' -Wait
$exe = "$env:LOCALAPPDATA\Programs\Tonearm\Tonearm.exe"
if (-not (Test-Path "$env:APPDATA\Microsoft\Windows\Start Menu\Programs\Tonearm.lnk")) { throw 'not in the Start menu' }
$player = Start-Process target\x86_64-pc-windows-msvc\release\examples\fake_player.exe -ArgumentList 'tests\covers\sun.png', '200', 'live' -PassThru -NoNewWindow
Start-Sleep 6
# the first time: a window with a tour, and nothing on the desktop
Start-Process $exe; Start-Sleep 8; Alive 'the first launch' $true $true
$room = [W.V]::FindWindowEx((Window), $none, 'TonearmRoom', $any)
foreach ($n in 1..7) {
  if ($n -eq 2) { Click (Button 'Play Another Record') }
  if ($n -eq 3) { Click $room 0.42 0.72; if ((Button 'Play') -eq $none) { throw 'a click on the record did not pause it' } }
  if ($n -eq 6) { Click (Button 'Morning') }
  Start-Sleep 2; Shot "tour-$n"
  if ($n -lt 7) { Click (Button 'Continue') }
}
if ((Saved Scene) -ne '1') { throw 'the tour did not save the room' }
if ((Saved Desktop) -ne '0' -or (Room)) { throw 'the desktop must stay as it is until asked for' }
if (Get-ItemProperty HKCU:\Software\Microsoft\Windows\CurrentVersion\Run -Name Tonearm -ErrorAction SilentlyContinue) { throw 'start at login must be off until asked for' }
Click (Button 'Start'); Alive 'the tour' $true $true
if ((Saved Welcomed) -ne '1') { throw 'the tour would come back' }
Click (Button 'Night'); Click (Button 'Settings'); Alive 'opening settings' $true $true
Click (Button 'Show the turntable on my desktop'); Alive 'putting it on the desktop' $true
Click (Button 'Done')
[W.V]::PostMessage((Window), 0x10, $none, $none) | Out-Null; Start-Sleep 3; Alive 'closing the window' $false
if ((Window) -ne $none) { throw 'the window did not close' }
# a maximised window in the way, as when a file manager is open
$form = "Add-Type -A System.Windows.Forms; (New-Object Windows.Forms.Form -Property @{ Text = 'In the way'; WindowState = 'Maximized' }).ShowDialog()"
$other = Start-Process powershell -WindowStyle Hidden -ArgumentList '-Command', $form -PassThru
foreach ($i in 1..30) { Start-Sleep 1; $w = [W.V]::FindWindow($any, 'In the way'); if ($w -ne $none -and [W.V]::IsZoomed($w)) { break } }
if (-not [W.V]::IsZoomed($w)) { throw 'the window meant to be in the way never opened' }
Start-Sleep 2
Start-Process $exe; Start-Sleep 5; Alive 'opening it twice' $true
if ([W.V]::GetForegroundWindow() -ne (Window)) { throw 'opening it twice did not bring the window to the front' }
Stop-Process $other -ErrorAction SilentlyContinue
Tell 0x111 1060 0; Alive 'taking it off the desktop' $true $true
Tell 0x111 1060 0; Alive 'putting it back' $true
$run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
function Login { [bool](Get-ItemProperty $run -Name Tonearm -ErrorAction SilentlyContinue) }
Tell 0x111 7 0; if (-not (Login)) { throw 'start at login was not added' }
Tell 0x111 7 0; if (Login) { throw 'start at login was not removed' }
Tell 0x111 7 0 # on again, so uninstalling has something to remove
Tell 0x111 1001 0; if ((Saved Scene) -ne '1') { throw 'the room was not saved' }
Stop-Process -Name Tonearm -Force; Start-Sleep 1; Start-Process $exe; Start-Sleep 6; Alive 'a crash' $true
Tell 0x111 15 0; if ((Saved Scene) -ne '0' -or (Saved Desktop) -ne '0' -or (Login)) { throw 'reset did not reset' }
Tell 0x111 1060 0
Tell 0x111 7 0
$i = New-Object Drawing.Bitmap 64, 64; $i.Save("$PWD\dist\wall.bmp", [Drawing.Imaging.ImageFormat]::Bmp)
[W.V]::SystemParametersInfo(20, 0, "$PWD\dist\wall.bmp", 3) | Out-Null; Start-Sleep 8; Alive 'a new wallpaper' $true
Stop-Process -Name explorer -Force; Start-Sleep 3
if (-not (Get-Process explorer -ErrorAction SilentlyContinue)) { Start-Process explorer }
Start-Sleep 20; & "$PSScriptRoot\clear.ps1"; Alive 'Explorer restarting' $true
Start-Process "$env:LOCALAPPDATA\Programs\Tonearm\unins000.exe" -ArgumentList '/VERYSILENT' -Wait; Start-Sleep 5
Get-Content $log
if (Login) { throw 'uninstalling left the login item' }
if ((Get-Process Tonearm -ErrorAction SilentlyContinue) -or (Test-Path $exe)) { throw 'uninstalling left it behind' }
if (Select-String -Quiet -Path $log -Pattern 'CRASH') { throw 'the log has a crash' }
Stop-Process $player -ErrorAction SilentlyContinue
