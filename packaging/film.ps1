# A music video on the sleeve, in the real app with YouTube's real player. The browser's extension is played by this
# script: it says what a tab would say. YouTube may refuse to play for a build machine; that its player lies on the sleeve, and the
# cover comes back, shows all the same.
. "$PSScriptRoot\desk.ps1"
& "$PSScriptRoot\clear.ps1"
(New-Object -ComObject Shell.Application).MinimizeAll()
Add-Type -AssemblyName System.Net.Http
$client = New-Object Net.Http.HttpClient; $client.Timeout = [TimeSpan]::FromSeconds(30)
function Say($path, $body, $from = 'chrome-extension://check') {
  $m = New-Object Net.Http.HttpRequestMessage 'Post', "http://127.0.0.1:47824/$path"
  $m.Headers.Add('Origin', $from); $m.Content = New-Object Net.Http.StringContent $body
  $client.SendAsync($m)
}
function Tab($playing, $position = 30, $id = '9bZkp7q19f0') {
  $now = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
  [int](Say 'tab' "check`n$id`n$playing`n$position`n$now`n1`n252`n1`nhttps://i.ytimg.com/vi/$id/hqdefault.jpg`nTest Pressing`nNobody`n").Result.StatusCode
}
# the top edge of the sleeve: the player is black there, the cover is not
function Dark { $c = Color 480 450; "sleeve $($c.R) $($c.G) $($c.B)" | Out-Host; $c.R + $c.G + $c.B -lt 60 }
function Until($what, $seconds = 20) { foreach ($i in 1..($seconds * 2)) { if (& $what) { return $true }; Start-Sleep -Milliseconds 500 }; $false }
function Engines { @(Get-CimInstance Win32_Process -Filter "Name = 'msedgewebview2.exe'" | Where-Object CommandLine -match 'Tonearm') }

Remove-Item $key -Recurse -Force -ErrorAction SilentlyContinue; New-Item $key | Out-Null; Set-ItemProperty $key Toured '1'
$player = Start-Process target\x86_64-pc-windows-msvc\release\examples\fake_player.exe -ArgumentList 'tests\covers\sun.png', '400' -PassThru -NoNewWindow -RedirectStandardOutput dist\film-player.txt -RedirectStandardError dist\film-player-errors.txt
Start-Sleep 4
$music = [bool]((Get-Content dist\film-player.txt) -match '^session')
Open-Tonearm
$deaf = $false; try { Tab 1 | Out-Null } catch { $deaf = $true }
Need $deaf 'nobody listens for a browser until the user wants it'
Press 17; Press 222; Start-Sleep 1
Need ((Saved Film) -eq '1') 'the switch is saved'
Need ([int](Say 'tab' "x`n" 'https://www.youtube.com').Result.StatusCode -eq 404) 'a web page is not heard'
Need ((Tab 0) -eq 200) 'the extension is'
Start-Sleep 1; Shot 'film-settings' (App)
Press 18; Start-Sleep 1
if ($music) {
  Need (-not (Dark)) 'a paused video leaves the cover'
  Tab 1 | Out-Null
  $there = Until { Dark }
  Start-Sleep 3; Shot 'film-window' (App)
  Need $there 'YouTube''s player is on the sleeve'
  $order = Say 'order' "check`n"
  ClickRoom 480 700; Start-Sleep 1
  Need ($order.IsCompleted -and $order.Result.Content.ReadAsStringAsync().Result -eq 'show') 'a click on it goes to the page in the browser'
  Need (-not ((Get-Content dist\film-player.txt) -match '^button')) 'and doesn''t skip the song'
  Say 'order' "check`n" | Out-Null # the tab goes on asking
  $n = @(Engines); "$($n.Count) processes of the browser engine, $([int](($n | Measure-Object WorkingSetSize -Sum).Sum / 1MB)) MB" | Tee-Object dist\film.txt | Out-Host
  Press 17; Start-Sleep 2; Shot 'film-under-settings' (App)
  Press 18
  # a build machine never gets to play, so the cover comes back after a while
  Tab 0 | Out-Null; Start-Sleep 1; Need (-not (Dark)) 'pausing brings the cover back'
  Tell 0x8006 6 1; CloseApp; (New-Object -ComObject Shell.Application).MinimizeAll(); Start-Sleep 2
  Say 'order' "check`n" | Out-Null
  Tab 1 60 'dQw4w9WgXcQ' | Out-Null; Start-Sleep 6; Shot 'film-desktop'
  Tab 0 | Out-Null
  Need (Until { (Engines).Count -eq 0 } 75) 'a minute later nothing of it is left'
} else { '::warning::NOT CHECKED: this machine has no media controls' }
Tell 0x8006 22 0
$deaf = $false; try { Tab 1 | Out-Null } catch { $deaf = $true }
Need $deaf 'switched off, nobody listens'
Tell 0x8006 22 1; Tell 0x111 5 0; Press 17; Press 14; Start-Sleep 4
Need (Test-Path "$env:LOCALAPPDATA\Tonearm\Tonearm for YouTube\manifest.json") 'the extension is there for the browser to take'
Shot 'film-extension'
Quit-Tonearm; $player | Stop-Process -ErrorAction SilentlyContinue
if (Select-String -Quiet -Path "$env:LOCALAPPDATA\Tonearm\log.txt" -Pattern 'CRASH') { throw 'the log has a crash' }
Get-Content "$env:LOCALAPPDATA\Tonearm\log.txt" -Tail 15 | Out-Host
