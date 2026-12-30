# Clicks the turntable on the desktop the way people do: coming from another window, without a click to wake the desktop first.
param($exe = 'dist\Tonearm.exe')
. "$PSScriptRoot\desk.ps1"
& "$PSScriptRoot\clear.ps1"
(New-Object -ComObject Shell.Application).MinimizeAll()
$player = Start-Process target\x86_64-pc-windows-msvc\release\examples\fake_player.exe -ArgumentList 'tests\covers\sun.png', '600' -PassThru -NoNewWindow -RedirectStandardOutput dist\clicked.txt -RedirectStandardError dist\clicked-errors.txt
Remove-Item $key -Recurse -Force -ErrorAction SilentlyContinue; New-Item $key | Out-Null
foreach ($k in 'Toured', 'Welcomed', 'Desktop', 'Lamp') { Set-ItemProperty $key $k '1' }
$app = Start-Process $exe -PassThru; Start-Sleep 8
CloseApp
# a small window in the corner, to come from
$form = "Add-Type -A System.Windows.Forms; (New-Object Windows.Forms.Form -Property @{ Text = 'Elsewhere'; StartPosition = 'Manual'; Left = 0; Top = 0; Width = 200; Height = 120; ControlBox = `$true }).ShowDialog()"
$other = Start-Process powershell -WindowStyle Hidden -ArgumentList '-Command', $form -PassThru
foreach ($i in 1..30) { Start-Sleep 1; $w = [W.U]::FindWindow($any, 'Elsewhere'); if ($w -ne $none) { break } }
[W.U]::ShowWindow($w, 5) | Out-Null # its hidden parent made it start hidden
& "$PSScriptRoot\clear.ps1"
function Elsewhere {
  $r = New-Object W.U+R; [W.U]::GetWindowRect($w, [ref]$r) | Out-Null
  Mouse (($r.L + $r.R_) / 2) ($r.B - 30)
  Need ([W.U]::GetForegroundWindow() -eq $w) 'another window is in front'
}
function Heard($what) { @(@(Get-Content dist\clicked.txt) -match $what).Count }
Shot 'click-before'
"Windows $([Environment]::OSVersion.Version)" | Out-Host

foreach ($i in 1..3) {
  $was = Saved Lamp; Elsewhere; ClickDesk 2480 750
  Need ((Saved Lamp) -ne $was) "coming from another window, the first click on the lamp switches it ($i)"
}
$was = Saved Lamp; ClickDesk 2480 750
Need ((Saved Lamp) -ne $was) 'so does the next click, with the desktop in front'
if (Heard '^session') {
  $was = Heard '^button'; Elsewhere; ClickDesk 1300 1000
  Need ((Heard '^button') -eq $was + 1) 'the first click on the record plays or pauses, once'
  $was = Heard '^button'; Elsewhere; ClickDesk 500 700
  Need ((Heard '^button') -eq $was + 1) 'the first click on the sleeve skips, once'
  $was = Heard '^seek 1[5-9]\d'; Elsewhere; ClickDesk 1412 1062
  Need ((Heard '^seek 1[5-9]\d') -eq $was + 1) "the first click on the needle's path jumps, once"
} else { '::warning::NOT CHECKED with music: this Windows shows no player to any app' | Out-Host }

# a window over the turntable keeps its clicks
[W.U]::MoveWindow($w, 0, 0, [Windows.Forms.Screen]::PrimaryScreen.Bounds.Width - 1, 700, $true) | Out-Null; Start-Sleep 1
$was = Saved Lamp; ClickDesk 2480 750
Need ((Saved Lamp) -eq $was) 'a click on a window in front of the lamp leaves it alone'
[W.U]::MoveWindow($w, 0, 0, 200, 120, $true) | Out-Null

# back from a maximised window with its own button, which is no change of window to the system
[W.U]::PostMessage($w, 0x112, [IntPtr]0xF030, $none) | Out-Null; Start-Sleep 3
[W.U]::PostMessage($w, 0x112, [IntPtr]0xF120, $none) | Out-Null; Start-Sleep 3
$was = Saved Lamp; ClickDesk 2480 750
Need ((Saved Lamp) -ne $was) 'the first click after a maximised window became small again switches the lamp'

# and from a window that fills the whole screen, as a game does
$b = [Windows.Forms.Screen]::PrimaryScreen.Bounds
[W.U]::MoveWindow($w, -8, -8, $b.Width + 16, $b.Height + 16, $true) | Out-Null; [W.U]::ShowWindow($w, 6) | Out-Null; [W.U]::ShowWindow($w, 9) | Out-Null; Start-Sleep 2
Need ([W.U]::GetForegroundWindow() -eq $w) 'a window fills the screen'; Shot 'click-full'
[W.U]::ShowWindow($w, 6) | Out-Null; Start-Sleep 2
$was = Saved Lamp; ClickDesk 2480 750
Need ((Saved Lamp) -ne $was) 'the first click after it was put away switches the lamp'
[W.U]::ShowWindow($w, 9) | Out-Null; [W.U]::MoveWindow($w, 0, 0, 200, 120, $true) | Out-Null; Start-Sleep 1

