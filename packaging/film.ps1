# A music video on the sleeve, in the real app. This script plays the browser's extension and says what a tab would say; YouTube's
# player is packaging/youtube.mjs, since YouTube doesn't play for a build machine. What the real one answers here is in the log.
. "$PSScriptRoot\desk.ps1"
& "$PSScriptRoot\clear.ps1"
(New-Object -ComObject Shell.Application).MinimizeAll()
Add-Type -AssemblyName System.Net.Http
Add-Type -Name A -Namespace W -MemberDefinition '[DllImport("user32.dll", EntryPoint = "SystemParametersInfoW")] public static extern bool Get(uint a, uint b, ref int c, uint f); [DllImport("user32.dll", EntryPoint = "SystemParametersInfoW")] public static extern bool Set(uint a, uint b, IntPtr c, uint f);'
$client = New-Object Net.Http.HttpClient; $client.Timeout = [TimeSpan]::FromSeconds(30)
function Say($path, $body, $from = 'chrome-extension://check') {
  $m = New-Object Net.Http.HttpRequestMessage 'Post', "http://127.0.0.1:47824/$path"
  $m.Headers.Add('Origin', $from); $m.Content = New-Object Net.Http.StringContent $body
  $client.SendAsync($m)
}
# 0 when nobody listens: PowerShell reads a result that failed as nothing
function Tab($playing, $position = 1, $id = 'AAAAAAAAAAA') {
  $now = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
  [int](Say 'tab' "check`n$id`n$playing`n$position`n$now`n1`n252`n1`nhttps://i.ytimg.com/vi/$id/mqdefault.jpg`nTest Pressing`nNobody`n").Result.StatusCode
}
# the top edge of the sleeve: the player is black there, the cover is not
function Dark { $c = Color 480 450; "sleeve $($c.R) $($c.G) $($c.B)" | Out-Host; $c.R + $c.G + $c.B -lt 60 }
function Until($what, $seconds = 20) { foreach ($i in 1..($seconds * 2)) { if (& $what) { return $true }; Start-Sleep -Milliseconds 500 }; $false }
function Engines { @(Get-CimInstance Win32_Process -Filter "Name = 'msedgewebview2.exe'" | Where-Object CommandLine -match 'Tonearm') }

