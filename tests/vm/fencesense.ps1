# FenceSense in the test VM: what do Claude and Codex look up about Windows? ONLY in the test VM, as its administrator, with fencesense.exe in C:\sandbox\in.
#   fencesense.ps1 -Do try                 known lookups by a made-up app, each must be seen; the same by a program of nobody must not
#   fencesense.ps1 -Do start | stop        the recording of Claude and Codex, into C:\pcbash-watch\sense.tsv
#   fencesense.ps1 -Do show [-Since HH:mm:ss] [-Until HH:mm:ss] [-App Claude|Codex] [-Kind reg-read,...] [-Match regex] [-Most 150]
#   fencesense.ps1 -Do again -App Codex -Since HH:mm:ss   the same, counted from the lines since then
#   fencesense.ps1 -Do plan -App Edge -Region 'Saudi Arabia' [-Consent id=on,bios=off]   what would be refused
#   fencesense.ps1 -Do count [-App Codex]   the telling facts each app asked for in its whole life
#   fencesense.ps1 -Do sum  [the same]     how many of each kind, and what tells this PC or this person apart from others
param([Parameter(Mandatory)][ValidateSet('try', 'start', 'stop', 'show', 'sum', 'count', 'again', 'plan')][string]$Do, [string]$Since = '00:00:00', [string]$Until = '23:59:59', [string]$App = '', [string]$Kind = '', [string]$Match = '', [int]$Most = 150, [string]$Region = 'EU', [string]$Consent = '')
if ((Get-CimInstance Win32_ComputerSystem).Manufacturer -notmatch 'QEMU') { 'Only in the test VM.'; exit 2 }
$exe = 'C:\sandbox\in\fencesense.exe'; $w = 'C:\pcbash-watch'; $tsv = "$w\sense.tsv"; $bad = 0; $tries = 0
New-Item -ItemType Directory $w -Force | Out-Null
function Check($what, $ok, $seen) { $script:tries++; if (-not $ok) { $script:bad++ }; '{0,-7} {1}   {2}' -f $(if ($ok) { 'ok' } else { 'WRONG' }), $what, $seen }
function Lines($file) { $s = New-Object IO.StreamReader([IO.File]::Open($file, 'Open', 'Read', 'ReadWrite')); while ($null -ne ($l = $s.ReadLine())) { $l }; $s.Dispose() }
function Begin($out, [string[]]$apps) {
  # through cmd and without redirecting here: else the watcher would keep this script's own output open, and the VM would wait for it for ever
  Remove-Item "$w\sense-out.txt" -ErrorAction SilentlyContinue; Set-Content "$w\sense.cmd" "@$exe watch $out $(($apps | ForEach-Object { '"' + $_ + '"' }) -join ' ') >$w\sense-out.txt 2>$w\sense-err.txt" -Encoding ascii
  Start-Process "$w\sense.cmd" -WindowStyle Hidden
  foreach ($i in 1..20) { Start-Sleep -Milliseconds 500; if ((Get-Content "$w\sense-out.txt" -ErrorAction SilentlyContinue) -match 'watching since') { break } }; if ((Get-Content "$w\sense-out.txt") -match 'already running: 0' -and $apps.Count -gt 1) { 'NOTHING OF THESE APPS RUNS' }; Get-Content "$w\sense-out.txt", "$w\sense-err.txt" }

if ($Do -eq 'start') { & $exe stop; # the others are ordinary apps, to compare with
  Begin $tsv 'Claude=\AnthropicClaude', 'Codex=\WindowsApps\OpenAI.Codex_', 'Edge=\Microsoft\Edge', 'Notepad=\WindowsApps\Microsoft.WindowsNotepad', 'Calculator=\WindowsApps\Microsoft.WindowsCalculator', 'Paint=\WindowsApps\Microsoft.Paint', 'OneDrive=\Microsoft\OneDrive', 'Curl=\system32\curl.exe'; exit 0 }
if ($Do -eq 'again') { & $exe again $tsv $App "$(Get-Date -Format yyyy-MM-dd) $Since"; exit 0 }
if ($Do -eq 'plan') { & $exe plan $tsv $App $Region @($Consent -split ',' | Where-Object { $_ }); exit 0 }
if ($Do -eq 'count') { & $exe count $tsv $(if ($App) { $App }); exit 0 }
if ($Do -eq 'stop') { & $exe stop; Start-Sleep 1; Get-Content "$w\sense-err.txt"; "lines: $(@(Lines $tsv).Count)"; exit 0 }

