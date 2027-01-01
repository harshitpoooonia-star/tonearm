# Installs the Store package on a real Windows desktop, signed for this machine only, and uses it as people do.
# The app's own registry and files are out of sight here, so this looks at what it shows and what a player hears from it.
. "$PSScriptRoot\desk.ps1"
Import-Module Appx -UseWindowsPowerShell -WarningAction SilentlyContinue # PowerShell 7 can't load it by itself
& "$PSScriptRoot\clear.ps1"
$FORWARD = 24; $SKIP = 26; $NIGHT = 1000; $MORNING = 1001; $SETTINGS = 17; $NOW = 18; $LOGIN = 7; $LOGS = 9; $UPDATES = 207; $CONNECT = 10; $CLIENT = 20
$files = "$env:LOCALAPPDATA\Tonearm"
$kit = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\10.*\x64\signtool.exe" | Sort-Object { [version]$_.Directory.Parent.Name } | Select-Object -Last 1 -ExpandProperty FullName
function Note($what) { "$what" | Tee-Object dist\checks.txt -Append | Out-Host }

$cert = New-SelfSignedCertificate -Type Custom -Subject 'CN=Tonearm Test' -KeyUsage DigitalSignature -FriendlyName 'Tonearm Test' -CertStoreLocation Cert:\CurrentUser\My -TextExtension '2.5.29.37={text}1.3.6.1.5.5.7.3.3', '2.5.29.19={text}'
Export-Certificate -Cert $cert -FilePath dist\test.cer | Out-Null
Import-Certificate -FilePath dist\test.cer -CertStoreLocation Cert:\LocalMachine\TrustedPeople | Out-Null
Copy-Item dist\Tonearm-Store.msix dist\test-signed.msix
& $kit sign /fd SHA256 /sha1 $cert.Thumbprint dist\test-signed.msix | Out-Host; if ($LASTEXITCODE) { throw 'signing for the test failed' }

function Install { Add-AppxPackage dist\test-signed.msix; $script:pkg = Get-AppxPackage Tonearm.Test; $script:own = "$env:LOCALAPPDATA\Packages\$($pkg.PackageFamilyName)\LocalCache\Local\Tonearm" }
function Log { if (Test-Path "$own\log.txt") { "$own\log.txt" } else { "$files\log.txt" } }
function Open-Store {
  Start-Process explorer.exe "shell:AppsFolder\$($pkg.PackageFamilyName)!Tonearm"
  foreach ($i in 1..40) { Start-Sleep 1; if ((App) -ne $none) { break } }
  Start-Sleep 3; & "$PSScriptRoot\clear.ps1"
  $script:app = Get-Process Tonearm
}
function Task { (Get-ItemProperty "HKCU:\Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\SystemAppData\$($pkg.PackageFamilyName)\Tonearm" -ErrorAction SilentlyContinue).State }
function Elsewhere { (New-Object -ComObject Shell.Application).MinimizeAll(); Start-Sleep 2 }
function Heard($what) { @(@(Get-Content dist\store-player.txt) -match $what).Count }
# how bright the desk under the lamp is, on the desktop
function Bright {
  $b = [Windows.Forms.Screen]::PrimaryScreen.Bounds; $i = New-Object Drawing.Bitmap $b.Width, $b.Height
  [Drawing.Graphics]::FromImage($i).CopyFromScreen($b.Location, [Drawing.Point]::Empty, $b.Size); $n = 0; $sum = 0
  for ($x = 0; $x -lt $b.Width; $x += 16) { for ($y = 0; $y -lt $b.Height * 0.9; $y += 16) { $c = $i.GetPixel($x, $y); $sum += $c.R + $c.G + $c.B; $n++ } }
  $i.Dispose(); $sum / $n
}

