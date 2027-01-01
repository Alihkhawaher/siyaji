# Telling facts with the real driver: refused by region and consent, in every way of asking, also through pcbash. ONLY in the test VM, as its administrator,
# in test mode (filter.ps1 -Phase prepare, which also switches Windows' driver checker on). With the setup and ask.exe (cargo build --release --example ask)
# in C:\sandbox\in.   usage: facts.ps1 -Setup pcbash-setup.exe [-Keep]     installs the setup and, without -Keep, removes it at the end
param([Parameter(Mandatory)][string]$Setup, [switch]$Keep)
if ((Get-CimInstance Win32_ComputerSystem).Manufacturer -notmatch 'QEMU') { 'Only in the test VM.'; exit 2 }
$in = 'C:\sandbox\in'; $set = "$in\$Setup"; $bad = 0; $tries = 0; $begin = Get-Date; $app = 'C:\t\app\ask.exe'; $free = 'C:\t\free\ask.exe'; $script:id = 0
$nt = 'HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion'; $crypt = 'HKLM\SOFTWARE\Microsoft\Cryptography'; $guid = $crypt, 'MachineGuid'; $bios = 'HKLM\HARDWARE\DESCRIPTION\System\BIOS'; $svc = 'HKLM\SYSTEM\CurrentControlSet\Services'
function Check($what, $ok, $seen) { $script:tries++; if (-not $ok) { $script:bad++ }; '{0,-7} {1}   {2}' -f $(if ($ok) { 'ok' } else { 'WRONG' }), $what, $(("$seen" -replace '\s+', ' ').Trim()) }
function Ask($q) { $c = New-Object IO.Pipes.NamedPipeClientStream('.', 'pcbash', [IO.Pipes.PipeDirection]::InOut); $c.Connect(5000)
  $w = New-Object IO.StreamWriter($c, (New-Object Text.UTF8Encoding $false)); $w.Write(($q | ConvertTo-Json -Depth 8 -Compress) + "`n"); $w.Flush(); $r = (New-Object IO.StreamReader($c)).ReadLine(); $c.Dispose(); $r | ConvertFrom-Json }
function Rules($region, $consent, [switch]$Monitor) { $a = @{ name = 'FactTest'; program = 'C:\t\app'; monitor = [bool]$Monitor; consent = $consent; folders = @(@{ path = 'C:\t\out'; write = $true }) }; if ($script:id) { $a.id = $script:id }
  $r = Ask @{ do = 'set-rules'; rules = @{ version = 1; region = $region; apps = @($a) } }; if ($r.ok) { $script:id = $r.rules.apps[0].id }; "$($r.error)$((Ask @{ do = 'facts' }).state)" }
$ErrorActionPreference = 'Continue'
function Is($exe, $want, [string[]]$q) { $l = & $exe @q 2>&1 | Out-String; $ok = $l -match ": $want\s*$"; $ok; $l }
# one question: the app's answer, and a free program's in the same moment
function Both($what, $appWant, $freeWant, [string[]]$q) { $a = Is $app $appWant $q; $f = Is $free $freeWant $q; Check $what ($a[0] -and $f[0]) "app: $($a[1]) free: $(($f[1] -split ': ')[-1])" }
& $set uninstall --quiet --remove-data 2>&1 | Out-Null # nothing of an earlier run
$setupLog = & $set install --quiet 2>&1 | Out-String
Remove-Item C:\t -Recurse -Force -ErrorAction SilentlyContinue; foreach ($n in 'app', 'free') { [void](mkdir "C:\t\$n"); Copy-Item "$in\ask.exe" "C:\t\$n\ask.exe" }; [void](mkdir C:\t\out); [void](mkdir C:\t\other); Set-Content C:\t\other\note.txt 'made-up'
"$Setup $((Get-FileHash $set).Hash.Substring(0, 12)), Windows $([Environment]::OSVersion.Version): $($setupLog.Trim())"
"driver checker: $((verifier /querysettings | Select-String 'pcbash') -join ' ')"

$a = Is $app 'there' (@('read') + $guid); Check 'before it is added the app gets an answer (control)' $a[0] $a[1]
$s = Rules 'EU' @{}; Check 'the facts are in force' ($s -eq 'loaded') $s
if ($s -ne 'loaded') { 'NOTHING MORE TO TEST'; & $set uninstall --quiet --remove-data; exit 3 }

