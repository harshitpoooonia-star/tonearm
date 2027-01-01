# Microsoft's own tests for a Store package, the ones it runs again after a submission.
$kit = "${env:ProgramFiles(x86)}\Windows Kits\10\App Certification Kit\appcert.exe"
& $kit reset | Out-Null
& $kit test -appxpackagepath "$PWD\dist\Tonearm-Store.msix" -reportoutputpath "$PWD\dist\certification.xml" | Out-Null
[xml]$r = Get-Content dist\certification.xml -ErrorAction Stop
$r.SelectNodes('//TEST') | ForEach-Object { "$($_.RESULT.InnerText) | $($_.NAME) | $(($_.MESSAGES.MESSAGE.TEXT) -join ' / ')" }
# "Blocked executables" fails without counting: it takes letters in the compressed pictures for names like cmd and reg
"overall: $($r.REPORT.OVERALL_RESULT)"
if ($r.REPORT.OVERALL_RESULT -ne 'PASS') { throw 'the Store would turn this package down' }
