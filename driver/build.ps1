# Builds the filter: driver\target\pcbash.sys (not signed).   usage: pwsh driver\build.ps1
# After a change in src/nt.rs: driver\layout.ps1 prints layout.txt again from Microsoft's headers.
# Needs Rust, Visual Studio's C++ tools, and Microsoft's driver package (NuGet microsoft.windows.wdk.x64) unpacked in .wdk\x.
$ErrorActionPreference = 'Stop'
$here = $PSScriptRoot; $wdk = Join-Path $here '..\.wdk\x\c'; $v = '10.0.26100.0'
$sdk = "${env:ProgramFiles(x86)}\Windows Kits\10\Include\$v"
$vc = (Get-ChildItem 'C:\Program Files\Microsoft Visual Studio\2022\*\VC\Tools\MSVC\*' -Directory | Sort-Object Name | Select-Object -Last 1).FullName
$bin = "$vc\bin\Hostx64\x64"; $out = "$here\target"
Push-Location $here
try {
  cargo test --quiet --test layout; if ($LASTEXITCODE) { throw 'the structures differ from Microsoft''s headers' }
  cargo build --release --quiet; if ($LASTEXITCODE) { throw 'cargo' }
  & "$bin\cl.exe" /nologo /c /W4 /WX /kernel /GS- /Zl /O1 /D_AMD64_ /DAMD64 /D_WIN64 /I "$wdk\Include\$v\km" /I "$wdk\Include\$v\shared" /I "$sdk\shared" /I "$sdk\ucrt" /I "$vc\include" "/Fo$out\copy.obj" copy.c
  if ($LASTEXITCODE) { throw 'cl' }
  # /INTEGRITYCHECK: Windows asks for it before a driver may hear of new processes
  & "$bin\link.exe" /nologo /DRIVER /SUBSYSTEM:NATIVE /ENTRY:DriverEntry /NODEFAULTLIB /INTEGRITYCHECK /MACHINE:X64 /RELEASE /OPT:REF /OPT:ICF "/OUT:$out\pcbash.sys" "$out\release\pcbash_filter.lib" "$out\copy.obj" "$wdk\Lib\$v\km\x64\ntoskrnl.lib" "$wdk\Lib\$v\km\x64\fltMgr.lib" "$wdk\Lib\$v\km\x64\fwpkclnt.lib"
  if ($LASTEXITCODE) { throw 'link' }
  Get-Item "$out\pcbash.sys" | Select-Object Name, Length
  'imports:'; & "$bin\dumpbin.exe" /nologo /imports "$out\pcbash.sys" | Select-String '^\s+[0-9A-F]+ (\w+)$|\.(exe|sys)$' | ForEach-Object { $_.Line.Trim() }
} finally { Pop-Location }