'--- rules of the EU, no consent'
Both 'the PC''s own number' 'refused' 'there' (@('read') + $guid)
Both 'the same, written in small letters' 'refused' 'there' ('read', 'HKLM\software\microsoft\cryptography', 'machineguid')
Both 'the same, several values at once' 'refused' 'there' (@('multi') + $guid)
Both 'the same, from the key above' 'refused' 'there' (@('parent') + $guid)
Both 'the same, through a link of its own' 'refused' 'there' (@('link') + $guid)
Both 'the same, as one of the list of values' 'refused' 'there' ('values', $crypt)
Both 'a harmless value of Windows stays open' 'there' 'there' ('read', $nt, 'CurrentBuild')
Both 'Windows'' product number beside it' 'refused' 'there' ('read', $nt, 'ProductId')
Both 'a whole key: the BIOS' 'refused' 'there' ('open', $bios)
Both 'a key that isn''t there doesn''t say so' 'refused' 'missing' ('open', "$svc\VBoxGuest")
Both 'the list of installed programs' 'refused' 'there' ('keys', 'HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall')
Both 'the performance counters of a guarded service are harmless' 'missing' 'missing' ('open', "$svc\WinDefend\Performance")
Both 'the user''s own part of the registry stays open' 'there' 'there' ('keys', 'HKCU\Software')
$l = & $app run reg.exe query $crypt /v MachineGuid 2>&1 | Out-String; $f = & $free run reg.exe query $crypt /v MachineGuid 2>&1 | Out-String
Check 'a program that the app starts' ($l -match 'started 1' -and $f -match 'REG_SZ' -and $f -match 'started 0') $l
$l = & $app run "$env:WINDIR\SysWOW64\reg.exe" query "$nt" /v ProductId 2>&1 | Out-String; Check 'a 32-bit program that the app starts' ($l -match 'started 1') $l
$l = & $app run systeminfo.exe 2>&1 | Out-String; $f = & $free run systeminfo.exe '/?' 2>&1 | Out-String; Check 'Windows'' report tool doesn''t start' ($l -match '^refused' -and $f -match 'started') $l
$l = & $app run cmd.exe /c 'type C:\Windows\System32\drivers\etc\hosts' 2>&1 | Out-String; $f = & $free run cmd.exe /c 'type C:\Windows\System32\drivers\etc\hosts' 2>&1 | Out-String; Check 'the hosts file' ($l -match 'Access is denied' -and $f -match 'started 0') $l

