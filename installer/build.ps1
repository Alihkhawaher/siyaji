# Builds the setup: installer\target\release\pcbash-setup.exe, with the programs in it.   usage: pwsh installer\build.ps1 [-Driver pcbash.sys] [-Settings pcbash-settings.exe]
# The driver is driver\target\pcbash.sys if it was built, or -Driver: one that was signed. Without it the setup installs the rest.
param([string]$Driver = '', [string]$Settings = '')
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
if ($Settings) { $env:PCBASH_SETTINGS = (Resolve-Path $Settings).Path }
if ($Driver) { $env:PCBASH_DRIVER = (Resolve-Path $Driver).Path }
Push-Location $root
try {
  cargo build --release --quiet; if ($LASTEXITCODE) { throw 'the programs' }
  Set-Location $PSScriptRoot
  cargo build --release --quiet; if ($LASTEXITCODE) { throw 'the setup' }
  Get-Item target\release\pcbash-setup.exe | Select-Object Name, Length
  "driver in it: $([bool]($Driver -or (Test-Path "$root\driver\target\pcbash.sys")))"
} finally { Pop-Location; Remove-Item Env:PCBASH_DRIVER, Env:PCBASH_SETTINGS -ErrorAction SilentlyContinue }