# the app's window and the desktop's turntable at once: one click, one answer
Tell 0x111 5 0
$r = New-Object W.U+R; [W.U]::GetWindowRect((App), [ref]$r) | Out-Null
[W.U]::MoveWindow((App), 100, 0, $r.R_ - $r.L, $r.B - $r.T, $true) | Out-Null; Start-Sleep 1
ClickDesk 300 1640 # bare desk, beside the window
Need ([W.U]::GetForegroundWindow() -ne (App)) 'the desktop is in front'
foreach ($i in 1..2) {
  $was = Saved Lamp; ClickRoom 2480 750
  Need ((Saved Lamp) -ne $was) "a click on the lamp in Tonearm's window counts once ($i)"
}
Need ([W.U]::GetForegroundWindow() -eq (App)) 'the second one with the window in front'
Shot 'click-window'
CloseApp

# an icon on top of the lamp is still an icon
$icon = "$([Environment]::GetFolderPath('Desktop'))\On the lamp.txt"; Set-Content $icon 'x'; Start-Sleep 3
$host_ = [W.U]::FindWindow('Progman', $any); $view = [W.U]::FindWindowEx($host_, $none, 'SHELLDLL_DefView', $any); $h = $none
while ($view -eq $none -and ($h = [W.U]::FindWindowEx($none, $h, 'WorkerW', $any)) -ne $none) { $view = [W.U]::FindWindowEx($h, $none, 'SHELLDLL_DefView', $any) }
$list = [W.U]::FindWindowEx($view, $none, 'SysListView32', $any)
$n = [int][W.U]::SendMessage($list, 0x1004, $none, $none)
$b = [Windows.Forms.Screen]::PrimaryScreen.Bounds; $s = [Math]::Max($b.Width / 2880, $b.Height / 1800)
$x = [int](2480 * $s + ($b.Width - 2880 * $s) / 2); $y = [int](750 * $s + ($b.Height - 1800 * $s) / 2)
[W.U]::SetWindowLong($list, -16, ([W.U]::GetWindowLong($list, -16) -band -bnot 0x100)) | Out-Null # not in rows by itself
[W.U]::SendMessage($list, 0x100F, [IntPtr]($n - 1), [IntPtr]((($y - 20) -shl 16) -bor ($x - 24))) | Out-Null; Start-Sleep 2
Elsewhere; Shot 'click-icon-before'
$was = Saved Lamp; Mouse $x $y; Shot 'click-icon'
$picked = [int][W.U]::SendMessage($list, 0x1032, $none, $none)
"$n icons, $picked selected" | Out-Host
Need ($picked -eq 1) 'a click still selects the icon'
Need ((Saved Lamp) -eq $was) 'and leaves the lamp below it alone'
[W.U]::mouse_event(8, 0, 0, 0, [UIntPtr]::Zero); [W.U]::mouse_event(16, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep 3; Shot 'click-right'
[Windows.Forms.SendKeys]::SendWait('{ESC}'); Start-Sleep 1
Need ((Saved Lamp) -eq $was) 'so does a right-click'
Mouse $x $y
Need ((Saved Lamp) -eq $was) 'also with the desktop in front'
Remove-Item $icon
Tell 0x111 8 0
if (-not $app.WaitForExit(5000)) { throw 'Quit did not end the app' }

# a program that stands in for Explorer has its own window over the desktop, and that one gets the clicks
$shell = Start-Process target\x86_64-pc-windows-msvc\release\examples\other_shell.exe -PassThru -NoNewWindow; Start-Sleep 2
$app = Start-Process $exe -PassThru; Start-Sleep 8
CloseApp; Elsewhere
$theirs = [W.U]::FindWindow('Progman', $any); $folder = [W.U]::FindWindow('OtherShell', 'A folder')
Need ([W.U]::FindWindowEx($theirs, $none, 'TonearmRoom', $any) -ne $none) "the room is on the other shell's desktop"
$p = New-Object W.U+P; $p.X = $x; $p.Y = $y
Need ([W.U]::WindowFromPoint($p) -eq [W.U]::FindWindow('OtherShell', 'The desktop')) 'its own window lies over the lamp'
Shot 'click-other-shell'
foreach ($i in 1..2) {
  $was = Saved Lamp; Elsewhere; ClickDesk 2480 750
  Need ((Saved Lamp) -ne $was) "a click on the lamp switches it there too ($i)"
}
if (Heard '^session') {
  $was = Heard '^button'; Elsewhere; ClickDesk 1300 1000
  Need ((Heard '^button') -eq $was + 1) 'and a click on the record plays or pauses, once'
}
[W.U]::MoveWindow($folder, $x - 50, $y - 50, 100, 100, $true) | Out-Null; Start-Sleep 1
$was = Saved Lamp; ClickDesk 2480 750
Need ((Saved Lamp) -eq $was) 'one of its folders in front of the lamp keeps its clicks'
Tell 0x111 8 0
if (-not $app.WaitForExit(5000)) { throw 'Quit did not end the app' }
Stop-Process $player, $other, $shell -ErrorAction SilentlyContinue
