# What people ask Windows for: less transparency, high contrast, no animations, the keyboard, a screen reader.
. "$PSScriptRoot\desk.ps1"
& "$PSScriptRoot\clear.ps1"
(New-Object -ComObject Shell.Application).MinimizeAll()
Add-Type -Name C -Namespace W -MemberDefinition @'
[StructLayout(LayoutKind.Sequential)] public struct H { public int Size, Flags; public IntPtr Scheme; }
[DllImport("user32.dll", SetLastError = true)] public static extern bool SystemParametersInfoW(uint a, uint b, ref H c, uint f);
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr SendMessageTimeoutW(IntPtr h, uint m, IntPtr w, string l, uint f, uint t, out IntPtr r);
'@
function Contrast($on) {
  $h = New-Object W.C+H; $h.Size = [Runtime.InteropServices.Marshal]::SizeOf($h); $h.Flags = [int]$on
  [W.C]::SystemParametersInfoW(0x43, $h.Size, [ref]$h, 3) | Out-Null; Start-Sleep 6
}
function Transparency($on) {
  Set-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize' EnableTransparency ([int]$on)
  $r = $none; [W.C]::SendMessageTimeoutW([IntPtr]0xffff, 0x1A, $none, 'ImmersiveColorSet', 2, 3000, [ref]$r) | Out-Null; Start-Sleep 2
}
Remove-Item $key -Recurse -Force -ErrorAction SilentlyContinue; New-Item $key | Out-Null; Set-ItemProperty $key Toured '1'
Open-Tonearm
Press 21; Start-Sleep 1
$glass = Color 2600 1500
Transparency $false; Shot 'wish-solid' (App); $solid = Color 2600 1500
Need ("$($solid.R) $($solid.G) $($solid.B)" -eq '42 36 29') "without transparency the panel is one colour (glass $($glass.Name), now $($solid.Name))"
Transparency $true
Contrast $true; Shot 'wish-contrast' (App); Press 17; Start-Sleep 1; Shot 'wish-contrast-settings' (App); Press 18
Contrast $false; Start-Sleep 2

# only the keyboard: Tab goes through every control, Space presses, Esc goes back
[Windows.Forms.SendKeys]::SendWait('{TAB}'); Start-Sleep 1; Shot 'wish-tab' (App)
Press 21; [Windows.Forms.SendKeys]::SendWait('{ESC}'); Start-Sleep 1
Need (-not (Has 1000)) 'Esc closes the page'

# what a screen reader finds
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
Press 17; Start-Sleep 1
$all = [Windows.Automation.AutomationElement]::FromHandle((App)).FindAll('Descendants', [Windows.Automation.Condition]::TrueCondition)
$said = $all | ForEach-Object { "$($_.Current.ControlType.ProgrammaticName -replace 'ControlType.'): $($_.Current.Name)" }
$said | Out-File dist\screen-reader.txt; $said | Out-Host
$dumb = @($all | Where-Object { $_.Current.IsKeyboardFocusable -and -not $_.Current.Name })
Need ($dumb.Count -eq 0) "everything that takes the keyboard has a name ($($dumb.Count) without)"
Need (@($said -match 'Lamp').Count -ge 1) 'the lamp switch is there by its name'
Quit-Tonearm
if (Select-String -Quiet -Path "$env:LOCALAPPDATA\Tonearm\log.txt" -Pattern 'CRASH') { throw 'the log has a crash' }
