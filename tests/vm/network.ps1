# The network lists with the real driver. ONLY in the test VM, as its administrator, in test mode (filter.ps1 -Phase prepare, which also switches
# Windows' driver checker on). With the setup and network.exe (cargo build --example network) in C:\sandbox\in.
# usage: network.ps1 -Setup pcbash-setup.exe           everything; installs the setup and removes it at the end
#        network.ps1 -Setup OLD.exe -OnlyGap           how many first connections get through with an older version: the control for this test
param([Parameter(Mandatory)][string]$Setup, [switch]$OnlyGap)
if ((Get-CimInstance Win32_ComputerSystem).Manufacturer -notmatch 'QEMU') { 'Only in the test VM.'; exit 2 }
$in = 'C:\sandbox\in'; $set = "$in\$Setup"; $bad = 0; $tries = 0
$app = 'C:\t\app\app.exe'; $child = 'C:\t\child\child.exe'; $free = 'C:\t\free\free.exe'; $far = '1.1.1.1:80'; $good = 'example.com:80'; $six = '[2606:4700:4700::1111]:80'
function Check($what, $ok, $seen) { $script:tries++; if (-not $ok) { $script:bad++ }; '{0,-7} {1}   {2}' -f $(if ($ok) { 'ok' } else { 'WRONG' }), $what, $(("$seen" -replace '\s+', ' ').Trim()) }
function Ask($q) { $c = New-Object IO.Pipes.NamedPipeClientStream('.', 'pcbash', [IO.Pipes.PipeDirection]::InOut); $c.Connect(5000)
  $w = New-Object IO.StreamWriter($c, (New-Object Text.UTF8Encoding $false)); $w.Write(($q | ConvertTo-Json -Depth 8 -Compress) + "`n"); $w.Flush(); $r = (New-Object IO.StreamReader($c)).ReadLine(); $c.Dispose(); $r | ConvertFrom-Json }
function Loaded { foreach ($i in 1..40) { $s = try { Ask @{ do = 'status' } } catch { $null }; if ($s.network -eq 'loaded' -and $s.filter -eq 'loaded') { break }; Start-Sleep 1 }; "$($s.filter) / $($s.network)" }
# the service gives the app its number; an earlier one may have belonged to another app
function Rules($network) { $a = @{ name = 'NetTest'; program = 'C:\t\app'; folders = @(@{ path = 'C:\t\child' }, @{ path = 'C:\t\out'; write = $true }); network = $network }; if ($script:id) { $a.id = $script:id }
  $r = Ask @{ do = 'set-rules'; rules = @{ version = 1; apps = @($a) } }; if ($r.ok) { $script:id = $r.rules.apps[0].id }
  Start-Sleep 2; "$($r.error)$(Loaded)" }
# lines with this answer
function Count($lines, $what) { @(@($lines) -match "$what$").Count }
$setupLog = & $set install --quiet 2>&1 | Out-String
Get-Process app, child, free -ErrorAction SilentlyContinue | Stop-Process -Force; Remove-Item C:\t -Recurse -Force -ErrorAction SilentlyContinue
foreach ($n in 'app', 'child', 'free') { [void](mkdir "C:\t\$n"); Copy-Item "$in\network.exe" "C:\t\$n\$n.exe" }; [void](mkdir C:\t\out)
"$Setup $((Get-FileHash $set).Hash.Substring(0, 12)): $($setupLog.Trim())"

$l = @(& $app try 0 $good $far) + @(& $app run $child try 0 $good $far)
Check 'before: app and child reach both addresses (control)' ((Count $l 'open') -eq 4) $l
$s = Rules @{ mode = 'allow-list'; allow = @('example.com') }; Check 'the list is in force' ($s -eq 'loaded / loaded') $s
if ($s -ne 'loaded / loaded') { 'NO LIST, NOTHING MORE TO TEST'; & $set uninstall --quiet --remove-data; exit 3 }

