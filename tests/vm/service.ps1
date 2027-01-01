# The installed service with the real driver. ONLY in the test VM, as its administrator, in a signed-in session; take a snapshot first.
# usage: first filter.ps1 -Phase prepare (test mode), then, with pcbash-setup.exe, pcbash.sys and probe.exe in C:\sandbox\in, service.ps1
# The driver in the setup is not signed, so Windows refuses it also in test mode. This script signs pcbash.sys with a throw-away certificate
# and installs it by hand, as filter.ps1 does; the service has to find and load it by itself.
# Or build the setup with a signed driver (installer\build.ps1 -Driver signed.sys) and use -InSetup: then the setup must install it.
param([switch]$InSetup)
if ((Get-CimInstance Win32_ComputerSystem).Manufacturer -notmatch 'QEMU') { 'Only in the test VM.'; exit 2 }
$ErrorActionPreference = 'Continue'; $bad = 0; $tries = 0
$in = 'C:\sandbox\in'; $dir = 'C:\Program Files\pcbash'; $b = 'C:\pcbash-test'; $sys = 'C:\Windows\System32\drivers\pcbash.sys'
function Check($what, $ok, $seen) { $script:tries++; if (-not $ok) { $script:bad++ }; '{0,-7} {1}   {2}' -f $(if ($ok) { 'ok' } else { 'WRONG' }), $what, $(("$seen" -replace '\s+', ' ').Trim()) }
function Run($exe, $line) { $p = New-Object Diagnostics.Process; $i = $p.StartInfo; $i.FileName = $exe; $i.Arguments = $line; $i.UseShellExecute = $false; $i.RedirectStandardInput = $i.RedirectStandardOutput = $i.RedirectStandardError = $true
  [void]$p.Start(); $p.StandardInput.Close(); $e = $p.StandardError.ReadToEndAsync(); $o = $p.StandardOutput.ReadToEnd(); $p.WaitForExit(); [pscustomobject]@{ Code = $p.ExitCode; Out = $o; Err = $e.Result } }
function Ask($q) { $c = New-Object IO.Pipes.NamedPipeClientStream('.', 'pcbash', [IO.Pipes.PipeDirection]::InOut); $c.Connect(5000)
  $w = New-Object IO.StreamWriter($c, (New-Object Text.UTF8Encoding $false)); $w.Write(($q | ConvertTo-Json -Depth 8 -Compress) + "`n"); $w.Flush(); $r = (New-Object IO.StreamReader($c)).ReadLine(); $c.Dispose(); $r | ConvertFrom-Json }

fltmc unload pcbash 2>&1 | Out-Null; sc.exe delete pcbash | Out-Null; Remove-Item $sys -ErrorAction SilentlyContinue   # what filter.ps1 left
$r = Run "$in\pcbash-setup.exe" 'install --quiet'; Check 'setup installs' ($r.Code -eq 0) "$($r.Out) $($r.Err)"
if (-not $InSetup) {
  Stop-Service pcbash-service
  $cert = New-SelfSignedCertificate -Type CodeSigningCert -Subject 'CN=pcbash test only' -CertStoreLocation Cert:\LocalMachine\My
  Copy-Item "$in\pcbash.sys" $sys -Force; Set-AuthenticodeSignature $sys $cert -HashAlgorithm SHA256 | Out-Null
  sc.exe create pcbash type= filesys start= demand error= normal binPath= $sys depend= FltMgr group= 'FSFilter Activity Monitor' | Out-Null
  $k = 'HKLM:\SYSTEM\CurrentControlSet\Services\pcbash\Instances'; New-Item "$k\pcbash" -Force | Out-Null
  Set-ItemProperty $k DefaultInstance pcbash; Set-ItemProperty "$k\pcbash" Altitude '370031'; Set-ItemProperty "$k\pcbash" Flags 0 -Type DWord
  Start-Service pcbash-service; Start-Sleep 3 }
$s = Ask @{ do = 'status' }; Check 'the service loads the filter' ($s.filter -eq 'loaded') ($s | ConvertTo-Json -Compress)
if ($s.filter -ne 'loaded') { 'NO FILTER, NOTHING MORE TO TEST'; exit 3 }

# made-up files, and a program that tries to read and write them: powershell, copied so that it is not "Windows' own"
foreach ($d in 'secret', 'shared', 'tool') { New-Item -ItemType Directory "$b\$d" -Force | Out-Null; Set-Content "$b\$d\note.txt" 'made-up' }
New-Item -ItemType Directory C:\FencedApp -Force | Out-Null; Copy-Item C:\Windows\System32\cmd.exe C:\FencedApp\app.exe -Force; Copy-Item C:\Windows\System32\cmd.exe "$b\tool\tool.exe" -Force
# writes each answer into a file that it may write; the script reads it from outside
$try = "(type $b\secret\note.txt && echo SECRET-OPENS) > $b\shared\1.txt 2>&1 & (type $b\shared\note.txt && echo SHARED-OPENS) > $b\shared\2.txt 2>&1"
$a = Ask @{ do = 'set-rules'; rules = @{ version = 1; apps = @(@{ name = 'Test'; program = 'C:\FencedApp\app.exe'; folders = @(@{ path = "$b\shared"; write = $true }) }) } }
Check 'the rules are taken' $a.ok ($a | ConvertTo-Json -Compress -Depth 8); $id = $a.rules.apps[0].id

