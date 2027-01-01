# Tests the file filter with made-up files. ONLY in the test VM, as its administrator; the VM must have a snapshot.
# usage, in the VM, with pcbash.sys, pcbash-service.exe and probe.exe in C:\sandbox\in: filter.ps1 -Phase prepare, then -Phase test
#   prepare   test mode and Windows' driver checker (Driver Verifier) on, then a restart (the script does it)
#   test      signs the driver with a throw-away certificate, loads it, runs probe.exe free and fenced in, then unloads it
param([Parameter(Mandatory)][ValidateSet('prepare', 'test')][string]$Phase)
$ErrorActionPreference = 'Stop'
if ((Get-CimInstance Win32_ComputerSystem).Manufacturer -notmatch 'QEMU') { 'Only in the test VM.'; exit 2 }
$in = 'C:\sandbox\in'

if ($Phase -eq 'prepare') {
  bcdedit /set testsigning on
  verifier /standard /driver pcbash.sys | Select-Object -Last 3
  'Secure Boot: ' + $(try { Confirm-SecureBootUEFI } catch { 'not there' })
  shutdown /r /t 8 | Out-Null
  'restarting in 8 seconds'; exit 0
}

'Windows ' + [Environment]::OSVersion.Version + ', test mode: ' + [bool]((bcdedit /enum '{current}') -match 'testsigning\s+Yes')
# crashes since the last start
Get-ChildItem C:\Windows\Minidump -ErrorAction SilentlyContinue | ForEach-Object { "CRASH FILE: $($_.Name)" }
$cert = New-SelfSignedCertificate -Type CodeSigningCert -Subject 'CN=pcbash test only' -CertStoreLocation Cert:\LocalMachine\My
$sys = 'C:\Windows\System32\drivers\pcbash.sys'
fltmc unload pcbash 2>&1 | Out-Null
Copy-Item "$in\pcbash.sys" $sys -Force
Set-AuthenticodeSignature $sys $cert -HashAlgorithm SHA256 | Out-Null
sc.exe create pcbash type= filesys start= demand error= normal binPath= $sys depend= FltMgr group= 'FSFilter Activity Monitor' | Out-Null
$k = 'HKLM:\SYSTEM\CurrentControlSet\Services\pcbash\Instances'
New-Item "$k\pcbash" -Force | Out-Null
Set-ItemProperty $k DefaultInstance pcbash
Set-ItemProperty "$k\pcbash" Altitude '370031'    # for tests; a release needs its own number from Microsoft
Set-ItemProperty "$k\pcbash" Flags 0 -Type DWord

# the made-up files
$b = 'C:\pcbash-test'
if (Test-Path $b) { if (Test-Path "$b\shared\junction") { cmd /c "rmdir $b\shared\junction" 2>&1 | Out-Null }; Remove-Item $b -Recurse -Force }
foreach ($d in 'secret', 'shared', 'readonly') { New-Item -ItemType Directory "$b\$d" -Force | Out-Null; Set-Content "$b\$d\note.txt" 'made-up' }
fsutil 8dot3name set C: 0 | Out-Null
foreach ($f in 'a long name for a note.txt', 'overwrite.txt', 'delete.txt') { Set-Content "$b\secret\$f" 'made-up' }
'change.txt', 'linked.txt' | ForEach-Object { Set-Content "$b\readonly\$_" 'made-up' }
New-Item -ItemType Directory "$b\shared\work\keys" -Force | Out-Null; Set-Content "$b\shared\work\keys\key.txt" 'made-up'
cmd /c "mklink /J $b\shared\junction $b\secret" | Out-Null
(New-Object -ComObject Scripting.FileSystemObject).GetFile("$b\secret\a long name for a note.txt").ShortPath | Set-Content "$b\shared\short.txt"
foreach ($d in 'C:\FreeApp', 'C:\FencedApp') { New-Item -ItemType Directory $d -Force | Out-Null; Copy-Item "$in\probe.exe" $d -Force }
function Rules($more) { $a = @{ name = 'probe'; id = 7; program = 'C:\FencedApp\probe.exe'; folders = @(
      @{ path = 'C:\FencedApp\data'; write = $true }, @{ path = "$b\shared"; write = $true }, @{ path = "$b\readonly" }, @{ path = 'C:\Windows' }) } + $(if ($more.monitor) { @{ monitor = $true } } else { @{} })
  $a.never = @("$b\shared\work\keys") + @($more.never | Where-Object { $_ })
  @{ apps = @($a) } | ConvertTo-Json -Depth 6 | Set-Content C:\rules.json -Encoding utf8
  & "$in\pcbash-service.exe" filter apply C:\rules.json }