'--- the first moment of a program that the app starts'
$l = foreach ($i in 1..40) { & $app run $child try 0 $far }; $early = Count $l 'open'
if ($OnlyGap) { "GAP: $early of $(@($l).Count) first connections got through"; & $set uninstall --quiet --remove-data; exit 0 }
Check 'child, 40 times at once: none gets through' ((Count $l 'refused') -eq 40) "$early got through"
$l = foreach ($i in 1..20) { & $app run $child run $child try 0 $far }
Check 'its child, 20 times at once' ((Count $l 'refused') -eq 20) "$(Count $l 'open') got through"
$l = & $app run $child try 0 $good; Check 'child, listed name, at once' ($l -match 'open$') $l

'--- the app itself'
$l = & $app try 0 $good; Check 'listed name' ($l -match 'open$') $l
$l = & $app try 0 $far; Check 'other address' ($l -match 'refused$') $l
$l = & $app udp 8.8.4.4:53; $f = & $free udp 8.8.4.4:53; Check 'UDP elsewhere; open for a free program' ($l -match '(refused|no answer)$' -and $f -match 'open$') "$l, free: $f"
$l = & $app try 0 $six; $f = & $free try 0 $six; Check 'IPv6; not refused for a free program' ($l -match 'refused$' -and $f -notmatch 'refused') "$l, free: $f"
$l = & $app run nslookup.exe example.com 2>&1 | Out-String; Check 'it may ask the name server' ($l -match 'Name:\s+example\.com') $l
# a connection's end that one program makes and another uses after the first has ended
Remove-Item C:\t\out\* -Force; & $app leave 1500 $far C:\t\out\left.txt; & $free leave 1500 $far C:\t\out\free.txt; Start-Sleep 4
$l = Get-Content C:\t\out\left.txt -ErrorAction SilentlyContinue; $f = Get-Content C:\t\out\free.txt -ErrorAction SilentlyContinue
Check 'a handed-on connection, its maker has ended; open for a free program' ($l -match 'refused$' -and $f -match 'open$') "$l, free: $f"

'--- the user runs the same file'
$own = Start-Process $child -ArgumentList 'sleep', '40' -PassThru -WindowStyle Hidden; Start-Sleep 1
$l = & $child try 0 $far; Check 'the user''s own copy is free' ($l -match 'open$') $l
$l = foreach ($i in 1..10) { & $app run $child try 300 $far }; Check 'the app''s copy is still refused' ((Count $l 'refused') -eq 10) "$(Count $l 'open') got through"
Stop-Process $own.Id -ErrorAction SilentlyContinue
$l = & $free try 0 $good $far; Check 'a free program reaches both' ((Count $l 'open') -eq 2) $l

'--- the log'
Start-Sleep 3; $log = (Ask @{ do = 'log'; since = 0; max = 5000 }).lines | Where-Object part -eq 'network'
$x = $log | Where-Object { $_.address -eq '1.1.1.1' -and $_.path -like '*child.exe' } | Select-Object -Last 1
Check 'which program, which process, where to' ($x.refused -and $x.name -eq 'NetTest' -and $x.port -eq 80 -and $x.pid -and $x.path -eq $child) ($x | ConvertTo-Json -Compress)
Check 'every process of the 40 has its line' (@($log | Where-Object { $_.path -eq $child -and $_.address -eq '1.1.1.1' } | ForEach-Object pid | Sort-Object -Unique).Count -ge 60) (@($log).Count)
Check 'nothing of a free program is in it' (-not ($log | Where-Object { $_.path -like '*free.exe' })) ''

