# Does a real desktop app work behind the filter? ONLY in the test VM, after filter.ps1 -Phase test (it installs the driver).
# usage: app.ps1 -Zip app.zip -Exe app.exe [-Data "%APPDATA%\Name"] [-Monitor] [-Seconds 25]
#   Zip   the app's program files, in C:\sandbox\in; unpacked to C:\App
#   Data  its own data folders, separated by ;   It may read and write them
# Prints whether the app runs and has a window, and what it asked for that the rules don't allow. Nobody signs in.
param([Parameter(Mandatory)][string]$Zip, [Parameter(Mandatory)][string]$Exe, [string]$Data = '', [switch]$Monitor, [int]$Seconds = 25, [switch]$All)
if ((Get-CimInstance Win32_ComputerSystem).Manufacturer -notmatch 'QEMU') { 'Only in the test VM.'; exit 2 }
$in = 'C:\sandbox\in'; $name = [IO.Path]::GetFileNameWithoutExtension($Exe)
if (-not (Test-Path "C:\App\$Exe")) { Add-Type -AssemblyName System.IO.Compression.FileSystem; [IO.Compression.ZipFile]::ExtractToDirectory("$in\$Zip", 'C:\App') }
Get-Process $name -ErrorAction SilentlyContinue | Stop-Process -Force; Start-Sleep 1
fltmc load pcbash 2>&1 | Out-Null
$folders = @(@{ path = 'C:\Windows' }, @{ path = 'C:\Program Files' }, @{ path = 'C:\Program Files (x86)' }) + @($Data -split ';' | Where-Object { $_ } | ForEach-Object { @{ path = [Environment]::ExpandEnvironmentVariables($_); write = $true } })
$docs = [Environment]::GetFolderPath('MyDocuments'); Set-Content "$docs\made-up.txt" 'made-up'
$a = @{ name = $name; program = 'C:\App'; folders = $folders; never = @($docs) }; if ($Monitor) { $a.monitor = $true }
@{ apps = @($a) } | ConvertTo-Json -Depth 6 | Set-Content C:\app-rules.json -Encoding utf8
& "$in\pcbash-service.exe" filter apply C:\app-rules.json; if ($LASTEXITCODE) { 'NO RULES'; exit 3 }
& "$in\pcbash-service.exe" filter log | Out-Null
Start-Process "C:\App\$Exe" -WorkingDirectory C:\Windows
$log = @(); foreach ($i in 1..$Seconds) { Start-Sleep 1; $log += & "$in\pcbash-service.exe" filter log }
$p = @(Get-Process $name -ErrorAction SilentlyContinue)
"mode: $(if ($Monitor) { 'monitor' } else { 'closed by default' })"
"processes: $($p.Count), windows: $(@($p | Where-Object MainWindowTitle | ForEach-Object { $_.MainWindowTitle }) -join ', ')"
& "$in\pcbash-service.exe" filter status
'--- asked for, not allowed (times, what, where)'
$log | ForEach-Object { if ($_ -match '^(\w+)\s+app \d+ process \d+ (\w+) 0x\w+ x(\d+) ?(.*)$') { [pscustomobject]@{ Mode = $Matches[1]; What = $Matches[2]; N = [int]$Matches[3]; Path = $Matches[4] -replace '^\\Device\\HarddiskVolume\d+', 'C:' } } } |
  Where-Object { $All -or $_.Path -notmatch [regex]::Escape($env:APPDATA + '\' + $name) } |
  Group-Object Mode, What, Path | ForEach-Object { '{0,5} {1,-8} {2,-7} {3}' -f ($_.Group | Measure-Object N -Sum).Sum, $_.Group[0].Mode, $_.Group[0].What, $_.Group[0].Path } | Sort-Object { $_.Substring(23) } | Select-Object -First 110
