# Puts things on the desk, marks moments on a record, hears an album in the dark and gives away a mixtape, in the real app.
. "$PSScriptRoot\desk.ps1"
& "$PSScriptRoot\clear.ps1"
(New-Object -ComObject Shell.Application).MinimizeAll()
$files = "$env:LOCALAPPDATA\Tonearm"; $out = "$PWD\dist\yours-player.txt"; $next = "$PWD\dist\next.txt"; $picture = "$PWD\dist\mixtape.jpg"
function Kept($file, $what) { foreach ($i in 1..10) { if ((Test-Path $file) -and (Select-String -Quiet -Path $file -Pattern $what)) { return $true }; Start-Sleep -Milliseconds 500 }; $false }
function Gone($id) { foreach ($i in 1..20) { if (-not (Has $id)) { return $true }; Start-Sleep -Milliseconds 500 }; $false } # the page draws anew slowly on a slow machine
function Enter($id, $keys) { Press $id; [Windows.Forms.SendKeys]::SendWait($keys); Start-Sleep 2 }
Remove-Item $key -Recurse -Force -ErrorAction SilentlyContinue; New-Item $key | Out-Null; Set-ItemProperty $key Toured '1'
Remove-Item "$files\notes.txt", "$files\mixtape.txt", $next, $picture -ErrorAction SilentlyContinue
$player = Start-Process target\x86_64-pc-windows-msvc\release\examples\fake_player.exe -ArgumentList 'tests\covers\garden.png', '400', 'next=dist\next.txt' -PassThru -NoNewWindow -RedirectStandardOutput $out -RedirectStandardError dist\yours-player-errors.txt
Start-Sleep 4
Open-Tonearm
$music = [bool]((Get-Content $out) -match '^session')

Press 61; Press 1181; Press 1192; Press 1204; Shot 'yours-things' (App)
Need ((Saved PlaceLeft) -eq '1' -and (Saved PlaceMiddle) -eq '2' -and (Saved PlaceFront) -eq '4') 'the things on the desk are saved'
Press 1183; Press 1194; Press 1201; Shot 'yours-other-things' (App)
Press 1180; Press 1190; Press 1200

if ($music) {
  Press 60; Shot 'yours-marked' (App)
  Need (Kept "$files\notes.txt" '^chalk\t') 'a moment is marked'
  Need (-not (Select-String -Quiet -Path "$files\notes.txt" -Pattern 'Pressing|Nobody|Record')) 'without the name of the song'
  Start-Sleep 8; Press 60; Press 41; Shot 'yours-marks' (App)
  Need ((Has 340) -and (Has 341)) 'both moments are on the back of the sleeve'
  Press 340; Start-Sleep 1
  Need ([bool]((Get-Content $out) -match '^seek \d')) 'and one click goes back to one'
  Press 61; Press 1181; Press 29; Press 1115; Start-Sleep 2; Shot 'yours-suitcase' (App) # the marks and a plant beside another player
  Need ((Saved Player) -eq '5') 'another player is on the desk with them'
  Press 1110; Press 61; Press 1180
  Press 62; Press 63; Start-Sleep 1

  Press 40; Press 59; Start-Sleep 2; Shot 'yours-dark' (App); $dark = (Color 500 480).G
  Press 2; Need (-not ((Get-Content $out) -match '^button 6$')) 'an album in the dark has no Next'
  Set-Content $next 'now'; Start-Sleep 8; Shot 'yours-over' (App)
  Need ([bool]((Get-Content $out) -match '^button 1$')) 'when the album ends, the player is told to pause'
  Need ((Color 500 480).G -gt $dark + 20) 'and the light is back' # on the sleeve
  Press 45

  Press 62; Press 63; Start-Sleep 1
  Need ((Has 360) -and (Has 361)) 'two songs are on the mixtape'
  Enter 64 'Sunday morning'; Enter 65 'Mia'; Shot 'yours-rings' (App)
  Press 1211; Start-Sleep 1; Shot 'yours-brush' (App)
  Press 1212; Start-Sleep 1; Shot 'yours-hills' (App)
  Need ((Kept "$files\mixtape.txt" 'Sunday morning') -and (Kept "$files\mixtape.txt" 'Second Pressing')) 'the mixtape is saved'
  Press 66; Start-Sleep 4; Shot 'yours-dialog'
  Choose-File $picture; Start-Sleep 6
  Need ((Test-Path $picture) -and (Get-Item $picture).Length -gt 100000) 'its picture is saved'
  $i = [Drawing.Image]::FromFile($picture); $w = $i.Width; $i.Dispose(); Need ($w -eq 1600) 'in full size'
  Press 381; Need ([bool]((Get-Content "$files\mixtape.txt")[2] -match 'Second Pressing')) 'a song moves up'
  Press 360; Need (Gone 361) 'and comes off'
  Press 67; Need (Test-Path "$files\mixtape.txt") 'starting over asks once more'
  Press 67; Need (-not (Test-Path "$files\mixtape.txt")) 'and then the tape is empty'
} else { '::warning::NOT CHECKED with music: this Windows shows no player to any app' | Out-Host }
Quit-Tonearm; Stop-Process $player -ErrorAction SilentlyContinue
if (Select-String -Quiet -Path "$files\log.txt" -Pattern 'CRASH') { throw 'the log has a crash' }
