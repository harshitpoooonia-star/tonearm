# Uses what is the user's own in the real app, with a real mouse and keyboard: notes, a side, the wall, the diary.
. "$PSScriptRoot\desk.ps1"
& "$PSScriptRoot\clear.ps1"
(New-Object -ComObject Shell.Application).MinimizeAll()
$NOTE = 53; $LOVE = 46; $DAYLIGHT = 208; $KEEP = 210; $FORGET = 50
$notes = "$env:LOCALAPPDATA\Tonearm\notes.txt"; $diary = "$env:LOCALAPPDATA\Tonearm\diary.txt"
function Enter($id, $keys) { Press $id; [Windows.Forms.SendKeys]::SendWait($keys); Start-Sleep 4 } # the ARM machine shows some 40 letters a second
# slow machines are still typing when the keys are sent: at worst six letters a second
function Kept($file, $what) { foreach ($i in 1..20) { if ((Test-Path $file) -and (Select-String -Quiet -Path $file -SimpleMatch $what)) { return $true }; Start-Sleep -Milliseconds 500 }; $false }
Remove-Item $key -Recurse -Force -ErrorAction SilentlyContinue; New-Item $key | Out-Null; Set-ItemProperty $key Toured '1'
Remove-Item $notes, $diary -ErrorAction SilentlyContinue
$env:TONEARM_HURRY = '44' # a side takes half a minute
$player = Start-Process target\x86_64-pc-windows-msvc\release\examples\fake_player.exe -ArgumentList 'tests\covers\tide.png', '400' -PassThru -NoNewWindow -RedirectStandardOutput dist\mine-player.txt -RedirectStandardError dist\mine-player-errors.txt
Start-Sleep 4
Open-Tonearm
$music = [bool]((Get-Content dist\mine-player.txt) -match '^session')
if ($music) {
  Press 41; Start-Sleep 1
  Enter $NOTE 'Bought in the rain.{ENTER}The second side is better.'
  Need (Kept $notes 'Bought in the rain.\nThe second side is better.') 'a sleeve note is saved while it is typed'
  Need (-not (Kept $notes 'Test Pressing') -and -not (Kept $notes 'Nobody')) 'without the name of the record or the artist'
  Shot 'mine-sleeve' (App)
  Press $LOVE; Start-Sleep 1; Shot 'mine-loved' (App)
  Need (Kept $notes 'loved') 'the record is loved'
  Press $NOTE; [Windows.Forms.SendKeys]::SendWait('{ESC}'); Start-Sleep 1
  Need ((App) -ne $none -and -not (Has $NOTE)) 'Esc goes from the note back to the room'
} else { '::warning::NOT CHECKED with music: this Windows shows no player to any app' | Out-Host }

Press 61; Press 1091; Start-Sleep 1; Enter 52 'Be here now'; Shot 'mine-words' (App)
Need (Kept $notes 'Be here now') 'words for the wall are saved'
Press 1092; Start-Sleep 1; Shot 'mine-question' (App)
Press 40; Start-Sleep 1; Shot 'mine-listen' (App)
Press $DAYLIGHT; Start-Sleep 1; Shot 'mine-daylight' (App)
Need ((Saved DayLight) -eq '1' -and (Saved Wall) -eq '2') 'both choices are saved'
Press $DAYLIGHT
Enter 51 'Reading'; Press 43; Start-Sleep 2; Shot 'mine-side' (App)
Need (Has 45) 'a side runs'
Start-Sleep 32; Shot 'mine-side-over' (App)
Need ((Has 43) -and (Has 45)) 'the side is over and can be turned'
if ($music) { Need ([bool]((Get-Content dist\mine-player.txt) -match '^button 1$')) 'and the player was told to pause' }
Press 45; Start-Sleep 1; Press 44; Start-Sleep 36; Shot 'mine-evening' (App)
if ($music) { Need ([bool]((Get-Content dist\mine-player.txt) -match '^button 0$')) 'winding down starts the paused player' }
Start-Sleep 8; Shot 'mine-good-night' (App); Press 45

[W.U]::SetCursorPos(700, 500) | Out-Null; Tell 0x8000 0 0x205; Shot 'mine-menu'; [Windows.Forms.SendKeys]::SendWait('{ESC}'); Start-Sleep 1

Need (-not (Test-Path $diary)) 'nothing was written down while the diary was off'
Press 17; Press $KEEP; Start-Sleep 1; Shot 'mine-settings' (App)
Need ((Saved Diary) -eq '1') 'the diary is on'
if ($music) {
  if (@((Get-Content dist\mine-player.txt) -match '^button')[-1] -eq 'button 1') { Tell 0x111 1 0 }
  Start-Sleep 35; Quit-Tonearm
  Need (Kept $diary 'Test Pressing') 'the diary has the song'
  Open-Tonearm
  Press 42; Enter 54 'A quiet day.'; Shot 'mine-diary' (App)
  Need (Kept $notes 'A quiet day.') 'and a line about the day'
  Press 17; Press $KEEP; Start-Sleep 1; Shot 'mine-diary-off' (App)
  Need ((Has $FORGET) -and (Test-Path $diary)) 'switched off, it asks what to do with what is there'
  Press $FORGET; Need (Test-Path $diary) 'deleting asks once more'
  Press $FORGET; Start-Sleep 1
  Need (-not (Test-Path $diary) -and -not (Kept $notes 'A quiet day.')) 'and then everything is gone'
  Need (Kept $notes 'Bought in the rain.') 'but not the sleeve notes'
}
Quit-Tonearm
Stop-Process $player -ErrorAction SilentlyContinue
if (Select-String -Quiet -Path "$env:LOCALAPPDATA\Tonearm\log.txt" -Pattern 'CRASH') { throw 'the log has a crash' }
