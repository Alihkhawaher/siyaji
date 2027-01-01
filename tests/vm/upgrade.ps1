# A newer setup over an older one. ONLY in the test VM, as its administrator, in test mode, with both setups and network.exe in C:\sandbox\in.
# usage: upgrade.ps1 -Old old-setup.exe -New pcbash-setup.exe
param([Parameter(Mandatory)][string]$Old, [Parameter(Mandatory)][string]$New)
if ((Get-CimInstance Win32_ComputerSystem).Manufacturer -notmatch 'QEMU') { 'Only in the test VM.'; exit 2 }
$in = 'C:\sandbox\in'; $bad = 0; $tries = 0; $sys = 'C:\Windows\System32\drivers\pcbash.sys'; $app = 'C:\t\app\app.exe'; $child = 'C:\t\child\child.exe'
function Check($what, $ok, $seen) { $script:tries++; if (-not $ok) { $script:bad++ }; '{0,-7} {1}   {2}' -f $(if ($ok) { 'ok' } else { 'WRONG' }), $what, $(("$seen" -replace '\s+', ' ').Trim()) }
function Ask($q) { $c = New-Object IO.Pipes.NamedPipeClientStream('.', 'pcbash', [IO.Pipes.PipeDirection]::InOut); $c.Connect(5000)
  $w = New-Object IO.StreamWriter($c, (New-Object Text.UTF8Encoding $false)); $w.Write(($q | ConvertTo-Json -Depth 8 -Compress) + "`n"); $w.Flush(); $r = (New-Object IO.StreamReader($c)).ReadLine(); $c.Dispose(); $r | ConvertFrom-Json }
function Loaded { foreach ($i in 1..40) { $s = try { Ask @{ do = 'status' } } catch { $null }; if ($s.network -eq 'loaded' -and $s.filter -eq 'loaded') { break }; Start-Sleep 1 }; "$($s.filter) / $($s.network)" }
& "$in\$Old" uninstall --quiet --remove-data 2>&1 | Out-Null; & "$in\$Old" install --quiet; Remove-Item C:\t -Recurse -Force -ErrorAction SilentlyContinue
foreach ($n in 'app', 'child') { [void](mkdir "C:\t\$n"); Copy-Item "$in\network.exe" "C:\t\$n\$n.exe" }; [void](mkdir C:\t\secret); Set-Content C:\t\secret\note.txt 'made-up'
$r = Ask @{ do = 'set-rules'; rules = @{ version = 1; apps = @(@{ name = 'NetTest'; program = 'C:\t\app'; folders = @(@{ path = 'C:\t\child' }); network = @{ mode = 'allow-list'; allow = @('example.com') } }) } }
$was = (Get-FileHash $sys).Hash; $s = Loaded; Check 'the old version runs with a rule' ($r.ok -and $s -eq 'loaded / loaded') "$s $($r.error)"
$o = & "$in\$New" install --quiet 2>&1 | Out-String; Check 'the new setup over it' ($o -match 'Files are protected') $o
$s = Loaded; Check 'all is loaded again' ($s -eq 'loaded / loaded') $s
Check 'the driver is the new one' ((Get-FileHash $sys).Hash -ne $was) ''
$x = (Ask @{ do = 'rules' }).rules.apps; Check 'the rule is still there' ($x.Count -eq 1 -and $x[0].name -eq 'NetTest' -and $x[0].network.allow[0] -eq 'example.com') ($x | ConvertTo-Json -Compress -Depth 6)
$l = foreach ($i in 1..10) { & $app run $child try 0 1.1.1.1:80 }; Check 'and counts for what the app starts, at once' (@($l -match 'refused$').Count -eq 10) "$(@($l -match 'open$').Count) got through"
$l = & $app try 0 example.com:80; Check 'the listed name is open' ($l -match 'open$') $l
& "$in\$New" uninstall --quiet --remove-data
Get-ChildItem C:\Windows\Minidump -ErrorAction SilentlyContinue | ForEach-Object { $bad++; "CRASH FILE: $($_.Name)" }
"$tries tries, $bad wrong"; exit $bad