if ($Do -eq 'try') {
  $t = "$w\sense-try.tsv"; Remove-Item $t, "$w\sense-try.life.json" -ErrorAction SilentlyContinue; New-Item -ItemType Directory C:\FenceTest, C:\FreeTest -Force | Out-Null
  Copy-Item C:\Windows\System32\cmd.exe C:\FenceTest\asks.exe -Force; Copy-Item C:\Windows\System32\cmd.exe C:\FreeTest\free.exe -Force
  New-Item HKCU:\Software\FenceTest -Force | Out-Null; 'Fenced', 'Free' | ForEach-Object { Set-ItemProperty HKCU:\Software\FenceTest $_ 'made-up-content' }
  Begin $t @('Try=\FenceTest')
  $asks = 'reg query HKLM\SOFTWARE\Microsoft\Cryptography /v MachineGuid & reg query HKCU\Software\FenceTest /v Fenced & reg query HKLM\SOFTWARE\FenceTestNotThere & reg add HKCU\Software\FenceTest /v Written /d x /f & type C:\Windows\win.ini & whoami & powershell -NoProfile -Command "Get-CimInstance Win32_BIOS | Out-Null; [void][Net.Dns]::GetHostAddresses(''example.com''); [void](Get-Process -Name explorer).Modules.Count"'
  & C:\FenceTest\asks.exe /c $asks 2>&1 | Out-Null
  & C:\FreeTest\free.exe /c 'reg query HKCU\Software\FenceTest /v Free & type C:\Windows\system.ini' 2>&1 | Out-Null
  # the registry part of the removed device check, one harmless look at each; and one fact through pcbash, outside the fence
  Copy-Item C:\Windows\System32\reg.exe C:\FenceTest\looks.exe -Force; $n = 0
  foreach ($q in 'SOFTWARE\Microsoft\SQMClient|MachineId', 'SOFTWARE\Microsoft\Windows NT\CurrentVersion|ProductId', 'SOFTWARE\Microsoft\Windows NT\CurrentVersion|InstallDate', 'SYSTEM\CurrentControlSet\Control\IDConfigDB\Hardware Profiles\0001|HwProfileGuid',
    'SYSTEM\CurrentControlSet\Control\Session Manager\Memory Management\PrefetchParameters|BootId', 'SYSTEM\Setup|CloneTag', 'SOFTWARE\Microsoft\Windows Defender|PassiveMode', 'SYSTEM\CurrentControlSet\Control\SecureBoot\State|UEFISecureBootEnabled',
    'SYSTEM\CurrentControlSet\Control\BitlockerStatus|BootStatus', 'SYSTEM\CurrentControlSet\Control\CI\Policy|VerifiedAndReputablePolicyState', 'SYSTEM\CurrentControlSet\Control|SystemStartOptions', 'SYSTEM\CurrentControlSet\Services\VBoxGuest',
    'SYSTEM\CurrentControlSet\Services\frxsvc', 'SYSTEM\CurrentControlSet\Control\Terminal Server|fDenyTSConnections', 'SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon|AutoAdminLogon', 'SYSTEM\CurrentControlSet\Control\CloudDomainJoin\TenantInfo',
    'SOFTWARE\Microsoft\Windows NT\CurrentVersion\ProfileList', 'SYSTEM\CurrentControlSet\Services\W32Time\Parameters|NtpServer', 'SYSTEM\CurrentControlSet\Enum\BTH') {
    $k, $v = $q -split '\|'; & C:\FenceTest\looks.exe query "HKLM\$k" $(if ($v) { '/v'; $v }) 2>&1 | Out-Null; $n++ }
  if (Test-Path 'C:\Program Files\pcbash\pcbash.exe') { & C:\FenceTest\asks.exe /c '"C:\Program Files\pcbash\pcbash.exe" --ps "@(Get-ChildItem 'HKLM:/SOFTWARE/Microsoft/Windows/CurrentVersion/Uninstall').Count"' 2>&1 | Select-Object -Last 2 }
  Start-Sleep 3; & $exe stop; Start-Sleep 1; $life = (Get-Content "$w\sense-try.life.json" -Raw | ConvertFrom-Json).Try
  $l = @(Lines $t); "lines: $($l.Count), $([int]((Get-Item $t).Length / 1KB)) KB"
  foreach ($c in @(
      @('the PC''s own number, a registry value', '\treg-read\t\d+\tthere\tHKLM\\SOFTWARE\\Microsoft\\Cryptography > MachineGuid$'), @('the user''s registry', '\treg-read\t\d+\tthere\tHKCU\\Software\\FenceTest > Fenced$'),
      @('a key that is not there', '\treg-open\t\d+\tnot there\tHKLM\\SOFTWARE\\FenceTestNotThere$'), @('a value written', '\treg-write\t\d+\tthere\tHKCU\\Software\\FenceTest > Written$'),
      @('a file of Windows', '\tfile\t\d+\t\tC:\\Windows\\win\.ini$'), @('a program started', '\tasks\.exe\tstarts\t.*whoami\.exe$'), @('a question to WMI', '\twmi\t.*Win32_BIOS'),
      @('a name looked up', '\tname\t.*\texample\.com'), @('another program opened', '\topens-program\t.*\texplorer\.exe'))) { $f = @($l -match $c[1]); Check $c[0] ($f.Count -ge 1) ($f | Select-Object -First 1) }
  $miss = 'sqm-machine-id', 'windows-product-id', 'install-date', 'hardware-profile', 'boot-id', 'clone-tag', 'antivirus', 'secure-boot', 'bitlocker', 'code-integrity', 'start-options', 'virtual-machine', 'remote-desktop-farm', 'remote-access', 'automatic-sign-in', 'company', 'user-accounts', 'time-server', 'bluetooth' | Where-Object { -not $life.$_.own }
  Check "the life has the device check's $n registry looks" (-not $miss) "missing: $($miss -join ', ')"
  Check 'the PC''s own number was asked for by a started program, not the app itself' ($life.'machine-guid' -and -not $life.'machine-guid'.own) "by $($life.'machine-guid'.by)"
  Check 'a fact asked for through pcbash counts for the app' ($life.'installed-programs' -and -not $life.'installed-programs'.own) "by $($life.'installed-programs'.by), $($life.'installed-programs'.times)x"
  Check 'nothing of a program outside' (-not ($l -match '> Free$|system\.ini|\tfree\.exe\t')) ''
  Check 'no contents' (-not ($l -match 'made-up-content')) ''
  Remove-Item HKCU:\Software\FenceTest -Recurse; if ($tries -ne 14) { $bad++; 'NOT ALL CHECKS RAN' }; "$tries tries, $bad wrong"; exit $bad }