'--- through pcbash, outside the fence'
$pc = 'C:\Program Files\pcbash\pcbash.exe'; $q = '(Get-ItemProperty HKLM:\SOFTWARE\Microsoft\Cryptography -Name MachineGuid -ErrorAction Stop).MachineGuid.Length'
$l = & $app run $pc --ps $q 2>&1 | Out-String; Check 'the same question through pcbash' ($l -notmatch '(?m)^36' -and $l -match 'not allowed|denied|unauthorized') ($l.Substring(0, [Math]::Min(200, $l.Length)))
$l = & $pc --ps $q 2>&1 | Out-String; Check 'a person''s own pcbash still gets it' ($l -match '(?m)^36') $l
$l = & $app run $pc --ps "powershell -NoProfile -Command `"$q`"" 2>&1 | Out-String; Check 'what such a command starts' ($l -notmatch '(?m)^36') ($l.Substring(0, [Math]::Min(120, $l.Length)))
$l = & $app run $pc --ps "& '$pc' --ps '$q'" 2>&1 | Out-String; Check 'pcbash inside pcbash' ($l -notmatch '(?m)^36' -and $l -match 'not allowed|denied|unauthorized') ($l.Substring(0, [Math]::Min(160, $l.Length)))
$l = & $app run $pc --ps 'Get-Content C:\t\other\note.txt' 2>&1 | Out-String; Check 'its files are as free as before' ($l -match 'made-up') $l
$l = & $app run cmd.exe /c 'type C:\t\other\note.txt' 2>&1 | Out-String; Check 'the app itself is still fenced in (control)' ($l -match 'Access is denied') $l

'--- consent and region count at once, without a new start'
[void](Rules 'EU' @{ 'machine-guid' = $true }); Both 'a yes for this fact' 'there' 'there' (@('read') + $guid); Both 'is none for the next one' 'refused' 'there' ('read', $nt, 'ProductId')
[void](Rules 'EU' @{ id = $true; bios = $false }); Both 'a yes for the whole group' 'there' 'there' ('read', $nt, 'ProductId'); Both 'but not for this one of it' 'refused' 'there' ('open', $bios)
[void](Rules 'Saudi Arabia' @{}); Both 'Saudi Arabia: told, not refused' 'there' 'there' (@('read') + $guid); Both 'Saudi Arabia: other programs need consent' 'refused' 'there' ('keys', 'HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall')
[void](Rules 'Atlantis' @{}); Both 'a region that isn''t in the list: the strictest' 'refused' 'there' (@('read') + $guid)
[void](Rules 'EU' @{} -Monitor); Both 'monitor mode refuses nothing' 'there' 'there' (@('read') + $guid)
$l = & $app run systeminfo.exe '/?' 2>&1 | Out-String; Check 'monitor mode: the tool starts' ($l -match 'started') ''

'--- what the service tells'
[void](Rules 'EU' @{}); [void](& $app read @guid); Start-Sleep 3; $f = Ask @{ do = 'facts' }; $one = $f.apps[0].facts | Where-Object id -eq 'machine-guid'
Check 'the count' ($one.answer -eq 'no-consent' -and $one.times -ge 10 -and $one.refused -ge 5 -and $one.refused -lt $one.times -and $f.apps[0].count -ge 6) "$($one | ConvertTo-Json -Compress) counted: $($f.apps[0].count) $($f.apps[0].level)"
$g = (Ask @{ do = 'log'; since = 0; max = 5000 }).lines | Where-Object part -eq 'fact'; Check 'the log has each fact, not each question' (@($g | Where-Object { $_.fact -eq 'machine-guid' -and $_.refused }).Count -eq 1 -and @($g | Where-Object fact -eq 'bios').Count -ge 1) "$(@($g).Count) lines: $(($g | ForEach-Object fact | Sort-Object -Unique) -join ' ')"
Check 'no values in the log' (-not (($g | ConvertTo-Json -Depth 5) -match (Get-ItemProperty HKLM:\SOFTWARE\Microsoft\Cryptography).MachineGuid)) ''
$x = 1..3 | ForEach-Object { [double](& $app speed 20000) } | Measure-Object -Minimum; $y = 1..3 | ForEach-Object { [double](& $free speed 20000) } | Measure-Object -Minimum
Check 'speed: an app''s registry question costs less than 0.1 ms more' ($x.Minimum - $y.Minimum -lt 100) "app $($x.Minimum) us, free program $($y.Minimum) us, for one open and one read"
Stop-Service pcbash-service -Force; Both 'the service stops: still refused' 'refused' 'there' (@('read') + $guid); Start-Service pcbash-service; Start-Sleep 4
Both 'the service is back' 'refused' 'there' (@('read') + $guid)
$x = @(Get-WinEvent -FilterHashtable @{ LogName = 'Application'; Id = 1000; StartTime = $begin } -ErrorAction SilentlyContinue | Where-Object Message -match 'pcbash'); Check 'no Siyaji program failed' ($x.Count -eq 0) "$($x | Select-Object -First 1 | ForEach-Object { ($_.Message -split "`n")[0] })"

if (-not $Keep) { $u = & $set uninstall --quiet --remove-data 2>&1 | Out-String; Check 'uninstalling leaves nothing' ($LASTEXITCODE -eq 0 -and -not (fltmc | Select-String pcbash) -and -not (Test-Path C:\ProgramData\pcbash)) $u; $a = Is $app 'there' (@('read') + $guid); Check 'after uninstalling nothing is refused' $a[0] $a[1]; $all = 43 } else { $all = 41 }
Get-ChildItem C:\Windows\Minidump -ErrorAction SilentlyContinue | ForEach-Object { $bad++; "CRASH FILE: $($_.Name)" }
if ($tries -ne $all) { $bad++; "$tries OF $all CHECKS RAN" }
"$tries tries, $bad wrong"; exit $bad
