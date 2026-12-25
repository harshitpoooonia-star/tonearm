# Takes a build machine's own notices off the screen: first sign-in questions, the paging file and WSL notices, an open Start menu.
if (-not $env:CI) { throw 'only for build machines, it changes system settings' }
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
$k = 'HKLM:\SOFTWARE\Policies\Microsoft\Windows\OOBE'
New-Item $k -Force | Out-Null; Set-ItemProperty $k DisablePrivacyExperience 1 -Type DWord
# something here starts wsl.exe every half minute, and its window counts as compositor time; systray.exe ends at once, without one
Get-CimInstance Win32_Process -Filter "Name = 'wsl.exe'" | ForEach-Object { "wsl.exe is started by $((Get-Process -Id $_.ParentProcessId -ErrorAction SilentlyContinue).ProcessName): $($_.CommandLine)" | Out-Host }
$k = 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options\wsl.exe'
New-Item $k -Force | Out-Null; Set-ItemProperty $k Debugger "$env:windir\System32\systray.exe"
Get-Process | Where-Object { $_.ProcessName -match '^(WWAHost|CloudExperienceHostBroker|UserOOBEBroker|WebExperienceHostApp|SystemProperties.*|wsl)$' -or $_.MainWindowTitle -in 'System Properties', 'Performance Options' } |
  ForEach-Object { "closing $($_.ProcessName)" | Out-Host; Stop-Process $_ -Force -ErrorAction SilentlyContinue }
Start-Sleep 2
# not once Tonearm runs: Escape would leave its settings
if (-not (Get-Process Tonearm -ErrorAction SilentlyContinue)) { [Windows.Forms.SendKeys]::SendWait('{ESC}'); Start-Sleep 1 }
