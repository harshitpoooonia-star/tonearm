# Puts dist\Tonearm.exe into dist\Tonearm-Store.msix, the package for the Microsoft Store, which signs it.
# The three names have to be those Partner Center shows under Product identity. The ones here are only good for tests.
param($name = 'Tonearm.Test', $publisher = 'CN=Tonearm Test', $shown = 'Tonearm', $title = 'Tonearm')
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
$kit = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\10.*\x64\makeappx.exe" | Sort-Object { [version]$_.Directory.Parent.Name } | Select-Object -Last 1 -ExpandProperty DirectoryName
if (-not $kit) { throw 'needs the Windows SDK' }
function Run($tool) { & "$kit\$tool.exe" @args | Out-Host; if ($LASTEXITCODE) { throw "$tool failed" } }

# The Store wants a first number above 0 and keeps the fourth for itself: 0.5.0 is 1.5.0.0 there, 1.0.0 will be 2.0.0.0.
$v = [version](Select-String -Path Cargo.toml -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
$version = "$($v.Major + 1).$($v.Minor).$($v.Build).0"

$box = "$PWD\dist\store"
Remove-Item $box -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory "$box\Assets" | Out-Null
Copy-Item dist\Tonearm.exe $box
$xml = Get-Content packaging\store.xml -Raw
foreach ($p in @('NAME', $name), @('PUBLISHER', $publisher), @('SHOWN', $shown), @('TITLE', $title), @('VERSION', $version)) { $xml = $xml.Replace("@$($p[0])@", [Security.SecurityElement]::Escape($p[1])) }
[IO.File]::WriteAllText("$box\AppxManifest.xml", $xml)

$icon = New-Object Drawing.Bitmap "$PWD\packaging\icon.png"
function Logo($file, $size) {
  $i = New-Object Drawing.Bitmap $size, $size; $g = [Drawing.Graphics]::FromImage($i)
  $g.InterpolationMode = 'HighQualityBicubic'; $g.PixelOffsetMode = 'HighQuality'; $g.CompositingQuality = 'HighQuality'
  $g.DrawImage($icon, 0, 0, $size, $size); $g.Dispose()
  $i.Save("$box\Assets\$file.png", [Drawing.Imaging.ImageFormat]::Png); $i.Dispose()
}
foreach ($s in 100, 125, 150, 200, 400) {
  Logo "StoreLogo.scale-$s" ([int](50 * $s / 100)); Logo "Square44x44Logo.scale-$s" ([int](44 * $s / 100))
  if ($s -lt 400) { Logo "Square150x150Logo.scale-$s" ([int](150 * $s / 100)) } # at 400 the file is over the 200 KB that are allowed
}
# unplated, or the taskbar would put the icon on a coloured square
foreach ($s in 16, 20, 24, 30, 32, 36, 40, 48, 60, 64, 72, 80, 96, 256) { foreach ($k in '', '_altform-unplated', '_altform-lightunplated') { Logo "Square44x44Logo.targetsize-$s$k" $s } }
$icon.Dispose()

Run makepri createconfig /cf dist\priconfig.xml /dq en-US /pv 10.0.0 /o
(Get-Content dist\priconfig.xml -Raw) -replace '(?s)<packaging>.*?</packaging>', '' | Set-Content dist\priconfig.xml # one package for every scale
Run makepri new /pr $box /cf dist\priconfig.xml /mn "$box\AppxManifest.xml" /of "$box\resources.pri" /o
Run makeappx pack /d $box /p dist\Tonearm-Store.msix /o
Remove-Item $box -Recurse -Force
"$title $version as $name by $publisher" | Out-Host
