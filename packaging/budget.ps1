# Runs the real app on a real Windows desktop with a fake player. Fails when it is over budget.
. "$PSScriptRoot\desk.ps1"
if (-not (Get-Process explorer -ErrorAction SilentlyContinue)) { Start-Process explorer; Start-Sleep 8 }
& "$PSScriptRoot\clear.ps1"
(New-Object -ComObject Shell.Application).MinimizeAll()
# The cover's colours, where the sleeve stands. Without them the app shows an empty room.
function Lit($name) {
  $i = New-Object Drawing.Bitmap "$PWD\dist\$name.png"
  $s = [Math]::Max($i.Width / 2880, $i.Height / 1800)
  $p = $i.GetPixel([int](600 * $s + ($i.Width - 2880 * $s) / 2), [int](480 * $s + ($i.Height - 1800 * $s) / 2)); $i.Dispose()
  "$name sleeve $($p.R) $($p.G) $($p.B)" | Out-Host
  ($p.R - $p.G) -gt 60
}
function Cpu($p) { $p.Refresh(); $p.TotalProcessorTime.TotalSeconds }
$dwm = Get-Process dwm | Select-Object -First 1
$d0 = Cpu $dwm; Start-Sleep 20; $idle = (Cpu $dwm) - $d0
$player = Start-Process target\x86_64-pc-windows-msvc\release\examples\fake_player.exe -ArgumentList 'tests\covers\sun.png', '330' -PassThru -NoNewWindow -RedirectStandardOutput dist\player.txt -RedirectStandardError dist\player-errors.txt
Remove-Item $key -Recurse -Force -ErrorAction SilentlyContinue; New-Item $key | Out-Null; Set-ItemProperty $key Toured '1'
$app = Start-Process dist\Tonearm.exe -PassThru
Start-Sleep 10
if ($app.HasExited) { throw "app exited with $($app.ExitCode)" }
& "$PSScriptRoot\clear.ps1"; Shot 'main' (App)
$cores = [Environment]::ProcessorCount
$over = $false
# Windows on ARM translates this x64 program, and that machine draws without a graphics card. Its limits are twice as high.
$slow = if ($env:PROCESSOR_ARCHITEW6432 -eq 'ARM64' -or [Runtime.InteropServices.RuntimeInformation]::OSArchitecture -eq 'Arm64') { 2 } else { 1 }
# A busy moment of the build machine is not the app: over budget means twice in a row. Both measurements are printed.
function Measure-Tonearm($what, $limit = $slow, $again = $true) {
  $a = Cpu $app; $d = Cpu $dwm; Start-Sleep 30
  $cpu = ((Cpu $app) - $a) / 30 / $cores * 100
  $sys = (((Cpu $dwm) - $d) / 30 - $idle / 20) / $cores * 100
  $mb = $app.PrivateMemorySize64 / 1MB
  "{0}: app CPU {1:n3}%  compositor +{2:n3}%  private memory {3:n1} MB" -f $what, $cpu, $sys, $mb | Tee-Object dist\budget.txt -Append | Out-Host
  if ($cpu -gt 0.1 * $slow -or $sys -gt $limit -or $mb -gt 60) {
    if ($again) { Measure-Tonearm "$what, again" $limit $false } else { $script:over = $true }
  }
}
Measure-Tonearm 'window'
ClickRoom 1300 1000; ClickRoom 1412 1062; Press 1 # the record, late on the needle's path, the Play or Pause button
Press 6; Start-Sleep 2; Measure-Tonearm 'window and desktop' $(if ($slow -eq 2) { 3 } else { 1 }) # two records turn at once
CloseApp; & "$PSScriptRoot\clear.ps1"; Shot 'playing'
Measure-Tonearm 'desktop'
# the build machine's own notice about its paging file likes to sit on the record
ClickDesk 1812 1128 # its OK button, bare turntable otherwise
& "$PSScriptRoot\clear.ps1"
ClickDesk 1400 1500; foreach ($i in 1..5) { ClickDesk 1412 1062; ClickDesk 1300 1000 } # bare desk to give the desktop the focus, late on the needle's path, the record
# the player with the most to draw, with its lights that count, near the start of the song.
# The clicks above left it paused, so its start and stop button is for playing first and for pausing after.
Tell 0x111 1114 0; ClickDesk 1532 1101; ClickDesk 1022 1180; Start-Sleep 4; & "$PSScriptRoot\clear.ps1"; Measure-Tonearm 'desktop, Club'; Shot 'playing-club'
ClickDesk 1022 1180; Start-Sleep 1
$heard = Get-Content dist\player.txt
Stop-Process $player; Start-Sleep 6
$a = Cpu $app; Start-Sleep 20; $rest = (Cpu $app) - $a
Shot 'stopped'
Tell 0x111 8 0
if (-not $app.WaitForExit(5000)) { throw 'Quit did not end the app' }
$heard; Get-Content dist\player-errors.txt
"CPU while stopped {0:n3}s" -f $rest | Tee-Object dist\budget.txt -Append
if ($over -or $rest -gt 0.02) { throw 'over budget' }
# Some server versions of Windows have no media controls at all; then nothing below can be tried.
if (-not ($heard -match '^session')) { "::warning::NOT CHECKED with music: this Windows shows no player to any app" | Tee-Object dist\budget.txt -Append; exit 0 }
if (-not (Lit 'playing')) { throw 'the cover never appeared' }
if (@($heard -match '^seek 1[5-9]\d').Count -ne 6) { throw 'a click on the needle path did not reach the player' }
if (@($heard -match '^button').Count -ne 9) { throw 'a click on the record, the button or the switch of the Club did not reach the player' }
