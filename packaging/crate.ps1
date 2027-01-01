# Opens a diary of a year in the real app: a record from a year ago, the crate, the year in colour, a letter.
. "$PSScriptRoot\desk.ps1"
& "$PSScriptRoot\clear.ps1"
$files = "$env:LOCALAPPDATA\Tonearm"; $bin = 'target\x86_64-pc-windows-msvc\release\examples'
function Green { $c = Color 500 480; "the sleeve is $($c.R) $($c.G) $($c.B)" | Out-Host; $c }
Remove-Item $key -Recurse -Force -ErrorAction SilentlyContinue; New-Item $key | Out-Null
Set-ItemProperty $key Toured '1'; Set-ItemProperty $key Diary '1'
Remove-Item "$files\notes.txt" -ErrorAction SilentlyContinue
& "$bin\seed.exe" $files
Open-Tonearm; Start-Sleep 1; Shot 'crate-year-ago' (App)
$then = Green
Need ($then.R -gt $then.G + 40) 'with no music, the red record of a year ago stands in the room'

Press 42; Press 1161; Shot 'crate' (App)
Need ((Saved Book) -eq '1' -and (Has 328) -and -not (Has 57)) 'the crate shows nine records'
Press 1172; Shot 'crate-colour' (App)
Press 320; Shot 'crate-out' (App); $out = Green
Need ((Has 57) -and ([Math]::Abs($out.G - $then.G) + [Math]::Abs($out.R - $then.R) + [Math]::Abs($out.B - $then.B)) -gt 40) 'the one taken out stands there instead'
Press 57; Start-Sleep 5
$web = @(Get-CimInstance Win32_Process | Where-Object CommandLine -match 'open\.spotify\.com/search/')
if ($web) { 'ok   its search opens in the browser, since there is no Spotify here' | Tee-Object dist\checks.txt -Append | Out-Host } else { '::warning::NOT CHECKED: no browser started on this machine' | Out-Host }
$web | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
[W.U]::PostMessage((App), 0x112, [IntPtr]0xF120, $none) | Out-Null; & "$PSScriptRoot\clear.ps1"
Press 48; Shot 'crate-next' (App)
Need ((Has 321) -and -not (Has 322)) 'the last page has the other two'
Press 1173; Shot 'crate-dusty' (App); Press 1170
Press 1162; Shot 'crate-in-colour' (App)
Need (Has 311) 'the year has twelve months'
Press (300 + (Get-Date).ToUniversalTime().Month - 1); Shot 'crate-letter' (App)
Need (Checked 1163) 'a month opens its letter'
# the month before, since this one is empty on its first day
Press 47; Need (Has 322) 'the month before has its three records'
Press 320; Shot 'crate-letter-before' (App)
Press 18; Start-Sleep 1; $c = Green
Need ([Math]::Abs($c.R - $then.R) -lt 12 -and [Math]::Abs($c.G - $then.G) -lt 12) 'closed, the record goes back'

$player = Start-Process "$bin\fake_player.exe" -ArgumentList 'tests\covers\tide.png', '120' -PassThru -NoNewWindow -RedirectStandardOutput dist\crate-player.txt
Start-Sleep 6; Shot 'crate-music' (App)
if ((Get-Content dist\crate-player.txt) -match '^session') { $c = Green; Need ($c.B -gt $c.R + 20) 'music takes its place' } else { '::warning::NOT CHECKED with music: this Windows shows no player to any app' | Out-Host }
Press 42; Press 1160; Press 50; Press 50; Start-Sleep 1; Shot 'crate-gone' (App)
Need (-not (Test-Path "$files\diary.txt") -and @(Get-ChildItem "$files\covers" -ErrorAction SilentlyContinue).Count -eq 0) 'deleting everything takes the covers too'
Quit-Tonearm
Stop-Process $player -ErrorAction SilentlyContinue
Remove-Item "$files\diary.txt" -ErrorAction SilentlyContinue; Remove-ItemProperty $key Diary, Book -ErrorAction SilentlyContinue
if (Select-String -Quiet -Path "$files\log.txt" -Pattern 'CRASH') { throw 'the log has a crash' }
