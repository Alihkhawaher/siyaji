# Installs the real Claude and Codex desktop apps in the test VM, from their makers, with winget. ONLY in the test VM.
if ((Get-CimInstance Win32_ComputerSystem).Manufacturer -notmatch 'QEMU') { 'Only in the test VM.'; exit 2 }
Get-Process ChatGPT, Codex, claude -ErrorAction SilentlyContinue | Stop-Process -Force
fltmc unload pcbash 2>&1 | Out-Null
"online: $((Test-NetConnection www.microsoft.com -Port 443 -WarningAction SilentlyContinue).TcpTestSucceeded)"
$w = (Get-Command winget -ErrorAction SilentlyContinue).Source; "winget: $w $(& $w --version)"
foreach ($q in @(@('Claude', 'Anthropic.Claude', 'winget'), @('Codex', '', 'msstore'))) {
  $n, $id, $src = $q
  "--- search $n"; & $w search $n --source $src --accept-source-agreements --disable-interactivity 2>&1 | Where-Object { $_ -match 'nthropic|OpenAI|Codex|^Name' } | Select-Object -First 8
  if (-not $id) { $id = (& $w search $n --source $src --accept-source-agreements --disable-interactivity 2>&1 | Where-Object { $_ -match '^Codex\s+(\w{12})\s' } | ForEach-Object { $Matches[1] } | Select-Object -First 1) }
  if ($id) { "installing $id"; & $w install --id $id -e --source $src --silent --accept-package-agreements --accept-source-agreements --disable-interactivity 2>&1 | Where-Object { "$_" -match 'ersion|uccess|ound|rror|ailed|Publisher' } | Select-Object -Last 6; "exit $LASTEXITCODE" } else { 'no id found' }
}
'--- installed'
Get-AppxPackage | Where-Object Name -match 'Codex|Claude' | ForEach-Object { "$($_.Name) $($_.Version) $($_.InstallLocation) $($_.SignatureKind)" }
foreach ($d in "$env:LOCALAPPDATA\AnthropicClaude", "$env:LOCALAPPDATA\Programs", "$env:ProgramFiles\Claude") { if (Test-Path $d) { "${d}: " + ((Get-ChildItem $d).Name -join ', ') } }