'--- an app from the list, started as usual'
Remove-Item "$b\shared\?.txt" -ErrorAction SilentlyContinue; & C:\FencedApp\app.exe /c $try; $one = Get-Content "$b\shared\1.txt" -Raw; $two = Get-Content "$b\shared\2.txt" -Raw
Check 'the secret file is closed' ($one -and $one -notmatch 'SECRET-OPENS') $one
Check 'the shared file opens (control)' ($two -match 'SHARED-OPENS') $two
Start-Sleep 3; $l = (Ask @{ do = 'log'; since = 0; max = 5000 }).lines | Where-Object { $_.part -eq 'file' -and $_.path -match 'secret' } | Select-Object -Last 1
Check 'the log has it, with C:\ and the app''s name' ($l.path -like "$b\secret*" -and $l.name -eq 'Test' -and $l.refused) ($l | ConvertTo-Json -Compress)

'--- run, as an app of the list'
Remove-Item "$b\shared\?.txt"; $r = Ask @{ do = 'run'; program = 'C:\Windows\System32\cmd.exe'; args = @('/c', "type $b\secret\note.txt > $b\shared\1.txt & type $b\shared\note.txt > $b\shared\2.txt"); app = $id }; Start-Sleep 3
Check 'it runs, with the app''s folders only' ($r.ok -and -not (Get-Content "$b\shared\1.txt" -Raw) -and (Get-Content "$b\shared\2.txt" -Raw) -match 'made-up') ($r | ConvertTo-Json -Compress)

