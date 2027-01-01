# The README's guide for beta testers, followed step by step in a fresh Windows (tests/vm/throwaway.py), with the setup of the release.
# usage: beta.ps1 -Step before   test mode off: the setup must leave the driver out, say why, and lead to the guide; then test mode on and a restart
#        beta.ps1 -Step after    the setup again: files must be protected; the guide's own example; then test mode off again and a restart
#        beta.ps1 -Step crash    the guide's way out after a crash: the service switched off, a restart, and the driver must not be loaded
#        beta.ps1 -Step undone   after that restart, with test mode off: nothing protects, nothing crashes, and uninstalling leaves nothing
param([Parameter(Mandatory)][ValidateSet('before', 'after', 'crash', 'undone')][string]$Step)
if ((Get-CimInstance Win32_ComputerSystem).Manufacturer -notmatch 'QEMU') { 'Only in the test VM.'; exit 2 }
$setup = (Get-ChildItem C:\sandbox\in\Siyaji-setup-*.exe | Sort-Object Name | Select-Object -Last 1).FullName; $bad = 0; $tries = 0; $sys = 'C:\Windows\System32\drivers\pcbash.sys'; $app = 'C:\SiyajiTest\test.exe'
function Check($what, $ok, $seen) { $script:tries++; if (-not $ok) { $script:bad++ }; '{0,-7} {1}   {2}' -f $(if ($ok) { 'ok' } else { 'WRONG' }), $what, $(("$seen" -replace '\s+', ' ').Trim()) }
function Run($exe, $line) { $p = New-Object Diagnostics.Process; $i = $p.StartInfo; $i.FileName = $exe; $i.Arguments = $line; $i.UseShellExecute = $false; $i.RedirectStandardInput = $i.RedirectStandardOutput = $i.RedirectStandardError = $true
  [void]$p.Start(); $p.StandardInput.Close(); $e = $p.StandardError.ReadToEndAsync(); $o = $p.StandardOutput.ReadToEnd(); $p.WaitForExit(); [pscustomobject]@{ Code = $p.ExitCode; Out = $o; Err = $e.Result } }
function Ask($q) { $c = New-Object IO.Pipes.NamedPipeClientStream('.', 'pcbash', [IO.Pipes.PipeDirection]::InOut); $c.Connect(5000)
  $w = New-Object IO.StreamWriter($c, (New-Object Text.UTF8Encoding $false)); $w.Write(($q | ConvertTo-Json -Depth 8 -Compress) + "`n"); $w.Flush(); $r = (New-Object IO.StreamReader($c)).ReadLine(); $c.Dispose(); $r | ConvertFrom-Json }
function TestMode { [bool]((bcdedit /enum '{current}') -match 'testsigning\s+Yes') }
function Loaded { [bool](fltmc | Select-String pcbash) }
function Restart-Soon { shutdown.exe /r /t 8 | Out-Null; 'restarting in 8 seconds' }

"$([IO.Path]::GetFileName($setup)) $((Get-FileHash $setup).Hash), Windows $([Environment]::OSVersion.Version), test mode: $(TestMode)"
switch ($Step) {
  before {
    Check 'test mode is off, nothing is installed' (-not (TestMode) -and -not (Test-Path 'C:\Program Files\pcbash'))
    $r = Run $setup 'install --quiet'; Check 'the setup says that files are not protected, and where the guide is' ($r.Code -eq 0 -and $r.Out -match 'NOT PROTECTED YET' -and $r.Out -match 'for-beta-testers') "$($r.Out) $($r.Err)"
    Check 'no driver is left' (-not (Test-Path $sys) -and -not (Loaded))
    $o = bcdedit /set testsigning on; Check 'step 3, the command works' ($LASTEXITCODE -eq 0) $o; $all = 4; Restart-Soon }
  after {
    Check 'test mode is on' (TestMode)
    $r = Run $setup 'install --quiet'; Check 'step 4, the setup''s last words' ($r.Out -match [regex]::Escape('Siyaji is installed. Files are protected for the apps that you add.')) "$($r.Out) $($r.Err)"
    Check 'the driver is loaded, and is the setup''s own' ((Loaded) -and (Test-Path $sys)) (Get-AuthenticodeSignature $sys).SignerCertificate.Subject
    mkdir C:\SiyajiTest, C:\SiyajiSecret -Force | Out-Null; Copy-Item C:\Windows\System32\cmd.exe $app; cmd /c 'echo made-up > C:\SiyajiSecret\note.txt'
    Check 'step 5, before it is added the app opens the file (control)' ((Run $app '/c type C:\SiyajiSecret\note.txt').Out -match 'made-up')
    $a = Ask @{ do = 'set-rules'; rules = @{ version = 1; apps = @(@{ name = 'test'; program = $app }) } }; Check 'the app is added' $a.ok ($a | ConvertTo-Json -Compress -Depth 8)
    $r = Run $app '/c type C:\SiyajiSecret\note.txt'; Check 'step 5, the app gets "Access is denied."' ("$($r.Out) $($r.Err)" -match 'Access is denied\.' -and $r.Out -notmatch 'made-up') "$($r.Out) $($r.Err)"
    Check 'step 5, a normal window still shows it' ((cmd /c 'type C:\SiyajiSecret\note.txt') -match 'made-up')
    Start-Sleep 3; $l = (Ask @{ do = 'log'; since = 0; max = 500 }).lines | Where-Object path -eq 'C:\SiyajiSecret' | Select-Object -Last 1; Check 'step 5, the log shows the refused folder' ($l.refused) ($l | ConvertTo-Json -Compress)
    $all = 8 }
  crash {
    Check 'after a restart the files are still protected' ((Loaded) -and (Run $app '/c type C:\SiyajiSecret\note.txt').Out -notmatch 'made-up')
    sc.exe config pcbash-service start= disabled | Out-Null; Check 'the way out after a crash: the command works' ($LASTEXITCODE -eq 0)
    $o = bcdedit /set testsigning off; Check 'undo, the command works' ($LASTEXITCODE -eq 0) $o; $all = 3; Restart-Soon }
  undone {
    Check 'test mode is off, and the driver is not loaded' (-not (TestMode) -and -not (Loaded))
    Check 'the app opens the file again' ((Run $app '/c type C:\SiyajiSecret\note.txt').Out -match 'made-up')
    sc.exe config pcbash-service start= auto | Out-Null; Start-Service pcbash-service; Start-Sleep 3; $s = Ask @{ do = 'status' }
    Check 'with the service on but test mode off: it says that nothing is protected' ($s.filter -match 'not protected' -and $s.'filter-code' -eq 'not-signed') "$($s.'filter-code'): $($s.filter)"
    $r = Run $setup 'uninstall --quiet --remove-data'; Check 'uninstalling leaves nothing' ($r.Code -eq 0 -and -not (Test-Path $sys) -and -not (Test-Path 'C:\Program Files\pcbash') -and -not (Test-Path C:\ProgramData\pcbash)) "$($r.Out) $($r.Err)"
    $all = 4 }
}
Get-ChildItem C:\Windows\Minidump -ErrorAction SilentlyContinue | ForEach-Object { $bad++; "CRASH FILE: $($_.Name)" }
if ($tries -ne $all) { $bad++; "ONLY $tries OF $all CHECKS RAN" }
"$Step`: $tries tries, $bad wrong"
exit $bad
