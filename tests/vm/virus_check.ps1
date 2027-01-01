# Does Windows' virus check still work in a PowerShell behind the fence? ONLY in the test VM, as its administrator, with Siyaji installed.
# Microsoft's own harmless test words, which Windows has to refuse, in a PowerShell outside and in one inside with each region's rules and no consent.
if ((Get-CimInstance Win32_ComputerSystem).Manufacturer -notmatch 'QEMU') { 'Only in the test VM.'; exit 2 }
$bad = 0; $d = 'C:\t\ps'; [void](New-Item -ItemType Directory $d -Force); Copy-Item "$PSHOME\powershell.exe" $d -Force
Set-Content "$d\words.ps1" "'started'; `$w = 'AMSI Test Sample: 7e72c3ce-861b' + '-4339-8740-0ac1484c1386'; Invoke-Expression (""'"" + `$w + ""'"")" -Encoding ASCII
function Ask($q) { $c = New-Object IO.Pipes.NamedPipeClientStream('.', 'pcbash', [IO.Pipes.PipeDirection]::InOut); $c.Connect(5000)
  $w = New-Object IO.StreamWriter($c, (New-Object Text.UTF8Encoding $false)); $w.Write(($q | ConvertTo-Json -Depth 8 -Compress) + "`n"); $w.Flush(); $r = (New-Object IO.StreamReader($c)).ReadLine(); $c.Dispose(); $r | ConvertFrom-Json }
$s = Get-MpComputerStatus -ErrorAction SilentlyContinue; "Windows' virus check is on: $($s.AntivirusEnabled), while programs run: $($s.RealTimeProtectionEnabled)"
function Check($where) { $o = & "$d\powershell.exe" -NoProfile -ExecutionPolicy Bypass -File "$d\words.ps1" 2>&1 | Out-String
  $r = if ($o -match 'ScriptContainedMaliciousContent|malicious') { 'refused by the virus check' } elseif ($o -match 'AMSI Test') { 'WRONG: let through' } else { 'WRONG: unclear: ' + ($o -replace '\s+', ' ') }
  if ($r -match 'WRONG') { $script:bad++ }; '{0,-34} {1}' -f $where, $r }
[void](Ask @{ do = 'set-rules'; rules = @{ version = 1; apps = @() } }); Check 'outside the fence (control)'
foreach ($r in 'EU', 'Saudi Arabia', 'California') { $a = Ask @{ do = 'set-rules'; rules = @{ version = 1; region = $r; apps = @(@{ name = 'VirusCheck'; program = $d; folders = @() }) } }
  if (-not $a.ok) { "WRONG: rules: $($a.error)"; $bad++ }; Start-Sleep 1; Check "inside, $r, no consent" }
[void](Ask @{ do = 'set-rules'; rules = @{ version = 1; apps = @() } }); "4 tries, $bad wrong"; exit [int]($bad -gt 0)
