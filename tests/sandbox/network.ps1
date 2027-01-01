# The network filter with the real Windows filter. In Windows Sandbox only, as administrator, with network.exe (cargo build --example
# network) in C:\sandbox\in. Each "refused" has the same try by a program that is not listed, and the same try without the filter.
# About a minute. The filter's own log is printed at the end.
param([string]$Exe = 'C:\sandbox\in\network.exe')
$ErrorActionPreference = 'Stop'
if (-not (Test-Path $Exe)) { throw 'only in the sandbox, with network.exe' }
Get-Process app, child, free, filter -ErrorAction SilentlyContinue | Stop-Process -Force
Remove-Item C:\t -Recurse -Force -ErrorAction SilentlyContinue
foreach ($n in 'app', 'child', 'free', 'filter') { [void](mkdir "C:\t\$n"); Copy-Item $Exe "C:\t\$n\$n.exe" }
$app = 'C:\t\app\app.exe'; $child = 'C:\t\child\child.exe'; $free = 'C:\t\free\free.exe'; $rules = 'C:\t\rules.json'; $log = 'C:\t\log.txt'
$good = 'example.com:443'; $bad = 'www.microsoft.com:443'; $fake = 's-cdn.anthropic.com:443'
$script:wrong = 0; $script:count = 0
function Expect($what, $got, $want) {
  $got = (@($got) -join ' | ').Trim(); $ok = $got -match $want; $script:count++
  if (-not $ok) { $script:wrong++ }
  '{0}  {1}: {2}' -f $(if ($ok) { 'ok   ' } else { 'WRONG' }), $what, $got
}
function Rules($network) {
  $t = '{"apps":[{"id":1,"name":"App","program":"C:\\t\\app","network":' + $network + '}]}'
  $n = @(Get-Content $log -ErrorAction SilentlyContinue | Select-String '^rules again').Count
  [IO.File]::WriteAllText($rules, $t)
  if ($script:server) { $end = (Get-Date).AddSeconds(15); while (@(Get-Content $log | Select-String '^rules again').Count -le $n) { if ((Get-Date) -gt $end) { throw 'the new rules were not taken' }; Start-Sleep -Milliseconds 100 }; $last = (Get-Content $log | Select-String '^rules again')[-1]; if ($last -notmatch 'Ok') { throw $last } }
}
[IO.File]::WriteAllText($log, '')
function Serve {
  $script:server = Start-Process C:\t\filter\filter.exe -ArgumentList 'serve', $rules, $log -PassThru -WindowStyle Hidden -RedirectStandardError C:\t\error.txt
  $end = (Get-Date).AddSeconds(20)
  while (-not (Select-String '^ready' $log -Quiet -ErrorAction SilentlyContinue)) { if ($script:server.HasExited -or (Get-Date) -gt $end) { throw "the filter did not start: $(Get-Content C:\t\error.txt -Raw)" }; Start-Sleep -Milliseconds 100 }
}
# names in the log and *.names come from Windows' list of answers; the sandbox can have none
[void][Net.Dns]::GetHostAddresses('example.com'); $list = [bool](ipconfig /displaydns | Select-String 'example')
function Skip($what) { "skip   ${what}: Windows here keeps no list of DNS answers" }
$open = '(?s)^(?!.*(refused|error|not found)).*open'

# a name server at home can block the tracker's name; then there is nothing that the filter could refuse, and the checks with it are left out
$there = (& $free try 0 $fake) -match 'open$'
if (-not $there) { "skip   all checks with ${fake}: it has no address here"; $fake = @() }
'--- without the filter'
Expect 'app, all three' (& $app try 0 $good $bad $fake) $open
Expect 'child, all three' (& $app run $child try 0 $good $bad $fake) $open

