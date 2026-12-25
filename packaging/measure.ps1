$ErrorActionPreference = 'Stop'
if (-not (Get-Process explorer -ErrorAction SilentlyContinue)) { Start-Process explorer; Start-Sleep 8 }
& "$PSScriptRoot\clear.ps1"
(New-Object -ComObject Shell.Application).MinimizeAll()
Get-CimInstance Win32_VideoController | ForEach-Object { "GPU: $($_.Name) $($_.CurrentRefreshRate) Hz" }
Get-Process dwm | ForEach-Object { "dwm $($_.Id) session $($_.SessionId)" }; "my session $((Get-Process -Id $PID).SessionId), $([Environment]::ProcessorCount) cores"
Add-Type -Name A -Namespace W -MemberDefinition '[DllImport("user32.dll")] public static extern bool SystemParametersInfo(uint a, uint b, ref int c, uint f); [DllImport("user32.dll")] public static extern bool SystemParametersInfo(uint a, uint b, IntPtr c, uint f);'
$on = 0; [W.A]::SystemParametersInfo(0x1042, 0, [ref]$on, 0) | Out-Null; "animations on: $on"
[W.A]::SystemParametersInfo(0x1043, 0, [IntPtr]1, 3) | Out-Null
$on = 0; [W.A]::SystemParametersInfo(0x1042, 0, [ref]$on, 0) | Out-Null; "animations on, now: $on"
function Dwm { $t = 0; Get-Process dwm | ForEach-Object { $t += $_.TotalProcessorTime.TotalSeconds }; $t }
$n = [Environment]::ProcessorCount
$player = Start-Process target\x86_64-pc-windows-msvc\release\examples\fake_player.exe -ArgumentList 'tests\covers\sun.png', '900' -PassThru -NoNewWindow
foreach ($round in 1, 2) { foreach ($t in 'none', 'still', 'normal', 'step30', 'step20', 'tiny') {
  $env:TONEARM_TEST = $t
  if ($t -ne 'none') { $app = Start-Process target\x86_64-pc-windows-msvc\release\tonearm.exe -ArgumentList '--quiet' -PassThru }
  Start-Sleep 9; $a = Dwm; Start-Sleep 20; "{0,-7} compositor {1:n3}%" -f $t, (((Dwm) - $a) / 20 / $n * 100)
  if ($t -ne 'none') { Stop-Process $app; Start-Sleep 2 }
} }
Get-Content "$env:LOCALAPPDATA\Tonearm\log.txt" | Select-Object -Last 3
Stop-Process $player
