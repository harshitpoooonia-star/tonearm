# Runs the real app on a real Windows desktop with a fake player. Fails when it is over budget.
$ErrorActionPreference = 'Stop'
if (-not (Get-Process explorer -ErrorAction SilentlyContinue)) { Start-Process explorer; Start-Sleep 8 }
& "$PSScriptRoot\clear.ps1"
(New-Object -ComObject Shell.Application).MinimizeAll()
function Shot($name) {
  Add-Type -AssemblyName System.Windows.Forms, System.Drawing
  $b = [Windows.Forms.SystemInformation]::VirtualScreen
  $i = New-Object Drawing.Bitmap $b.Width, $b.Height
  [Drawing.Graphics]::FromImage($i).CopyFromScreen($b.Location, [Drawing.Point]::Empty, $b.Size)
  $i.Save("$PWD\dist\$name.png")
}
# The cover's colours, where the sleeve stands. Without them the app shows an empty room.
function Lit($name) {
  $i = New-Object Drawing.Bitmap "$PWD\dist\$name.png"
  $s = [Math]::Max($i.Width / 2880, $i.Height / 1800)
  $p = $i.GetPixel([int](600 * $s + ($i.Width - 2880 * $s) / 2), [int](480 * $s + ($i.Height - 1800 * $s) / 2)); $i.Dispose()
  "$name sleeve $($p.R) $($p.G) $($p.B)" | Out-Host
  ($p.R - $p.G) -gt 60
}
function Cpu($p) { $p.Refresh(); $p.TotalProcessorTime.TotalSeconds }
# set up as if the tour was done and the turntable put on the desktop
New-Item HKCU:\Software\Tonearm -Force | Out-Null
foreach ($k in 'Welcomed', 'Desktop', 'Told') { Set-ItemProperty HKCU:\Software\Tonearm $k '1' }
$dwm = Get-Process dwm | Select-Object -First 1
$d0 = Cpu $dwm; Start-Sleep 20; $idle = (Cpu $dwm) - $d0
$player = Start-Process target\x86_64-pc-windows-msvc\release\examples\fake_player.exe -ArgumentList 'tests\covers\sun.png', '150' -PassThru -NoNewWindow -RedirectStandardOutput dist\player.txt -RedirectStandardError dist\player-errors.txt
$app = Start-Process dist\Tonearm.exe -ArgumentList '--quiet' -PassThru
Start-Sleep 10
if ($app.HasExited) { throw "app exited with $($app.ExitCode)" }
& "$PSScriptRoot\clear.ps1"; Shot 'playing'
$a = Cpu $app; $d = Cpu $dwm; Start-Sleep 30
$cores = [Environment]::ProcessorCount
$cpu = ((Cpu $app) - $a) / 30 / $cores * 100
$sys = (((Cpu $dwm) - $d) / 30 - $idle / 20) / $cores * 100
$mb = $app.PrivateMemorySize64 / 1MB
Add-Type -Name U -Namespace W -MemberDefinition '[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindow(string c, string t); [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l); [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y); [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint x, uint y, uint d, UIntPtr e);'
function Ask($id) { [W.U]::PostMessage([W.U]::FindWindow('Tonearm', 'Tonearm'), 0x111, [IntPtr]$id, [IntPtr]0) | Out-Null }
# the same with the window open
Ask 14; Start-Sleep 5; Shot 'window'
$a = Cpu $app; $d = Cpu $dwm; Start-Sleep 20
$cpu2 = ((Cpu $app) - $a) / 20 / $cores * 100
$sys2 = (((Cpu $dwm) - $d) / 20 - $idle / 20) / $cores * 100
Ask 10; Start-Sleep 2
function Click($x, $y) {
  $b = [Windows.Forms.Screen]::PrimaryScreen.Bounds; $s = [Math]::Max($b.Width / 2880, $b.Height / 1800)
  [W.U]::SetCursorPos([int]($x * $s + ($b.Width - 2880 * $s) / 2), [int]($y * $s + ($b.Height - 1800 * $s) / 2)) | Out-Null
  [W.U]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); [W.U]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep 1
}
# the build machine's own notice about its paging file likes to sit on the record
Click 1812 1128 # its OK button, bare turntable otherwise
& "$PSScriptRoot\clear.ps1"
Click 1400 1500; foreach ($i in 1..5) { Click 1412 1062; Click 1300 1000 } # bare desk to give the desktop the focus, late on the needle's path, the record
$heard = Get-Content dist\player.txt
Stop-Process $player; Start-Sleep 6
$a = Cpu $app; Start-Sleep 20; $rest = (Cpu $app) - $a
Shot 'stopped'
Ask 5
Start-Sleep 3; Shot 'settings'
if ([W.U]::FindWindow('TonearmWindow', 'Tonearm') -eq [IntPtr]::Zero) { throw 'the settings window did not open' }
Ask 8
if (-not $app.WaitForExit(5000)) { throw 'Quit did not end the app' }
$heard; Get-Content dist\player-errors.txt
"with the window open: app CPU {0:n3}%  compositor +{1:n3}%" -f $cpu2, $sys2 | Tee-Object dist\window.txt
"app CPU {0:n3}%  compositor +{1:n3}%  private memory {2:n1} MB  CPU while stopped {3:n3}s" -f $cpu, $sys, $mb, $rest | Tee-Object dist\budget.txt
if ($cpu -gt 0.1 -or $sys -gt 1 -or $cpu2 -gt 0.1 -or $sys2 -gt 1 -or $mb -gt 60 -or $rest -gt 0.02) { throw 'over budget' }
# Some server versions of Windows have no media controls at all; then nothing below can be tried.
if (-not ($heard -match '^session')) { "::warning::NOT CHECKED with music: this Windows shows no player to any app" | Tee-Object dist\budget.txt -Append; exit 0 }
if (-not (Lit 'playing')) { throw 'the cover never appeared' }
if (@($heard -match '^seek 1[5-9]\d').Count -ne 5) { throw 'a click on the needle path did not reach the player' }
if (@($heard -match '^button').Count -ne 5) { throw 'a click on the record did not reach the player' }
