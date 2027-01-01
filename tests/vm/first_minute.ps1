# What Claude or Codex asks for in its first 30 seconds, nobody signed in. ONLY in the test VM, as its administrator, in test mode, after install_apps.ps1,
# with the setup in C:\sandbox\in. Files: only the app's own folders, temporary files and Windows are open. Connections: written down, not refused; with
# -Allow only these names are open. The app's windows are not read, only whether there is one.
# usage: first_minute.ps1 -Setup pcbash-setup.exe -App Claude|Codex [-Allow name,name] [-Zip claude-app.zip]   Zip: this version's program files
param([Parameter(Mandatory)][string]$Setup, [ValidateSet('Claude', 'Codex')][string]$App = 'Claude', [string]$Allow = '', [string]$Zip = '', [int]$Seconds = 30)
if ((Get-CimInstance Win32_ComputerSystem).Manufacturer -notmatch 'QEMU') { 'Only in the test VM.'; exit 2 }
function Ask($q) { $c = New-Object IO.Pipes.NamedPipeClientStream('.', 'pcbash', [IO.Pipes.PipeDirection]::InOut); $c.Connect(5000)
  $w = New-Object IO.StreamWriter($c, (New-Object Text.UTF8Encoding $false)); $w.Write(($q | ConvertTo-Json -Depth 8 -Compress) + "`n"); $w.Flush(); $r = (New-Object IO.StreamReader($c)).ReadLine(); $c.Dispose(); $r | ConvertFrom-Json }
& "C:\sandbox\in\$Setup" install --quiet
if ($App -eq 'Claude') { $names = 'claude'; $program = "$env:LOCALAPPDATA\AnthropicClaude"; $folders = '%APPDATA%\Claude', '%LOCALAPPDATA%\AnthropicClaude', '%LOCALAPPDATA%\Claude', '%TEMP%'; $version = (Get-ChildItem $program -Directory -Filter 'app-*' | Select-Object -Last 1).Name
  $start = { Start-Process "$program\claude.exe" -WorkingDirectory C:\Windows } }
else { $p = Get-AppxPackage | Where-Object Name -match '^OpenAI\.Codex' | Select-Object -First 1; $names = 'Codex', 'ChatGPT'; $program = $p.InstallLocation; $version = $p.Version; $folders = "%LOCALAPPDATA%\Packages\$($p.PackageFamilyName)", '%APPDATA%\Codex', '%LOCALAPPDATA%\Codex', '%USERPROFILE%\.codex', '%TEMP%'
  $id = (Get-StartApps | Where-Object AppID -match '^OpenAI\.Codex' | Select-Object -First 1).AppID; $start = { Start-Process explorer.exe "shell:AppsFolder\$id" } }
if ($Zip) { $program = 'C:\AppFromZip'; if (-not (Test-Path "$program\claude.exe")) { Add-Type -AssemblyName System.IO.Compression.FileSystem; [IO.Compression.ZipFile]::ExtractToDirectory("C:\sandbox\in\$Zip", $program) }; $version = (Get-Item "$program\claude.exe").VersionInfo.ProductVersion }
if (-not $program -or -not (Test-Path $program)) { "$App is not installed"; exit 3 }
Get-Process $names -ErrorAction SilentlyContinue | Stop-Process -Force; Start-Sleep 2
$net = if ($Allow) { @{ mode = 'allow-list'; allow = @($Allow -split ',') } } else { @{ mode = 'monitor' } }
$r = Ask @{ do = 'rules' }; $a = Ask @{ do = 'set-rules'; rules = @{ version = 1; apps = @(@{ name = $App; program = $program; folders = @($folders | ForEach-Object { @{ path = $_; write = $true } }); network = $net }) } }
if (-not $a.ok) { "the rules were refused: $($a.error)"; exit 4 }
foreach ($i in 1..30) { $s = Ask @{ do = 'status' }; if ($s.network -eq 'loaded' -and $s.filter -eq 'loaded') { break }; Start-Sleep 1 }
"$App $version, filter: $($s.filter), network: $($s.network) ($($net.mode) $Allow), problems: $($s.problems -join ' ')"
$from = (Ask @{ do = 'log'; since = 0; max = 5000 }).next
& $start; Start-Sleep ($Seconds + 3)
$p = @(Get-Process $names -ErrorAction SilentlyContinue); "after $Seconds seconds: $($p.Count) processes, has a window: $([bool]($p | Where-Object MainWindowHandle -ne 0))"
$log = @(); while ($true) { $x = Ask @{ do = 'log'; since = $from; max = 500 }; $log += @($x.lines); if (@($x.lines).Count -lt 500) { break }; $from = $x.next }
'--- files and folders: refused'
$log | Where-Object { $_.part -eq 'file' -and $_.refused } | Group-Object what, path | ForEach-Object { '{0,5} {1,-7} {2}' -f ($_.Group | Measure-Object times -Sum).Sum, $_.Group[0].what, ($_.Group[0].path -replace [regex]::Escape($env:USERPROFILE), '~') } | Sort-Object { $_.Substring(14) }
'--- connections'
$log | Where-Object part -eq 'network' | Group-Object { "$($_.refused) $($_.host) $($_.'leads-to') $($_.port) $(if (-not $_.host) { $_.address })" } | ForEach-Object { $g = $_.Group[0]; '{0,5} {1,-8} {2}:{3} {4} {5}' -f ($_.Group | Measure-Object times -Sum).Sum, $(if ($g.refused) { 'refused' } else { 'open' }), $(if ($g.host) { $g.host } else { $g.address }), $g.port, $(if ($g.'leads-to') { "-> $($g.'leads-to')" }), ($g.path -split '\\')[-1] }
Get-Process $names -ErrorAction SilentlyContinue | Stop-Process -Force
