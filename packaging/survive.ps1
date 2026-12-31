# Does to the installed app what real computers do to it. It has to be running, with its window and its room, after each.
. "$PSScriptRoot\desk.ps1"
$log = "$env:LOCALAPPDATA\Tonearm\log.txt"
& "$PSScriptRoot\clear.ps1"
function Alive($after, $window, $room) {
  $n = Running; $r = Room; $open = (App) -ne $none
  Shot "after-$($after -replace ' ', '-')"
  Need ($n -eq 1 -and $r -eq $room -and $open -eq $window) "after ${after}: $n running, window $open, on the desktop $r"
}
Remove-Item $key -Recurse -Force -ErrorAction SilentlyContinue; New-Item $key | Out-Null; Set-ItemProperty $key Toured '1'
(New-Object -ComObject Shell.Application).MinimizeAll()
Start-Process dist\Tonearm-Setup.exe -ArgumentList '/VERYSILENT' -Wait
$exe = "$env:LOCALAPPDATA\Programs\Tonearm\Tonearm.exe"
if (-not (Test-Path "$env:APPDATA\Microsoft\Windows\Start Menu\Programs\Tonearm.lnk")) { throw 'not in the Start menu' }
$player = Start-Process target\x86_64-pc-windows-msvc\release\examples\fake_player.exe -ArgumentList 'tests\covers\sun.png', '200', 'live' -PassThru -NoNewWindow
Start-Sleep 6
Start-Process $exe; Start-Sleep 8; Alive 'a live stream' $true $false
Tell 0x111 6 0; Alive 'asking for the desktop' $true $true
CloseApp; Alive 'closing the window' $false $true
# a maximised window in the way, as when a file manager is open
$form = "Add-Type -A System.Windows.Forms; (New-Object Windows.Forms.Form -Property @{ Text = 'In the way'; WindowState = 'Maximized' }).ShowDialog()"
$other = Start-Process powershell -WindowStyle Hidden -ArgumentList '-Command', $form -PassThru
foreach ($i in 1..30) { Start-Sleep 1; $w = [W.U]::FindWindow($any, 'In the way'); if ($w -ne $none -and [W.U]::IsZoomed($w)) { break } }
if (-not [W.U]::IsZoomed($w)) { throw 'the window meant to be in the way never opened' }
Start-Sleep 2
Start-Process $exe; Start-Sleep 5; Alive 'opening it twice' $true $true
Need ([W.U]::GetForegroundWindow() -eq (App)) 'opening it twice brings the window to the front'
Stop-Process $other -ErrorAction SilentlyContinue
if (Login) { throw 'start at login must be off until asked for' }
Tell 0x111 7 0; if (-not (Login)) { throw 'start at login was not added' }
Tell 0x111 7 0; if (Login) { throw 'start at login was not removed' }
Tell 0x111 7 0 # on again, so uninstalling has something to remove
Tell 0x8006 0 1; if ((Get-ItemProperty HKCU:\Software\Tonearm).Scene -ne '1') { throw 'the room was not saved' }
Stop-Process -Name Tonearm -Force; Start-Sleep 1; Start-Process $exe; Start-Sleep 6; Alive 'a crash' $true $true
Tell 0x111 15 0; if ((Get-ItemProperty HKCU:\Software\Tonearm).Scene -ne '0' -or (Login)) { throw 'reset did not reset' }
Alive 'a reset' $true $false
Tell 0x111 6 0
Tell 0x111 7 0
$i = New-Object Drawing.Bitmap 64, 64; $i.Save("$PWD\dist\wall.bmp", [Drawing.Imaging.ImageFormat]::Bmp)
[W.U]::SystemParametersInfo(20, 0, "$PWD\dist\wall.bmp", 3) | Out-Null; Start-Sleep 8; Alive 'a new wallpaper' $true $true
Stop-Process -Name explorer -Force; Start-Sleep 3
if (-not (Get-Process explorer -ErrorAction SilentlyContinue)) { Start-Process explorer }
Start-Sleep 20; & "$PSScriptRoot\clear.ps1"; Alive 'Explorer restarting' $true $true
Start-Process "$env:LOCALAPPDATA\Programs\Tonearm\unins000.exe" -ArgumentList '/VERYSILENT' -Wait; Start-Sleep 5
Get-Content $log
if (Login) { throw 'uninstalling left the login item' }
if ((Get-Process Tonearm -ErrorAction SilentlyContinue) -or (Test-Path $exe)) { throw 'uninstalling left it behind' }
if (Select-String -Quiet -Path $log -Pattern 'CRASH') { throw 'the log has a crash' }
Stop-Process $player -ErrorAction SilentlyContinue
