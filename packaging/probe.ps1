. "$PSScriptRoot\desk.ps1"
& "$PSScriptRoot\clear.ps1"
(New-Object -ComObject Shell.Application).MinimizeAll()
function Cpu($p) { $p.Refresh(); $p.TotalProcessorTime.TotalSeconds }
$dwm = Get-Process dwm | Select-Object -First 1; $cores = [Environment]::ProcessorCount
$player = Start-Process target\x86_64-pc-windows-msvc\release\examples\fake_player.exe -ArgumentList 'tests\covers\sun.png', '900' -PassThru -NoNewWindow
foreach ($i in 1..5) {
  $d = Cpu $dwm; Start-Sleep 15; $idle = ((Cpu $dwm) - $d) / 15 / $cores * 100
  foreach ($which in $(if ($i % 2) { 'before', 'after' } else { 'after', 'before' })) {
    Remove-Item $key -Recurse -Force -ErrorAction SilentlyContinue; New-Item $key | Out-Null
    Set-ItemProperty $key Toured '1'; Set-ItemProperty $key Desktop '1'
    $app = Start-Process "dist\$which.exe" -PassThru; Start-Sleep 8; CloseApp; Start-Sleep 2
    $a = Cpu $app; $d = Cpu $dwm; Start-Sleep 30
    "{0} {1}: app {2:n3}% compositor {3:n3}% idle {4:n3}%" -f $i, $which, (((Cpu $app) - $a) / 30 / $cores * 100), (((Cpu $dwm) - $d) / 30 / $cores * 100), $idle | Out-Host
    Tell 0x111 8 0; $app.WaitForExit(5000) | Out-Null
  }
}
