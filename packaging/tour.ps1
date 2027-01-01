# Goes through a first start of the real app with a real mouse, and takes a picture of every screen.
. "$PSScriptRoot\desk.ps1"
& "$PSScriptRoot\clear.ps1"
(New-Object -ComObject Shell.Application).MinimizeAll()
$NEXT = 24; $SKIP = 26; $NIGHT = 1000; $MORNING = 1001; $DESKTOP = 206; $LOGIN = 7

Remove-Item $key -Recurse -Force -ErrorAction SilentlyContinue
Open-Tonearm
Shot 'first-start'
Need ((App) -ne $none) 'the first start opens a window'
Need (-not (Room)) 'the first start leaves the desktop alone'
Need ((Has $NEXT) -and (Has $SKIP)) 'the first start shows the introduction'
Shot 'tour-1' (App)
$c = Color 600 480; ClickRoom 600 480; Start-Sleep 2; $d = Color 600 480
Need ([Math]::Abs($c.R - $d.R) + [Math]::Abs($c.G - $d.G) + [Math]::Abs($c.B - $d.B) -gt 40) "a click on the cover puts another one there ($($c.Name) to $($d.Name))"
Press $NEXT; Start-Sleep 1; Shot 'tour-2' (App)
ClickRoom 1412 1062; Start-Sleep 1; Shot 'tour-2-after-a-click-on-the-needle-path' (App)
Press $NEXT; Start-Sleep 1; Shot 'tour-3' (App)
Press $NEXT; Start-Sleep 3; Shot 'tour-4' (App) # between two lines, not in the fade
Press $NEXT; Start-Sleep 1; Shot 'tour-5' (App)
Press $NEXT; Start-Sleep 1
Need (Checked $NIGHT) 'the night room is the first choice'
Press $MORNING; Start-Sleep 1; Shot 'tour-6' (App)
Need ((Saved Scene) -eq '1') 'picking the morning room saves it'
Press $NEXT; Start-Sleep 1; Shot 'tour-7' (App)
Need (-not (Checked $LOGIN) -and -not (Login)) 'start at login is off'
Need (-not (Checked $DESKTOP) -and -not (Room)) 'the turntable on the desktop is off'
Press $NEXT; Start-Sleep 2
Need ((Has 1) -and -not (Has $NEXT)) 'the introduction ends in the main window'
Need (-not (Room)) 'after the introduction the desktop is still untouched'
Shot 'main-silent' (App)
Press 17; Start-Sleep 1; Shot 'settings' (App); Press 18; Start-Sleep 1
foreach ($p in @(21, 'rooms'), @(40, 'listen'), @(42, 'diary')) { if (Has $p[0]) { Press $p[0]; Start-Sleep 1; Shot $p[1] (App); Press 18; Start-Sleep 1 } }
Press 29; Start-Sleep 1
foreach ($i in 1..7 + 0) { Press (1110 + $i); Start-Sleep 2; Shot "player-$i" (App); Need ((Saved Player) -eq "$i" -and (Checked (1110 + $i))) "record player $i can be picked" }
Press 18; Start-Sleep 1
Press 6; Start-Sleep 3
Need (Room) 'the button at the top puts the turntable on the desktop'
CloseApp; Start-Sleep 2; Shot 'desktop'
Need ((Running) -eq 1 -and (Room)) 'closing the window keeps Tonearm and the turntable'
Tell 0x111 5 0; Need ((App) -ne $none) 'the tray icon opens the window again'
Tell 0x111 6 0; Need (-not (Room)) 'the tray menu takes the turntable off the desktop'
CloseApp; Need ((Running) -eq 1) 'closing the window keeps Tonearm by the clock'
Quit-Tonearm

Open-Tonearm
Need ((App) -ne $none -and (Has 1) -and -not (Has $NEXT)) 'the second start opens the main window, without the introduction'
Need (-not (Room)) 'the second start leaves the desktop alone'
Quit-Tonearm

# what 0.4 left behind: the bar, on the desktop, as it always was there
Remove-Item $key -Recurse -Force; New-Item $key | Out-Null
Set-ItemProperty $key Scene '2'; Set-ItemProperty $key Place '0'
Open-Tonearm
Need ((Has $NEXT) -and -not (Room)) 'after an update from 0.4 the introduction shows, and the desktop is free'
Press $SKIP; Start-Sleep 2; Shot 'updated-from-0.4' (App)
Need ((Has 1) -and -not (Room)) 'skipping it opens the main window'
Press 21; Start-Sleep 1; Shot 'rooms-bar' (App)
Need ((Checked 1002) -and -not (Room)) 'skipping it keeps the room that was picked in 0.4'
Quit-Tonearm
if (Select-String -Quiet -Path "$env:LOCALAPPDATA\Tonearm\log.txt" -Pattern 'CRASH') { throw 'the log has a crash' }