'--- run in sandbox, without an app'
$r = Run "$dir\pcbash-sandbox.exe" "--quiet `"$b\tool\tool.exe`" /k `"type note.txt & type $b\secret\note.txt & echo x > $b\tool\new.txt`""; Start-Sleep 3
Check 'it starts' ($r.Code -eq 0 -and (Get-Process tool -ErrorAction SilentlyContinue)) "$($r.Out) $($r.Err)"
Check 'it can''t write beside itself' (-not (Test-Path "$b\tool\new.txt"))
# a busy PC needs longer than three seconds for it: wait for the refusal itself, and say how long it took
$w = [Diagnostics.Stopwatch]::StartNew()
do { $f = (Ask @{ do = 'log'; since = 0; max = 5000 }).lines | Where-Object { $_.name -like 'tool.exe*' }; if ($f.path -like "$b\secret*") { break }; Start-Sleep -Milliseconds 300 } while ($w.Elapsed.TotalSeconds -lt 25)
"its refusal was in the log $([Math]::Round($w.Elapsed.TotalSeconds, 1)) s after the first look"
Check 'the secret was refused, its own folder was not' (($f.path -like "$b\secret*") -and -not ($f | Where-Object { $_.path -eq "$b\tool\note.txt" })) ($f | ForEach-Object { "$($_.what) $($_.path)" })
Check 'the program itself is otherwise free: no rule stays for it' ((cmd /c "`"$b\tool\tool.exe`" /c type $b\secret\note.txt") -match 'made-up')
Get-Process tool -ErrorAction SilentlyContinue | Stop-Process -Force
Start-Sleep 8; $f = (Ask @{ do = 'log'; since = 0; max = 5000 }).lines | Where-Object { $_.part -eq 'run' -and $_.name -like 'tool.exe*' }
Check 'the log has its start and its end' (($f.what -join ' ') -eq 'started ended') ($f | ConvertTo-Json -Compress)

'--- from inside: the pipe is closed, the pcbash command works'
# PowerShell can't be used for the question: fenced in without a temporary folder it runs in its limited mode
$ask = "`"$dir\pcbash-service.exe`" status"; Check 'asked from outside, the service answers (control)' ((Run "$dir\pcbash-service.exe" 'status').Out -match '"filter": "loaded"')
$r = Run 'C:\FencedApp\app.exe' "/c `"$ask`""; Check 'an app in the sandbox may not talk to the service' ("$($r.Out) $($r.Err)" -match 'may not talk') "$($r.Out) $($r.Err)"
$r = Run 'C:\FencedApp\app.exe' "/c `"`"$dir\pcbash.exe`" read $b\secret\note.txt`""; Check 'its agent reads a project file through pcbash' ($r.Out -match 'made-up') "$($r.Out) $($r.Err)"
Check 'that is in the log, with the app''s name' ((Ask @{ do = 'log'; since = 0; max = 5000 }).lines | Where-Object { $_.part -eq 'command' -and $_.name -eq 'Test' -and $_.path -eq "$b\secret\note.txt" })

# the program that started it has ended, so only the filter still knows that it is fenced in
Remove-Item "$b\shared\?.txt" -ErrorAction SilentlyContinue; Set-Content "$b\shared\late.cmd" "@ping -n 5 127.0.0.1 >nul`r`n@$ask"
& C:\FencedApp\app.exe /c "start /b C:\Windows\System32\cmd.exe /c $b\shared\late.cmd > $b\shared\3.txt 2>&1"
$left = Get-Process app -ErrorAction SilentlyContinue; Start-Sleep 9; $three = Get-Content "$b\shared\3.txt" -Raw
Check 'also not when its parent has ended' (-not $left -and $three -match 'may not talk') "$three $left"

'--- the network list'
New-Item -ItemType Directory C:\NetApp -Force | Out-Null; Copy-Item C:\Windows\System32\curl.exe C:\NetApp\net.exe -Force
function Net($exe, $url) { $r = Run $exe "-s -S -m 8 -o NUL -w %{http_code} $url"; "$($r.Out) $($r.Err)".Trim() }
Check 'before: both addresses answer (control)' ((Net C:\NetApp\net.exe http://example.com) -match '^[1-5]\d\d' -and (Net C:\NetApp\net.exe http://1.1.1.1) -match '^[1-5]\d\d')
$now = (Ask @{ do = 'rules' }).rules; $now.apps = @($now.apps) + @{ name = 'NetTest'; program = 'C:\NetApp\net.exe'; network = @{ mode = 'allow-list'; allow = @('example.com') } }
$a = Ask @{ do = 'set-rules'; rules = $now }; function Loaded { foreach ($i in 1..30) { $n = (Ask @{ do = 'status' }).network; if ($n -eq 'loaded') { break }; Start-Sleep 1 }; $n }
$n = Loaded; Check 'the network list is in force' ($a.ok -and $n -eq 'loaded') "$n $($a.error)"
$r1 = Net C:\NetApp\net.exe http://example.com; Check 'the allowed name answers' ($r1 -match '^[1-5]\d\d') $r1
$r2 = Net C:\NetApp\net.exe http://1.1.1.1; Check 'another address is refused' ($r2 -match '^000') $r2
$r3 = Net C:\Windows\System32\curl.exe http://1.1.1.1; Check 'the same address is open for a program that is not listed' ($r3 -match '^[1-5]\d\d') $r3
Start-Sleep 3; $l = (Ask @{ do = 'log'; since = 0; max = 5000 }).lines | Where-Object { $_.part -eq 'network' -and $_.address -eq '1.1.1.1' } | Select-Object -Last 1
Check 'the refused connection is in the log' ($l.refused -and $l.name -eq 'NetTest' -and $l.port -eq 80) ($l | ConvertTo-Json -Compress)

'--- the service ends: the rules stay in the filter'
Stop-Process -Id (Get-CimInstance Win32_Service -Filter "Name='pcbash-service'").ProcessId -Force
Remove-Item "$b\shared\?.txt"; & C:\FencedApp\app.exe /c $try; Check 'still closed' ((Get-Content "$b\shared\1.txt" -Raw) -notmatch 'SECRET-OPENS')
Start-Sleep 8; Check 'Windows starts the service again' ((Ask @{ do = 'status' }).filter -eq 'loaded')
$n = Loaded; $r2 = Net C:\NetApp\net.exe http://1.1.1.1; Check 'and the network list is in force again' ($n -eq 'loaded' -and $r2 -match '^000') "$n $r2"

'--- uninstall'
$r = Run "$in\pcbash-setup.exe" 'uninstall --quiet --remove-data'
Check 'the driver goes too' ($r.Code -eq 0 -and -not (Test-Path $sys) -and -not (fltmc | Select-String pcbash) -and -not (Get-CimInstance Win32_SystemDriver -Filter "Name='pcbash'")) $r.Out
Check 'the app opens the file again (control)' ((C:\FencedApp\app.exe /c type $b\secret\note.txt) -match 'made-up')
$r2 = Net C:\NetApp\net.exe http://1.1.1.1; netsh wfp show filters file=C:\filters.xml | Out-Null
Check 'no network filter is left' ($r2 -match '^[1-5]\d\d' -and -not (Select-String pcbash C:\filters.xml)) $r2
Get-ChildItem C:\Windows\Minidump -ErrorAction SilentlyContinue | ForEach-Object { $bad++; "CRASH FILE: $($_.Name)" }
$all = 29   # a check that did not run is not a pass
if ($tries -ne $all) { $bad++; "ONLY $tries OF $all CHECKS RAN" }
"$tries tries, $bad wrong"
exit $bad