# ---- a first start, on a computer that never had Tonearm
Remove-Item $key -Recurse -Force -ErrorAction SilentlyContinue
Remove-Item $files -Recurse -Force -ErrorAction SilentlyContinue
$player = Start-Process target\x86_64-pc-windows-msvc\release\examples\fake_player.exe -ArgumentList 'tests\covers\sun.png', '600' -PassThru -NoNewWindow -RedirectStandardOutput dist\store-player.txt
Install; Open-Store
Need ((App) -ne $none -and (Has $SKIP)) 'from the Store: the first start opens the introduction'
Need ($app.Path -like "$($pkg.InstallLocation)*") "it runs from its package: $($app.Path)"
Need (-not (Room)) 'the first start leaves the desktop alone'
Shot 'store-first-start' (App)
# what the taskbar shows for it, with the icon from the package
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
function Button {
  $bar = [Windows.Automation.AutomationElement]::FromHandle([W.U]::FindWindow('Shell_TrayWnd', $any))
  @($bar.FindAll('Descendants', [Windows.Automation.Condition]::TrueCondition) | Where-Object { $_.Current.Name -match 'Tonearm' -or $_.Current.AutomationId -match 'Tonearm' } | ForEach-Object { "$($_.Current.Name) [$($_.Current.AutomationId)]" })
}
# the taskbar before Windows 11 tells nobody what is in it, only the picture shows it
function Wait-Button { foreach ($i in 1..15) { $b = Button; if ($b) { return $b }; Start-Sleep 1 }; if ([Environment]::OSVersion.Version.Build -lt 22000) { 'see the picture' } }
$b = Wait-Button
Shot 'store-taskbar'; Need $b "it has its button in the taskbar: $b"
Press $SKIP; Start-Sleep 2
Press $SETTINGS; Start-Sleep 1; Shot 'store-settings' (App)
Need (-not (Has $UPDATES)) 'it leaves new versions to the Store'
Need (-not (Checked $LOGIN) -and (Task) -ne 2) "start at login is off (Windows says $(Task))"
Press $LOGIN; Need ((Checked $LOGIN) -and (Task) -eq 2) "switched on, Windows starts it at login (Windows says $(Task))"
Press $LOGIN; Need (-not (Checked $LOGIN) -and (Task) -ne 2) "and switched off again (Windows says $(Task))"
Need (-not (Login)) 'the old list of programs to start is left alone'

Tell 0x111 $LOGS 0; Start-Sleep 3
$shown = @((New-Object -ComObject Shell.Application).Windows() | ForEach-Object { try { $_.Document.Folder.Self.Path } catch {} })
Need ($shown -contains $own) "the log folder opens: $shown"
Need (Select-String -Quiet -Path (Log) -Pattern 'starts from the Store') 'and the log in it is the right one'
(New-Object -ComObject Shell.Application).Windows() | ForEach-Object { $_.Quit() }; Start-Sleep 1

# the door that Spotify's sign-in waits behind, on this computer's own address
$box = Control $CLIENT
Add-Type -Name T -Namespace W -MemberDefinition '[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr SendMessage(IntPtr h, uint m, IntPtr w, string l);'
[W.T]::SendMessage($box, 12, $none, '0123456789abcdef0123456789abcdef') | Out-Null
Tell 0x111 $CONNECT 0
$door = Get-NetTCPConnection -State Listen -OwningProcess $app.Id -ErrorAction SilentlyContinue | Select-Object -First 1
Need $door 'it can wait for a browser on 127.0.0.1'
$answer = try { (Invoke-WebRequest "http://127.0.0.1:$($door.LocalPort)/hello" -UseBasicParsing -SkipHttpErrorCheck).Content } catch { "$_" }
Need ("$answer" -match 'Nothing here') "and another program reaches it there: $answer"
Get-Process msedge, chrome, firefox -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
[W.U]::PostMessage((App), 0x112, [IntPtr]0xF120, $none) | Out-Null; & "$PSScriptRoot\clear.ps1"