$log = "$env:LOCALAPPDATA\Tonearm\log.txt"; $hosts = "$env:windir\System32\drivers\etc\hosts"; $own = Get-Content $hosts -Raw
$moves = 0; [W.A]::Get(0x1042, 0, [ref]$moves, 0) | Out-Null; "animations are $(if ($moves) { 'on' } else { 'off' }) here" | Out-Host
try {
  [W.A]::Set(0x1043, 0, [IntPtr]1, 0) | Out-Null
  $cert = New-SelfSignedCertificate -DnsName www.youtube.com -CertStoreLocation Cert:\LocalMachine\My
  Export-PfxCertificate -Cert $cert -FilePath dist\tube.pfx -Password (ConvertTo-SecureString tube -AsPlainText -Force) | Out-Null
  Export-Certificate -Cert $cert -FilePath dist\tube.cer | Out-Null; Import-Certificate -FilePath dist\tube.cer -CertStoreLocation Cert:\LocalMachine\Root | Out-Null
  Set-Content $hosts "$own`n127.0.0.1 www.youtube.com`n"
  $tube = Start-Process node -ArgumentList 'packaging\youtube.mjs', 'dist\tube.pfx' -PassThru -NoNewWindow -RedirectStandardOutput dist\film-tube.txt -RedirectStandardError dist\film-tube-errors.txt
  Remove-Item $key -Recurse -Force -ErrorAction SilentlyContinue; New-Item $key | Out-Null; Set-ItemProperty $key Toured '1'
  $player = Start-Process target\x86_64-pc-windows-msvc\release\examples\fake_player.exe -ArgumentList 'tests\covers\sun.png', '400' -PassThru -NoNewWindow -RedirectStandardOutput dist\film-player.txt -RedirectStandardError dist\film-player-errors.txt
  Start-Sleep 4
  $music = [bool]((Get-Content dist\film-player.txt) -match '^session')
  Open-Tonearm
  Need ((Tab 1) -eq 0) 'nobody listens for a browser until the user wants it'
  Press 17; Press 222; Start-Sleep 1
  Need ((Saved Film) -eq '1') 'the switch is saved'
  Need ([int](Say 'tab' "x`n" 'https://www.youtube.com').Result.StatusCode -eq 404) 'a web page is not heard'
  Need ((Tab 0) -eq 200) 'the extension is'
  Start-Sleep 1; Shot 'film-settings' (App)
  Press 18; Start-Sleep 1
  if ($music) {
    Need (-not (Dark)) 'a paused video leaves the cover'
    Tab 1 1 'blocked0000' | Out-Null; Start-Sleep 8
    Need (-not (Dark) -and (Select-String -Quiet $log -Pattern "won't play this video here: 150")) 'so does one that its owner keeps on YouTube'
    Tab 1 | Out-Null
    $there = Until { Dark }
    Start-Sleep 2; Shot 'film-window' (App)
    Need $there 'the player is on the sleeve'
    $order = Say 'order' "check`n"
    ClickRoom 480 700; Start-Sleep 1
    Need ($order.IsCompleted -and $order.Result.Content.ReadAsStringAsync().Result -eq 'show') 'a click on it goes to the page in the browser'
    Need (-not ((Get-Content dist\film-player.txt) -match '^button')) 'and does not skip the song'
    Say 'order' "check`n" | Out-Null # the tab goes on asking
    $all = { @(Engines) + @(Get-Process -Id $app.Id) | ForEach-Object { Get-Process -Id ($_.ProcessId ?? $_.Id) -ErrorAction SilentlyContinue } }
    $c0 = (& $all | Measure-Object CPU -Sum).Sum; Start-Sleep 10; $p = & $all
    "$(@($p).Count) processes with the app's own, $([int](($p | Measure-Object PrivateMemorySize64 -Sum).Sum / 1MB)) MB, $([Math]::Round((($p | Measure-Object CPU -Sum).Sum - $c0) * 10 / [Environment]::ProcessorCount, 2))% CPU while a video plays" | Tee-Object dist\film.txt | Out-Host
    Press 17; Start-Sleep 2; Shot 'film-under-settings' (App)
    Press 18; Start-Sleep 2; Tab 0 | Out-Null; Start-Sleep 1; Need (-not (Dark)) 'pausing brings the cover back'
    Tell 0x8006 6 1; CloseApp; (New-Object -ComObject Shell.Application).MinimizeAll(); Start-Sleep 2
    Say 'order' "check`n" | Out-Null
    Tab 1 | Out-Null; Start-Sleep 4; Shot 'film-desktop'
    Tab 0 | Out-Null
    Need (Until { (Engines).Count -eq 0 } 75) 'a minute later nothing of it is left'
    Set-Content $hosts $own; ipconfig /flushdns | Out-Null # and now the real one
    Tab 1 30 '9bZkp7q19f0' | Out-Null; Start-Sleep 6; Shot 'film-real'; Start-Sleep 12; Tab 0 | Out-Null
    Get-Content $log -Tail 3 | Out-Host
  } else { '::warning::NOT CHECKED: this machine has no media controls' | Out-Host }
  Tell 0x8006 22 0
  Need ((Tab 1) -eq 0) 'switched off, nobody listens'
  Tell 0x8006 22 1; Tell 0x111 5 0; Press 17; Press 14; Start-Sleep 4
  Need (Test-Path "$env:LOCALAPPDATA\Tonearm\Tonearm for YouTube\manifest.json") 'the extension is there for the browser to take'
  Shot 'film-extension'
  Quit-Tonearm
  if (Select-String -Quiet -Path $log -Pattern 'CRASH') { throw 'the log has a crash' }
} finally {
  # nothing of this may be in the way of the next checks
  Set-Content $hosts $own; [W.A]::Set(0x1043, 0, [IntPtr]$moves, 0) | Out-Null
  $tube, $player, $app | Stop-Process -Force -ErrorAction SilentlyContinue
  (New-Object -ComObject Shell.Application).Windows() | ForEach-Object { $_.Quit() }; Stop-Process -Name msedge, chrome, firefox -Force -ErrorAction SilentlyContinue
  Get-Content dist\film-tube.txt, dist\film-tube-errors.txt | Select-Object -First 12 | Out-Host
}