'--- a connection that is open when the list changes'
'--- a star, and the names in the log'
[void](Rules @{ mode = 'allow-list'; allow = @('*.microsoft.com') }); $star = 'learn.microsoft.com:443'
$n0 = (Ask @{ do = 'log'; since = 0; max = 100000 }).lines | ForEach-Object n | Measure-Object -Maximum | ForEach-Object Maximum
$l = foreach ($i in 1..4) { & $app try 0 $star; Start-Sleep -Milliseconds 700 }; Check 'a name that a star allows: open from the second try on' (@($l[1..3] -match 'open$').Count -eq 3) $l
$l = & $app run $child try 1500 $star; Check 'the same for what the app starts' ($l -match 'open$') $l
$l = foreach ($i in 1..3) { & $app try 0 'www.wikipedia.org:443'; Start-Sleep -Milliseconds 700 }; Check 'another name stays refused' ((Count $l 'refused') -eq 3) $l
$l = & $app run nslookup.exe example.com 2>&1 | Out-String; Check 'with a star it may not ask the name server itself: it has to ask Windows, or its names are not heard' ($l -notmatch 'Name:\s+example\.com') $l
# any program may write events in the name of Windows' DNS client: here one says that a listed name has the address 1.1.1.1
$e = New-Object Diagnostics.Eventing.EventProvider([guid]'1c95126e-7eea-49a9-a3fe-a378b03ddb4d'); $d = New-Object Diagnostics.Eventing.EventDescriptor(3008, 0, 16, 4, 0, 0, 0x8000000000000000)
foreach ($i in 1..5) { $sent = $e.WriteEvent([ref]$d, [object[]]@('forged.microsoft.com', [uint32]1, [uint64]0, [uint32]0, '1.1.1.1;')); $sent = $e.WriteEvent([ref]$d, [object[]]@('www.example.com', [uint32]1, [uint64]0, [uint32]0, '1.1.1.1;')); Start-Sleep -Milliseconds 300 }
$l = foreach ($i in 1..4) { & $app try 0 $far; Start-Sleep -Milliseconds 700 }; Check 'a forged answer opens nothing' ($sent -and (Count $l 'refused') -eq 4) "sent: $sent, $l"
Start-Sleep 5; $log = (Ask @{ do = 'log'; since = $n0; max = 100000 }).lines | Where-Object part -eq 'network'
Check 'the log names the refused address' (@($log | Where-Object { $_.host -eq 'www.wikipedia.org' -and $_.refused }).Count -ge 1) (($log | ForEach-Object { "$($_.address)=$($_.host)" } | Sort-Object -Unique) -join ' ')
Check 'and no forged name' (@($log | Where-Object address -eq '1.1.1.1').Count -ge 1 -and -not ($log | Where-Object { $_.address -eq '1.1.1.1' -and $_.host })) (($log | Where-Object address -eq '1.1.1.1' | Select-Object -First 1) | ConvertTo-Json -Compress)
Check 'the service listens, once' (@(logman query -ets | Select-String 'Siyaji names').Count -eq 1) ''

[void](Rules @{ mode = 'open' }); $l = & $app try 0 $far; Check 'without a list everything is open' ($l -match 'open$') $l
$a = Start-Process $app -ArgumentList 'hold', $far, '12' -PassThru -WindowStyle Hidden -RedirectStandardOutput C:\t\hold-app.txt
$f = Start-Process $free -ArgumentList 'hold', $far, '12' -PassThru -WindowStyle Hidden -RedirectStandardOutput C:\t\hold-free.txt; Start-Sleep 1
[void](Rules @{ mode = 'allow-list'; allow = @('example.com') }); [void]$a.WaitForExit(20000); [void]$f.WaitForExit(20000); $t = Get-Date
$l = Get-Content C:\t\hold-app.txt; $g = Get-Content C:\t\hold-free.txt; Check 'the app''s ends' ($l -match 'ended') "$l, free: $g"