$day = Get-Date -Format yyyy-MM-dd; $from = "$day $Since"; $to = "$day $Until"; $kinds = @($Kind -split ',' | Where-Object { $_ })
$sum = @{}; $n = 0
foreach ($l in Lines $tsv) {
  $f = $l.Split("`t"); if ($f.Count -lt 8 -or [string]::CompareOrdinal($f[1], $from) -lt 0 -or [string]::CompareOrdinal($f[0], $to) -gt 0 -or ($App -and $f[2] -ne $App) -or ($kinds.Count -and $f[4] -notin $kinds) -or ($Match -and $f[7] -notmatch $Match)) { continue }
  $n++; $k = "$($f[2])`t$($f[4])`t$($f[7])`t$($f[6])"; if ($sum.ContainsKey($k)) { $sum[$k][0] += [int]$f[5]; $sum[$k][2] = $f[1] } else { $sum[$k] = @([int]$f[5], $f[0], $f[1], $f[3]) } }
"lines: $n, different: $($sum.Count), from $Since to $Until"
function Row($k) { $v = $sum[$k]; $a, $kind, $what, $r = $k.Split("`t"); '{0,-7}{1,-14}{2,6}x {3}-{4} {5,-10}{6}  [{7}]' -f $a, $kind, $v[0], $v[1].Substring(11), $v[2].Substring(11), $r, $what, $v[3] }
if ($Do -eq 'show') { $sum.Keys | Sort-Object | Select-Object -First $Most | ForEach-Object { Row $_ }; exit 0 }
$sum.Keys | Group-Object { ($_ -split "`t")[0..1] -join ' ' } | Sort-Object Name | ForEach-Object { '{0,-24}{1,6} different' -f $_.Name, $_.Count }
'--- tells this PC or person apart, or says what else is there'
$who = 'MachineGuid|ProductId|DigitalProductId|InstallDate|RegisteredO|ComputerName|HwProfileGuid|SusClientId|SQMClient|\\BIOS|SystemInformation|Win32_(BIOS|BaseBoard|ComputerSystem|DiskDrive|Processor|NetworkAdapter|Product|VideoController|OperatingSystem|PhysicalMem|LogicalDisk|UserAccount)|AntiVirus|AntiSpyware|Firewall|CurrentVersion\\Uninstall|App Paths|UserAssist|RecentDocs|TypedURLs|RunMRU|ProfileList|NetworkList|Mozilla|Google\\Chrome|NativeMessagingHosts|Extensions|Virtual|VMware|QEMU|Hyper-V|TimeZone|\\International|GeoID|Enum\\(DISPLAY|USB|PCI|SCSI|STORAGE)|IdentityCRL|AADNGC|CloudDomainJoin|OneDrive|Anthropic|Claude|Cursor'
$sum.Keys | Where-Object { $_ -match $who -and $_ -notmatch "`tfile`t" } | Sort-Object | Select-Object -First $Most | ForEach-Object { Row $_ }
