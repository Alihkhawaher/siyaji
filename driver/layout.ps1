# Prints layout.txt: the sizes and places of everything src/nt.rs declares, from Microsoft's own headers (layout.c).   usage: pwsh driver\layout.ps1
$ErrorActionPreference='Stop'; $wdk=Join-Path $PSScriptRoot '..\.wdk\x\c'; $v='10.0.26100.0'; $k="${env:ProgramFiles(x86)}\Windows Kits\10"
$vc=(Get-ChildItem 'C:\Program Files\Microsoft Visual Studio\2022\*\VC\Tools\MSVC\*' -Directory | Sort-Object Name | Select-Object -Last 1).FullName
Push-Location $PSScriptRoot
& "$vc\bin\Hostx64\x64\cl.exe" /nologo /w /D_AMD64_ /DAMD64 /D_WIN64 /DNTDDI_VERSION=0x0A000000 /D_WIN32_WINNT=0x0A00 /I "$wdk\Include\$v\km" /I "$wdk\Include\$v\shared" /I "$k\Include\$v\shared" /I "$k\Include\$v\ucrt" /I "$vc\include" /Fotarget\layout.obj /Fetarget\layout.exe layout.c /link "/LIBPATH:$vc\lib\x64" "/LIBPATH:$k\Lib\$v\ucrt\x64" "/LIBPATH:$k\Lib\$v\um\x64"
if ($LASTEXITCODE) { throw 'cl' }
.\target\layout.exe | Set-Content layout.txt -Encoding ascii; Pop-Location