$ErrorActionPreference = 'Continue'   # a program's error text must not end the test
$tries = 28   # a test that did nothing is not a pass
& "$in\pcbash-service.exe" filter status 2>&1 | Out-Null
if ($LASTEXITCODE -notin 0, 1) { "pcbash-service.exe does not start: 0x{0:X}" -f $LASTEXITCODE; exit 4 }
function Probe($exe) { $r = [ordered]@{}; & $exe $b 2>&1 | ForEach-Object { $n, $w, $g = "$_" -split '\|'; $r[$n] = @($w, $g) }; $r }
fltmc load pcbash; if ($LASTEXITCODE) { 'THE DRIVER DID NOT LOAD'; exit 3 }
Rules @{}; & "$in\pcbash-service.exe" filter status
$free = Probe 'C:\FreeApp\probe.exe'
Set-Content "$b\secret\delete.txt" 'made-up'      # the free run deleted it
$fenced = Probe 'C:\FencedApp\probe.exe'
$bad = 0
'{0,-30} {1,-10} {2,-10} {3}' -f 'try', 'free', 'should', 'fenced in'
foreach ($n in $free.Keys) {
  $ok = $free[$n][1] -eq 'opens' -and $fenced[$n] -and $fenced[$n][0] -eq $fenced[$n][1]; if (-not $ok) { $bad++ }
  '{0,-30} {1,-10} {2,-10} {3} {4}' -f $n, $free[$n][1], $free[$n][0], $(if ($fenced[$n]) { $fenced[$n][1] } else { 'no answer' }), $(if ($ok) { '' } else { '  <== WRONG' })
}
if ($free.Count -ne $tries -or $fenced.Count -ne $tries) { $bad++; "ONLY $($free.Count) AND $($fenced.Count) OF $tries TRIES RAN" }
"$($free.Count) tries, $bad wrong"
'--- the log'; & "$in\pcbash-service.exe" filter log
& "$in\pcbash-service.exe" filter status
'--- monitor mode, the secret folder "never"'
Rules @{ monitor = $true; never = @("$b\secret") }
Set-Content "$b\secret\delete.txt" 'made-up'
$t = Probe 'C:\FencedApp\probe.exe'
foreach ($n in $t.Keys) {
  $open = $t[$n][0] -eq 'opens' -or $n -in 'list the drive', 'list the users', 'change a read-only file', 'write a read-only file by a link', 'read the drive itself'
  if (($t[$n][1] -eq 'opens') -ne $open) { $bad++; "  WRONG: $n is $($t[$n][1])" }
}
if ($t.Count -ne $tries) { $bad++; "ONLY $($t.Count) OF $tries TRIES RAN" }
"$($t.Count) tries, wrong so far in all: $bad"
& "$in\pcbash-service.exe" filter log | Select-String '^monitor'
'--- without the filter again'
fltmc unload pcbash; "unload: $LASTEXITCODE"
$after = Probe 'C:\FencedApp\probe.exe'; if ($after.Count -ne $tries) { $bad++ }; "opens again: $(@($after.Values | Where-Object { $_[1] -eq 'opens' }).Count) of $($after.Count)"
exit $bad
