# The network list of an installed setup, without the driver (it can't load in Windows Sandbox). The list must work, and everything must be gone after.
# usage, in the sandbox, with pcbash-setup.exe in C:\sandbox\in: list.ps1     Ends with the number of wrong answers.
if ($env:USERNAME -ne 'WDAGUtilityAccount') { 'Only inside Windows Sandbox.'; exit 2 }
$setup = 'C:\sandbox\in\pcbash-setup.exe'; $bad = 0; $tries = 0
function Check($what, $ok, $seen) { $script:tries++; if (-not $ok) { $script:bad++ }; '{0,-7} {1}   {2}' -f $(if ($ok) { 'ok' } else { 'WRONG' }), $what, $(("$seen" -replace '\s+', ' ').Trim()) }
function Ask($q) { $c = New-Object IO.Pipes.NamedPipeClientStream('.', 'pcbash', [IO.Pipes.PipeDirection]::InOut); $c.Connect(5000)
  $w = New-Object IO.StreamWriter($c, (New-Object Text.UTF8Encoding $false)); $w.Write(($q | ConvertTo-Json -Depth 8 -Compress) + "`n"); $w.Flush(); $r = (New-Object IO.StreamReader($c)).ReadLine(); $c.Dispose(); $r | ConvertFrom-Json }
function Net($exe, $url) { "$(& $exe -s -m 8 -o NUL -w '%{http_code}' $url)" }

'signature: ' + (Get-AuthenticodeSignature $setup).SignerCertificate.Subject
New-Item -ItemType Directory C:\NetApp -Force | Out-Null; Copy-Item C:\Windows\System32\curl.exe C:\NetApp\net.exe -Force
Check 'before: both addresses answer (control)' ((Net C:\NetApp\net.exe http://example.com) -match '^[1-5]' -and (Net C:\NetApp\net.exe http://1.1.1.1) -match '^[1-5]')
$p = Start-Process $setup 'install --quiet' -Wait -PassThru; Check 'setup installs' ($p.ExitCode -eq 0) "exit code $($p.ExitCode)"
$a = Ask @{ do = 'set-rules'; rules = @{ version = 1; apps = @(@{ name = 'NetTest'; program = 'C:\NetApp\net.exe'; network = @{ mode = 'allow-list'; allow = @('example.com') } }) } }
foreach ($i in 1..30) { Start-Sleep 1; $s = Ask @{ do = 'status' }; if ($s.network -eq 'loaded') { break } }
Check 'the list is in force, and files are said to be unprotected' ($a.ok -and $s.network -eq 'loaded' -and $s.filter -match 'not protected') "$($s.network) / $($s.filter)"
$r = Net C:\NetApp\net.exe http://example.com; Check 'the allowed name answers' ($r -match '^[1-5]') $r
$r = Net C:\NetApp\net.exe http://1.1.1.1; Check 'another address is refused' ($r -eq '000') $r
$r = Net C:\Windows\System32\curl.exe http://1.1.1.1; Check 'it stays open for a program that is not listed' ($r -match '^[1-5]') $r
Start-Sleep 3; $l = (Ask @{ do = 'log'; since = 0; max = 500 }).lines | Where-Object { $_.part -eq 'network' } | Select-Object -Last 1
Check 'the refusal is in the log' ($l.refused -and $l.address -eq '1.1.1.1') ($l | ConvertTo-Json -Compress)
$p = Start-Process $setup 'uninstall --quiet --remove-data' -Wait -PassThru; $r = Net C:\NetApp\net.exe http://1.1.1.1
Check 'removed: nothing is left, and the address answers again' ($p.ExitCode -eq 0 -and $r -match '^[1-5]' -and -not (Test-Path 'C:\Program Files\pcbash') -and -not (Test-Path C:\ProgramData\pcbash)) "$r"
$all = 8   # a check that did not run is not a pass
if ($tries -ne $all) { $bad++; "ONLY $tries OF $all CHECKS RAN" }
"$tries tries, $bad wrong"
exit $bad
