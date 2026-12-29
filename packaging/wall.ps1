# What hangs on the wall and how near the desktop looks, in the real app: lettering, a photo picked in Windows' own dialog, views.
. "$PSScriptRoot\desk.ps1"
& "$PSScriptRoot\clear.ps1"
(New-Object -ComObject Shell.Application).MinimizeAll()
$folder = "$env:LOCALAPPDATA\Tonearm"; $photo = "$folder\photo.rgb"
function Words($text) { [IO.File]::WriteAllText("$folder\notes.txt", "words`t$text`n") }
Remove-Item $key -Recurse -Force -ErrorAction SilentlyContinue; New-Item $key | Out-Null
Set-ItemProperty $key Toured '1'; Set-ItemProperty $key Wall '1'
Remove-Item $photo -ErrorAction SilentlyContinue
$player = Start-Process target\x86_64-pc-windows-msvc\release\examples\fake_player.exe -ArgumentList 'tests\covers\sun.png', '300' -PassThru -NoNewWindow -RedirectStandardOutput dist\wall-player.txt -RedirectStandardError dist\wall-player-errors.txt
Start-Sleep 4
$music = [bool]((Get-Content dist\wall-player.txt) -match '^session')

# every script the lyrics may come in, written with code points so that this file stays plain
$scripts = @{ arabic = 0x645, 0x631, 0x62D, 0x628, 0x627, 0x20, 0x628, 0x643; hindi = 0x928, 0x92E, 0x938, 0x94D, 0x924, 0x947; thai = 0xE2A, 0xE27, 0xE31, 0xE2A, 0xE14, 0xE35; hebrew = 0x5E9, 0x5DC, 0x5D5, 0x5DD; japanese = 0x611B, 0x3057, 0x3066, 0x308B }
Words (($scripts.Values | ForEach-Object { -join ($_ | ForEach-Object { [char]$_ }) }) -join '  ')
Open-Tonearm; Shot 'wall-scripts' (App); Quit-Tonearm
Words 'There is a light that never goes out'
Open-Tonearm; Press 61; Shot 'wall-clean' (App)
Press 1111; Start-Sleep 1; Shot 'wall-chalk' (App)
Press 1113; Start-Sleep 1; Shot 'wall-print' (App)
Press 1112; Start-Sleep 1; Shot 'wall-neon' (App)
Need ((Saved Lettering) -eq '2') 'the lettering is saved'

Need (-not (Has 56)) 'nothing to take down yet'
Press 55; Start-Sleep 4; Shot 'wall-dialog'
[Windows.Forms.SendKeys]::SendWait("$PWD\tests\photo.jpg"); Start-Sleep 1; [Windows.Forms.SendKeys]::SendWait('{ENTER}'); Start-Sleep 4
Need (Test-Path $photo) 'the photo is kept as a copy'
$b = [IO.File]::ReadAllBytes($photo); Need ([BitConverter]::ToUInt32($b, 0) -eq 800 -and [BitConverter]::ToUInt32($b, 4) -eq 533) 'and stands upright'
Shot 'wall-photo' (App)
Quit-Tonearm; Open-Tonearm; Shot 'wall-photo-again' (App); Press 61
Press 56; Start-Sleep 1; Need (-not (Test-Path $photo) -and -not (Has 56)) 'the photo can be taken down'
Press 55; Start-Sleep 3; [Windows.Forms.SendKeys]::SendWait('{ESC}'); Start-Sleep 2
Need ((App) -ne $none -and -not (Test-Path $photo)) 'and choosing none leaves the wall as it is'
Press 55; Start-Sleep 3; [Windows.Forms.SendKeys]::SendWait("$PWD\tests\photo.jpg{ENTER}"); Start-Sleep 3

Press 21; Press 206; Start-Sleep 3; Press 1121; Start-Sleep 2; CloseApp; Shot 'wall-closer'
Tell 0x111 1122 0; Shot 'wall-close-up'
if ($music) {
  $before = @(@(Get-Content dist\wall-player.txt) -match '^button').Count
  ClickDesk 1200 1100 1.5 1020 850; Start-Sleep 2 # the record's front edge, which is no groove
  Need (@(@(Get-Content dist\wall-player.txt) -match '^button').Count -gt $before) 'a click meets the record in the close view'
}
Tell 0x111 205 0; Tell 0x111 1132 0; Shot 'wall-small'
Need (Room) 'the small turntable stands on the desktop'
# snow: it lies on the taskbar at once, lets clicks through, and the pointer sweeps it away
function Snows { [W.U]::FindWindow('TonearmSnow', $any) -ne $none }
Need (-not (Snows)) 'no snow until it is asked for'
Tell 0x111 214 0; Start-Sleep 3; Need (Snows) 'the snow is there'; Shot 'snow'
$work = [Windows.Forms.Screen]::PrimaryScreen.WorkingArea
function White { $i = New-Object Drawing.Bitmap 200, 3; [Drawing.Graphics]::FromImage($i).CopyFromScreen(($work.Left + $work.Width / 2 - 100), ($work.Bottom - 4), 0, 0, $i.Size); $n = 0; foreach ($x in 0..199) { $c = $i.GetPixel($x, 1); if ($c.R -gt 175 -and $c.G -gt 185 -and $c.B -gt 200) { $n++ } }; $i.Dispose(); $n }
$before = White
foreach ($x in -160..160) { if ($x % 8 -eq 0) { [Windows.Forms.Cursor]::Position = New-Object Drawing.Point ($work.Left + $work.Width / 2 + $x), ($work.Bottom - 5); Start-Sleep -Milliseconds 45 } }
Start-Sleep 1; $after = White; Shot 'snow-swept'
"white of 200: $before before, $after after" | Tee-Object dist\checks.txt -Append | Out-Host
Need ($before -gt 150 -and $after -lt 60) 'the pointer sweeps it away'
Tell 0x111 214 0; Start-Sleep 1; Need (-not (Snows)) 'and it is gone when switched off'
Quit-Tonearm; Stop-Process $player -ErrorAction SilentlyContinue
if (Select-String -Quiet -Path "$folder\log.txt" -Pattern 'CRASH') { throw 'the log has a crash' }