'--- allow list: example.com, and s-cdn.anthropic.com, which leads to a known tracker'
$hold = Start-Process $app -ArgumentList 'hold', 'www.microsoft.com:80', '8' -PassThru -WindowStyle Hidden -RedirectStandardOutput C:\t\hold-app.txt
$holdFree = Start-Process $free -ArgumentList 'hold', 'www.microsoft.com:80', '8' -PassThru -WindowStyle Hidden -RedirectStandardOutput C:\t\hold-free.txt
Start-Sleep -Milliseconds 1200
Rules '{"mode":"allow-list","allow":["example.com","s-cdn.anthropic.com"]}'
Serve
Expect 'app, listed name' (& $app try 0 $good) $open
Expect 'app, other name' (& $app try 0 $bad) 'refused$'
if ($there) { Expect 'app, listed name that leads to a tracker' (& $app try 0 $fake) 'refused$' }
Expect 'app, UDP elsewhere' (& $app udp 8.8.4.4:53) '(refused|no answer)$'
Expect 'not listed, UDP elsewhere' (& $free udp 8.8.4.4:53) $open
Expect 'not listed, all three' (& $free try 0 $good $bad $fake) $open
Expect 'child after 0.5 s, listed name' (& $app run $child try 500 $good) $open
Expect 'child after 0.5 s, other name' (& $app run $child try 500 $bad) 'refused$'
Expect 'grandchild after 0.5 s, other name' (& $app run $child run C:\t\child\child.exe try 500 $bad) 'refused$'
Expect 'app asks a name server itself (nslookup)' (& $app run nslookup.exe example.com) 'Name:\s+example\.com'
Expect 'an app''s connection from before the filter' (Get-Content $([void]$hold.WaitForExit(15000); 'C:\t\hold-app.txt')) 'ended'
Expect 'the same of a program that is not listed' (Get-Content $([void]$holdFree.WaitForExit(15000); 'C:\t\hold-free.txt')) 'open to the end'
Start-Sleep -Milliseconds 500
if ($there) { Expect 'the log has the name and where it leads' (Get-Content $log | Select-String '"host":"s-cdn') '"leads-to":"b-0\.hexagon-cdn\.com"' }
if (-not $list) { Skip 'the log has the name of one that is not listed' } else { Expect 'the log has the name of one that is not listed' (Get-Content $log | Select-String '"host":"www\.microsoft\.com"') '"refused":true' }
$early = 1..5 | ForEach-Object { & $app run $child try 0 $bad }
"info   child that connects at once, 5 times: $(@($early -match 'refused').Count) refused, $(@($early -match 'open').Count) got through"

'--- the user runs the same file as the child'
$own = Start-Process $child -ArgumentList 'sleep', '60' -PassThru -WindowStyle Hidden
Start-Sleep -Milliseconds 400
Expect 'child, other name: left open' (& $app run $child try 500 $bad) $open
Expect 'the user''s own copy' (& $child try 0 $bad) $open
Expect 'the app itself' (& $app try 0 $bad) 'refused$'
Stop-Process $own.Id; Start-Sleep -Milliseconds 400
Expect 'child again, the user''s copy has ended' (& $app run $child try 500 $bad) 'refused$'

'--- monitor: nothing is refused'
Rules '{"mode":"monitor","allow":["example.com"]}'
Expect 'app, all three' (& $app try 0 $good $bad $fake) $open
Start-Sleep -Milliseconds 2500
if (-not $there) { Expect 'and written down, without the listed name' (Get-Content $log | Select-String '"refused":false') '(?s)^(?!.*example).*"port":443,"refused":false' } else { Expect 'and written down, without the listed name' (Get-Content $log | Select-String '"refused":false') '(?s)^(?!.*(example|"0\.0\.0\.0")).*"leads-to":"b-0\.hexagon-cdn\.com"[^|]*"refused":false[^|]*"times":1,' }

'--- allow list: *.microsoft.com'
Rules '{"mode":"allow-list","allow":["*.microsoft.com"]}'
if (-not $list) { Skip 'app, listed name, second try' } else { Expect 'app, listed name, second try' $(& $app try 0 'learn.microsoft.com:443' | Out-Null; & $app try 1500 'learn.microsoft.com:443') $open }
Expect 'app, other name' (& $app try 0 $good) 'refused$'

$p = Get-Process -Id $script:server.Id
"info   the filter used $([Math]::Round($p.CPU, 1)) s of one processor core in $([int]((Get-Date) - $p.StartTime).TotalSeconds) s (debug build)"
'--- the filter is killed, as in a crash'
Stop-Process $script:server.Id -Force; Start-Sleep -Milliseconds 500
Expect 'app, all three' (& $app try 0 $good $bad $fake) $open
Expect 'child, all three' (& $app run $child try 500 $good $bad $fake) $open
Expect 'filters left in Windows' $(netsh wfp show filters file=C:\t\filters.xml | Out-Null; "$(@(Select-String 'pcbash' C:\t\filters.xml).Count) left") '^0 left'

"$script:wrong wrong of $script:count"
'--- the filter''s log'
Get-Content $log
Get-Content C:\t\error.txt
