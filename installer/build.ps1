# Builds the setup: installer\target\release\pcbash-setup.exe, with the programs in it.   usage: pwsh installer\build.ps1 [-Driver pcbash.sys] [-Settings pcbash-settings.exe] [-Release]
# -Release, for a file that others get: builds the settings program too, and leaves no folder names of this PC in the programs (Rust writes the paths
# of its sources into them). It looks for them at the end.
# The driver is driver\target\pcbash.sys if it was built, or -Driver: one that was signed. Without it the setup installs the rest.
param([string]$Driver = '', [string]$Settings = '', [switch]$Release)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
if ($Settings) { $env:PCBASH_SETTINGS = (Resolve-Path $Settings).Path }
if ($Driver) { $env:PCBASH_DRIVER = (Resolve-Path $Driver).Path }
if ($Release) {
  $cargo = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { "$HOME\.cargo" }
  # RUSTFLAGS replaces the ones of .cargo\config.toml, so they are repeated here
  $env:CARGO_ENCODED_RUSTFLAGS = @('-C', 'target-feature=+crt-static', "--remap-path-prefix=$cargo=cargo", "--remap-path-prefix=$root=siyaji") -join [char]0x1f
}
Push-Location $root
try {
  if ($Release) { Push-Location settings; cargo build --release --quiet; $e = $LASTEXITCODE; Pop-Location; if ($e) { throw 'the settings program' } }
  cargo build --release --quiet; if ($LASTEXITCODE) { throw 'the programs' }
  Set-Location $PSScriptRoot
  cargo build --release --quiet; if ($LASTEXITCODE) { throw 'the setup' }
  Get-Item target\release\pcbash-setup.exe | Select-Object Name, Length
  if ($Release) {
    $text = [Text.Encoding]::Latin1.GetString([IO.File]::ReadAllBytes((Resolve-Path target\release\pcbash-setup.exe)))
    foreach ($t in $HOME, $root, $env:COMPUTERNAME) { foreach ($w in $t, $t.Replace('\', '/'), ($t.ToCharArray() -join "`0")) { if ($text.IndexOf($w, [StringComparison]::OrdinalIgnoreCase) -ge 0) { throw "this PC's '$t' is in the setup" } } }
    'no folder or name of this PC in it'
  }
  "driver in it: $([bool]($Driver -or (Test-Path "$root\driver\target\pcbash.sys")))"
} finally { Pop-Location; Remove-Item Env:PCBASH_DRIVER, Env:PCBASH_SETTINGS, Env:CARGO_ENCODED_RUSTFLAGS -ErrorAction SilentlyContinue }
