# Runs the real app on a real Windows desktop with a fake player. Fails when it is over budget.
$ErrorActionPreference = 'Stop'
if (-not (Get-Process explorer -ErrorAction SilentlyContinue)) { Start-Process explorer; Start-Sleep 8 }
(New-Object -ComObject Shell.Application).MinimizeAll()
function Shot($name) {
  Add-Type -AssemblyName System.Windows.Forms, System.Drawing
  $b = [Windows.Forms.SystemInformation]::VirtualScreen
  $i = New-Object Drawing.Bitmap $b.Width, $b.Height
  [Drawing.Graphics]::FromImage($i).CopyFromScreen($b.Location, [Drawing.Point]::Empty, $b.Size)
  $i.Save("$PWD\dist\$name.png")
}
function Cpu($p) { $p.Refresh(); $p.TotalProcessorTime.TotalSeconds }
$dwm = Get-Process dwm | Select-Object -First 1
$d0 = Cpu $dwm; Start-Sleep 20; $idle = (Cpu $dwm) - $d0
$player = Start-Process target\release\examples\fake_player.exe -ArgumentList 'tests\covers\sun.png', '120' -PassThru -WindowStyle Hidden
$app = Start-Process target\release\tonearm.exe -PassThru
Start-Sleep 10
if ($app.HasExited) { throw "app exited with $($app.ExitCode)" }
Shot 'playing'
$a = Cpu $app; $d = Cpu $dwm; Start-Sleep 30
$cores = [Environment]::ProcessorCount
$cpu = ((Cpu $app) - $a) / 30 / $cores * 100
$sys = (((Cpu $dwm) - $d) / 30 - $idle / 20) / $cores * 100
$mb = $app.PrivateMemorySize64 / 1MB
Stop-Process $player; Start-Sleep 6
$a = Cpu $app; Start-Sleep 20; $rest = (Cpu $app) - $a
Shot 'stopped'
Add-Type -Name U -Namespace W -MemberDefinition '[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindow(string c, string t); [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);'
[W.U]::PostMessage([W.U]::FindWindow('Tonearm', 'Tonearm'), 0x111, [IntPtr]5, [IntPtr]0) | Out-Null
Start-Sleep 3; Shot 'settings'
if ([W.U]::FindWindow('TonearmSettings', 'Tonearm Settings') -eq [IntPtr]::Zero) { throw 'the settings window did not open' }
Stop-Process $app
"app CPU {0:n3}%  compositor +{1:n3}%  private memory {2:n1} MB  CPU while stopped {3:n3}s" -f $cpu, $sys, $mb, $rest | Tee-Object dist\budget.txt
if ($cpu -gt 0.1 -or $sys -gt 1 -or $mb -gt 60 -or $rest -gt 0.02) { throw 'over budget' }
