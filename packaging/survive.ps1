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
[DllImport("user32.dll")] public static extern bool IsIconic(IntPtr h);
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
# the room hangs in Progman or in one of the WorkerW windows, whichever this Windows uses
function Room {
  $hosts = @([W.V]::FindWindow('Progman', $any)); $w = $none
  while (($w = [W.V]::FindWindowEx($none, $w, 'WorkerW', $any)) -ne $none) { $hosts += $w }
  if ([W.V]::FindWindow('TonearmRoom', 'Tonearm') -ne $none) { return $true }
  foreach ($h in $hosts) { if ([W.V]::FindWindowEx($h, $none, 'TonearmRoom', $any) -ne $none) { return $true } }
  $false
}
function Tell($message, $w, $l) { [W.V]::PostMessage([W.V]::FindWindow('Tonearm', 'Tonearm'), $message, [IntPtr]$w, [IntPtr]$l) | Out-Null; Start-Sleep 4 }
function Alive($after, $window, $away = $false) {
  $n = @(Get-Process Tonearm -ErrorAction SilentlyContinue).Count
  $room = Room; $open = [W.V]::FindWindow('TonearmSettings', 'Tonearm') -ne $none
  "after ${after}: $n running, room $room, window $open" | Tee-Object dist\survive.txt -Append
  Shot "after-$($after -replace ' ', '-')"
  if ($n -ne 1 -or $room -eq $away -or ($window -and -not $open)) { Get-Content $log; throw "did not survive $after" }
}
(New-Object -ComObject Shell.Application).MinimizeAll()
Start-Process dist\Tonearm-Setup.exe -ArgumentList '/VERYSILENT' -Wait
$exe = "$env:LOCALAPPDATA\Programs\Tonearm\Tonearm.exe"
if (-not (Test-Path "$env:APPDATA\Microsoft\Windows\Start Menu\Programs\Tonearm.lnk")) { throw 'not in the Start menu' }
$player = Start-Process target\x86_64-pc-windows-msvc\release\examples\fake_player.exe -ArgumentList 'tests\covers\sun.png', '200', 'live' -PassThru -NoNewWindow
Start-Sleep 6
Start-Process $exe; Start-Sleep 8; Alive 'a live stream' $true
[W.V]::PostMessage([W.V]::FindWindow('TonearmSettings', 'Tonearm'), 0x10, $none, $none) | Out-Null; Start-Sleep 2; Alive 'closing the window' $false
# a maximised window in the way, as when a file manager is open
$form = "Add-Type -A System.Windows.Forms; (New-Object Windows.Forms.Form -Property @{ Text = 'In the way'; WindowState = 'Maximized' }).ShowDialog()"
$other = Start-Process powershell -WindowStyle Hidden -ArgumentList '-Command', $form -PassThru
foreach ($i in 1..30) { Start-Sleep 1; $w = [W.V]::FindWindow($any, 'In the way'); if ($w -ne $none -and [W.V]::IsZoomed($w)) { break } }
if (-not [W.V]::IsZoomed($w)) { throw 'the window meant to be in the way never opened' }
Start-Sleep 2
Start-Process $exe; Start-Sleep 5; Alive 'opening it twice' $false
if (-not [W.V]::IsIconic($w)) { throw 'opening it twice left a window in front of the room' }
Stop-Process $other -ErrorAction SilentlyContinue
Tell 0x111 6 0; Alive 'hiding the room' $false $true
Tell 0x111 6 0; Alive 'showing the room' $false
Tell 0x8006 6 1; Alive 'window mode' $false
Tell 0x8006 6 0; Alive 'desktop mode' $false
$run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
function Login { [bool](Get-ItemProperty $run -Name Tonearm -ErrorAction SilentlyContinue) }
if (Login) { throw 'start at login must be off until asked for' }
Tell 0x111 7 0; if (-not (Login)) { throw 'start at login was not added' }
Tell 0x111 7 0; if (Login) { throw 'start at login was not removed' }
Tell 0x111 7 0 # on again, so uninstalling has something to remove
Tell 0x8006 0 1; if ((Get-ItemProperty HKCU:\Software\Tonearm).Scene -ne '1') { throw 'the room was not saved' }
Stop-Process -Name Tonearm -Force; Start-Sleep 1; Start-Process $exe; Start-Sleep 6; Alive 'a crash' $true
Tell 0x111 15 0; if ((Get-ItemProperty HKCU:\Software\Tonearm).Scene -ne '0' -or (Login)) { throw 'reset did not reset' }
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