# ---- the turntable on the desktop
Tell 0x111 $NOW 0; Press 6; Start-Sleep 3
Need (Room) 'the turntable goes on the desktop, behind the icons'
CloseApp; Elsewhere; & "$PSScriptRoot\clear.ps1"; Shot 'store-desktop'
Need ((Running) -eq 1 -and (Room)) 'closing the window keeps it there'
$lit = Bright; ClickDesk 2480 750; Start-Sleep 2; $dark = Bright; Shot 'store-desktop-lamp'
Need ([Math]::Abs($lit - $dark) -gt 3) "a click on the lamp switches it ($([int]$lit) to $([int]$dark))"
ClickDesk 2480 750; Start-Sleep 2; $again = Bright
Need ([Math]::Abs($lit - $again) -lt [Math]::Abs($lit - $dark) / 2) "and another one back ($([int]$again))"
if (Heard '^session') {
  $was = Heard '^button'; ClickDesk 1300 1000; Need ((Heard '^button') -eq $was + 1) 'a click on the record plays or pauses, once'
  $was = Heard '^button'; ClickDesk 500 700; Need ((Heard '^button') -eq $was + 1) 'a click on the sleeve skips, once'
  $was = Heard '^seek 1[5-9]\d'; ClickDesk 1412 1062; Need ((Heard '^seek 1[5-9]\d') -eq $was + 1) "a click on the needle's path jumps, once"
} else { '::warning::NOT CHECKED with music: this Windows shows no player to any app' | Out-Host }
Stop-Process -Name explorer -Force; Start-Sleep 3
if (-not (Get-Process explorer -ErrorAction SilentlyContinue)) { Start-Process explorer }
foreach ($i in 1..30) { Start-Sleep 1; if (Room) { break } }
Need ((Room) -and (Running) -eq 1) "it is back after Explorer restarted ($i s)"
Tell 0x111 5 0; Need ((App) -ne $none) 'the tray icon opens the window again'
$b = Wait-Button
Shot 'store-taskbar-again'; Need $b "and its button is in the new taskbar: $b"

# ---- removed from Settings while it runs
Remove-AppxPackage $pkg.PackageFullName; Start-Sleep 3
Need ((Running) -eq 0 -and -not (Room)) 'removing it ends it and frees the desktop'
Need (-not (Test-Path (Split-Path (Split-Path (Split-Path $own))))) 'and takes its files along'
Need (-not (Test-Path $key) -and -not (Test-Path $files)) 'nothing of it was ever outside its package'

# ---- over Tonearm from the normal installer: the morning room, a diary of a year
New-Item $key | Out-Null
Set-ItemProperty $key Toured '1'; Set-ItemProperty $key Scene '1'; Set-ItemProperty $key Diary '1'
& target\x86_64-pc-windows-msvc\release\examples\seed.exe $files
$size = (Get-Item "$files\diary.txt").Length
Install; Open-Store
Need ((Has 1) -and -not (Has $SKIP)) 'someone who had Tonearm is not introduced to it again'
Press 21; Need (Checked $MORNING) 'their room is the one they had'
Press $NOW; Press 42; Press 1161; Shot 'store-crate' (App); Need (Has 328) 'their diary is there'
Press $NOW; Press 21; Press $NIGHT; Start-Sleep 1; Quit-Tonearm
Open-Store; Press 21; Need (Checked $NIGHT) 'what they change is kept'
Quit-Tonearm
Note "the installer's own copy of the room is still $(Saved Scene), its diary went from $size to $((Get-Item "$files\diary.txt").Length) bytes"
if (Select-String -Quiet -Path (Log) -Pattern 'CRASH') { throw 'the log has a crash' }
Get-Content (Log) | Out-Host

# what their uninstaller deletes when it is asked to delete everything
Remove-Item $key -Recurse -Force; Remove-Item $files -Recurse -Force
Open-Store; $room = if (Has $SKIP) { 'the introduction' } else { 'the main window' }; Quit-Tonearm
Note "after the old settings and files were deleted, the Store version starts with $room"
Remove-AppxPackage $pkg.PackageFullName
Stop-Process $player -ErrorAction SilentlyContinue
Remove-Item dist\test-signed.msix, dist\test.cer -ErrorAction SilentlyContinue