'--- monitor mode'
$s = Rules @{ mode = 'monitor'; allow = @('example.com') }; $n = @((Ask @{ do = 'log'; since = 0; max = 5000 }).lines)[-1].n
$l = @(& $app try 0 $good $far) + @(& $app run $child try 0 $far)
$k = foreach ($i in 1..10) { & $app run $child try 0 $far $good }; $f = foreach ($i in 1..10) { & $free try 0 $far $good }
Check 'nothing is refused: 10 times two addresses, and the same for a free program' ((Count $k 'open') -ge 19 -and (Count $f 'open') -ge 19 -and -not (($l + $k) -match 'refused')) "$(Count $k 'open') of 20, free $(Count $f 'open') of 20 $($k -notmatch 'open$')"
Start-Sleep 3; $x = @((Ask @{ do = 'log'; since = $n + 1; max = 5000 }).lines | Where-Object part -eq 'network')
Check 'but written down, each process once, without the listed name' ($x.Count -eq 12 -and -not ($x | Where-Object refused) -and @($x | Where-Object address -eq '1.1.1.1').Count -eq 12) ($x | ConvertTo-Json -Compress)

'--- the service ends: the list stays'
[void](Rules @{ mode = 'allow-list'; allow = @('example.com') })
Stop-Process -Id (Get-CimInstance Win32_Service -Filter "Name='pcbash-service'").ProcessId -Force
$l = foreach ($i in 1..5) { & $app run $child try 0 $far }; Check 'killed: still refused' ((Count $l 'refused') -eq 5) "$(Count $l 'open') got through"
Start-Sleep 8; $s = Loaded; $l = @(& $app try 0 $good) + @(& $app try 0 $far); Check 'started again by Windows: as before' ($l[0] -match 'open$' -and $l[1] -match 'refused$') "$s $l"
Stop-Service pcbash-service; $l = & $app try 0 $far; $f = & $free try 0 $far; Check 'stopped: still refused, free programs are free' ($l -match 'refused$' -and $f -match 'open$') "$l $f"
Start-Service pcbash-service; [void](Loaded)
# somebody takes our filters out of Windows, as a restart of its filter engine would. The app itself stays refused: its own files have filters too
& "$in\network.exe" off; $l = foreach ($i in 1..3) { & $app run $child try 0 $far }; Check 'our filters are taken out: a child gets through (control)' ((Count $l 'open') -ge 1) $l
Start-Sleep 8; $l = foreach ($i in 1..3) { & $app run $child try 0 $far }; Check 'the service notices: refused again' ((Count $l 'refused') -eq 3) "$(Loaded), $(Count $l 'open') got through"

'--- the driver goes and comes back while programs connect'
$busy = 1..3 | ForEach-Object { Start-Process powershell.exe -ArgumentList '-NoProfile', '-Command', "foreach (`$i in 1..200) { & $app run $child try 0 $far $good; & $free try 0 $far }" -PassThru -WindowStyle Hidden }
$u = foreach ($i in 1..6) { fltmc unload pcbash | Out-Null; $LASTEXITCODE; Start-Sleep 1; fltmc load pcbash 2>&1 | Out-Null; Start-Sleep 2 }
Check 'six times' (@($u -eq 0).Count -eq 6) "$u"
$f = & $free try 0 $far; Check 'free programs are free' ($f -match 'open$') $f
$busy | Stop-Process -Force -ErrorAction SilentlyContinue; Start-Sleep 12; $s = Loaded; $l = foreach ($i in 1..5) { & $app run $child try 0 $far }; Check 'and the list is in force again' ((Count $l 'refused') -eq 5) "$s, $(Count $l 'open') got through"

'--- uninstall'
$r = & $set uninstall --quiet --remove-data 2>&1 | Out-String; $l = & $app try 0 $far; netsh wfp show state file=C:\state.xml | Out-Null
Check 'everything is open, and nothing is left in Windows'' filter' (-not (logman query -ets | Select-String 'Siyaji names') -and $l -match 'open$' -and -not (Select-String 'pcbash' C:\state.xml -SimpleMatch) -and -not (fltmc | Select-String pcbash)) "$r $l"
Get-ChildItem C:\Windows\Minidump -ErrorAction SilentlyContinue | ForEach-Object { $bad++; "CRASH FILE: $($_.Name)" }
$all = 38; if ($tries -ne $all) { $bad++; "ONLY $tries OF $all CHECKS RAN" }
"$tries tries, $bad wrong"
exit $bad
