# Takes a build machine's own notices off the screen: first sign-in questions, the paging file and WSL notices, an open Start menu.
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
$k = 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\OOBE'
New-Item $k -Force | Out-Null; Set-ItemProperty $k DisablePrivacyExperience 1 -Type DWord
Get-Process | Where-Object { $_.ProcessName -match '^(WWAHost|CloudExperienceHostBroker|UserOOBEBroker|WebExperienceHostApp|SystemProperties.*|wsl)$' -or $_.MainWindowTitle -in 'System Properties', 'Performance Options' } |
  ForEach-Object { "closing $($_.ProcessName)" | Out-Host; Stop-Process $_ -Force -ErrorAction SilentlyContinue }
Start-Sleep 2
# not once Tonearm runs: Escape would leave its settings
if (-not (Get-Process Tonearm -ErrorAction SilentlyContinue)) { [Windows.Forms.SendKeys]::SendWait('{ESC}'); Start-Sleep 1 }
