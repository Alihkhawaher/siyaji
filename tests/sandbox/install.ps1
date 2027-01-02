# Installs pcbash in Windows Sandbox, tries the service, the command and "Run in sandbox" there, and removes it again.
# usage, in the sandbox, with pcbash-setup.exe in C:\sandbox\in: install.ps1     Ends with the number of wrong answers.
# The driver can't load there, so "fenced in" itself is not tested here: that is tests/vm/service.ps1.
if ($env:USERNAME -ne 'WDAGUtilityAccount') { 'Only inside Windows Sandbox.'; exit 2 }
$ErrorActionPreference = 'Continue'; $bad = 0; $tries = 0
$setup = 'C:\sandbox\in\pcbash-setup.exe'; $dir = 'C:\Program Files\pcbash'; $data = 'C:\ProgramData\pcbash'
function Check($what, $ok, $seen) { $script:tries++; if (-not $ok) { $script:bad++ }; '{0,-7} {1}   {2}' -f $(if ($ok) { 'ok' } else { 'WRONG' }), $what, $(("$seen" -replace '\s+', ' ').Trim()) }
function Run($exe, $line) { $p = New-Object Diagnostics.Process; $i = $p.StartInfo; $i.FileName = $exe; $i.Arguments = $line; $i.UseShellExecute = $false; $i.RedirectStandardOutput = $true; $i.RedirectStandardError = $true
  $i.StandardOutputEncoding = $i.StandardErrorEncoding = [Text.Encoding]::UTF8; $i.RedirectStandardInput = $true
  [void]$p.Start(); $p.StandardInput.Close(); $e = $p.StandardError.ReadToEndAsync(); $o = $p.StandardOutput.ReadToEnd(); $p.WaitForExit(); [pscustomobject]@{ Code = $p.ExitCode; Out = $o; Err = $e.Result } }
function Ask($json) { $c = New-Object IO.Pipes.NamedPipeClientStream('.', 'pcbash', [IO.Pipes.PipeDirection]::InOut); $c.Connect(5000)
  $w = New-Object IO.StreamWriter($c, (New-Object Text.UTF8Encoding $false)); $w.Write($json + "`n"); $w.Flush(); $r = (New-Object IO.StreamReader($c)).ReadLine(); $c.Dispose(); $r | ConvertFrom-Json }

"Windows $([Environment]::OSVersion.Version)"
'--- install'
$r = Run $setup 'install --quiet'; Check 'setup installs' ($r.Code -eq 0) "$($r.Out) $($r.Err)"
Check 'it says that files are not protected' ($r.Out -match 'NOT PROTECTED YET')
$s = Get-CimInstance Win32_Service -Filter "Name='pcbash-service'"
Check 'the service runs as the system, by itself at the start' ($s.State -eq 'Running' -and $s.StartName -eq 'LocalSystem' -and $s.StartMode -eq 'Auto') "$($s.State) $($s.StartName) $($s.StartMode) $($s.PathName)"
Check 'no driver is left' (-not (Test-Path C:\Windows\System32\drivers\pcbash.sys) -and -not (Get-CimInstance Win32_SystemDriver -Filter "Name='pcbash'"))
Get-ChildItem $dir | ForEach-Object { "          $($_.Name) $($_.Length)" }
Check 'it is in Windows'' list of programs' ((Get-ItemProperty HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\pcbash).DisplayName -eq 'Siyaji')
"rights of the data folder: $((Get-Acl $data).Sddl)"

'--- the service'
$r = Run "$dir\pcbash-service.exe" 'status'; $r.Out
Check 'status says why files are not protected' ($r.Out -match '"filter-code": "not-installed"')
$a = Ask '{"do":"set-rules","rules":{"version":1,"later":true,"apps":[{"name":"Test","program":"C:\\Windows\\notepad.exe","folders":[{"path":"%APPDATA%\\Test","write":true}]}]}}'
Check 'an administrator may change the rules' ($a.ok -and $a.rules.apps[0].id -eq 1) ($a | ConvertTo-Json -Compress -Depth 8)
Check 'the user''s folders are known, no problem is reported' ((Ask '{"do":"status"}').problems.Count -eq 0) ((Ask '{"do":"status"}').problems)
Check 'the file is written' ((Get-Content "$data\rules.json" -Raw | ConvertFrom-Json).later -eq $true)

Check 'rules from an older look are refused' ((Ask '{"do":"set-rules","rules":{"version":1,"revision":0,"apps":[]}}').error -eq 'changed')
Check 'the pipe belongs to the system or administrators' $(foreach ($c in @(New-Object IO.Pipes.NamedPipeClientStream('.', 'pcbash', [IO.Pipes.PipeDirection]::InOut))) { $c.Connect(5000); $o = $c.GetAccessControl().GetOwner([Security.Principal.SecurityIdentifier]).Value; $c.Dispose(); $script:owner = $o; $o -in 'S-1-5-18', 'S-1-5-32-544' }) $owner
$tray = Test-Path "$dir\pcbash-settings.exe"; "settings program in this setup: $tray"
$run = 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Run'
$menu = 'C:\ProgramData\Microsoft\Windows\Start Menu\Programs\Siyaji.lnk'
if ($tray) { Check 'it is in the Start menu, and leads to the window' ((New-Object -ComObject WScript.Shell).CreateShortcut($menu).TargetPath -eq "$dir\pcbash-settings.exe")
  Check 'the tray icon starts at sign-in' ((Get-ItemProperty $run).pcbash -eq "`"$dir\pcbash-settings.exe`" --tray") (Get-ItemProperty $run).pcbash
  Start-Process "$dir\pcbash-settings.exe" '--tray'; Start-Sleep 3; Check 'it runs' (Get-Process pcbash-settings -ErrorAction SilentlyContinue) }

'--- the command'
$p = "$dir\pcbash.exe"
$r = Run $p '--ps "whoami; exit 4"'; Check 'it runs as the user and gives the exit code' ($r.Code -eq 4 -and $r.Out -match 'wdagutilityaccount') "$($r.Out) $($r.Err)"
$r = Run $p '--ps "whoami /groups"'; Check 'without administrator rights' ($r.Out -match 'Mandatory Label\\Medium' -and $r.Out -match 'S-1-5-32-544\s+Group used for deny only') ($r.Out -split "`n" | Select-String 'S-1-5-32-544|Mandatory')
$r = Run $p "--ps `"Set-Content '$data\rules.json' x`""; Check 'it can''t write the rules file' ($r.Code -ne 0 -and (Get-Content "$data\rules.json" -Raw) -match 'later') $r.Err
$ask = '$c = New-Object IO.Pipes.NamedPipeClientStream ''.'', ''pcbash'', ([IO.Pipes.PipeAccessRights]1180059), 0, 0, 0; $c.Connect(5000); $w = New-Object IO.StreamWriter $c; $w.Write(''{\"do\":\"set-rules\",\"rules\":{\"version\":1,\"apps\":[]}}'' + [char]10); $w.Flush(); (New-Object IO.StreamReader $c).ReadLine()'
$r = Run $p "--ps `"$ask`""; Check 'without administrator rights the rules stay' ($r.Out -match 'needs-admin') "$($r.Out) $($r.Err)"
$set = $ask -replace 'set-rules', 'set-mine' -replace '\\"rules\\":\{.*\}\}', '\"mine\":{\"seen\":5}}'
$r = Run $p "--ps `"$set`""; Check 'without administrator rights the own file can be changed' ($r.Out -match '"ok":true' -and (Ask '{"do":"mine"}').mine.seen -eq 5) "$($r.Out) $($r.Err)"
$r = Run $p "--ps `"Get-ChildItem '$data\users' -ErrorAction Stop`""; Check 'a user can''t look into the folder with everybody''s files' ($r.Code -ne 0 -and $r.Err -match 'denied' -and @(Get-ChildItem "$data\users\S-1-*.json").Count -eq 1) $r.Err
$r = Run $p '--ps "New-Object IO.Pipes.NamedPipeServerStream ''pcbash'', ''InOut'', 10"'; Check 'a user can''t make a pipe of the same name' ($r.Code -ne 0 -and $r.Err -match 'denied') $r.Err
$r = Run $p "write C:\Users\Public\t\a.txt"; Check 'write' ($r.Code -eq 0) "$($r.Out) $($r.Err)"
$r = Run $p "read C:\Windows\win.ini 1 1"; Check 'read' ($r.Code -eq 0 -and $r.Out) $r.Out
$r = Run $p 'echo hi'; Check 'without Git Bash it says so' ($r.Code -eq 2 -and $r.Err -match 'Git Bash is not installed') $r.Err
$l = Ask '{"do":"log","since":0}'
Check 'the commands are in the log' (@($l.lines | Where-Object part -eq 'command').Count -ge 8 -and $l.next -gt 8) "$(@($l.lines).Count) lines"
Get-Content (Get-ChildItem "$data\log\*.jsonl" | Select-Object -Last 1) | Select-Object -First 2

'--- run in sandbox'
$sh = New-Object -ComObject Shell.Application
Copy-Item C:\Windows\System32\cmd.exe C:\Users\Public\try.exe
$k = (New-Object -ComObject WScript.Shell).CreateShortcut('C:\Users\Public\try.lnk'); $k.TargetPath = 'C:\Users\Public\try.exe'; $k.Save()
foreach ($f in 'try.exe', 'try.lnk') { $v = @($sh.Namespace('C:\Users\Public').ParseName($f).Verbs() | Where-Object { $_.Name -replace '&' -eq 'Run in sandbox' }); Check "the menu of $f has it once" ($v.Count -eq 1) "$($v.Count)" }
foreach ($f in 'try.exe', 'try.lnk') {
  $r = Run "$dir\pcbash-sandbox.exe" "--quiet C:\Users\Public\$f"
  Check "$f is not started, because it can't be fenced in" ($r.Code -eq 1 -and $r.Err -match 'not started' -and -not (Get-Process try -ErrorAction SilentlyContinue)) $r.Err }
($sh.Namespace('C:\Users\Public').ParseName('try.exe').Verbs() | Where-Object { $_.Name -replace '&' -eq 'Run in sandbox' }).DoIt(); Start-Sleep 4
$w = Get-Process pcbash-sandbox -ErrorAction SilentlyContinue
Check 'clicked in the menu, it says so in a window' ($w.MainWindowTitle -eq 'Run in sandbox' -and -not (Get-Process try -ErrorAction SilentlyContinue)) $w.MainWindowTitle
$w | Stop-Process -Force

'--- once more over itself, then a restart of the service'
$r = Run $setup 'install --quiet'; Check 'installing again keeps the rules' ($r.Code -eq 0 -and (Ask '{"do":"rules"}').rules.later) "$($r.Code)"
$n = (Ask '{"do":"log","since":0,"max":5000}').next; Restart-Service pcbash-service; [void](Run $p 'list C:\Users')
Check 'the log''s numbers go on' ((Ask '{"do":"log","since":0,"max":5000}').next -eq $n + 1)
Stop-Process -Id (Get-CimInstance Win32_Service -Filter "Name='pcbash-service'").ProcessId -Force; Start-Sleep 8
Check 'killed, Windows starts it again' ((Get-Service pcbash-service).Status -eq 'Running')

'--- uninstall'
function Gone { -not (Get-Service pcbash-service -ErrorAction SilentlyContinue) -and -not (Test-Path "$dir\*") -and -not (Test-Path 'HKLM:\SOFTWARE\Classes\exefile\shell\pcbash') -and -not (Test-Path 'HKLM:\SOFTWARE\Classes\lnkfile\shell\pcbash') -and -not (Test-Path HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\pcbash) -and -not (Get-ItemProperty $run).pcbash -and -not (Get-Process pcbash* -ErrorAction SilentlyContinue) }
if ($tray) { Start-Process "$dir\pcbash-settings.exe" '--tray'; Start-Sleep 3 }   # it must be ended, not left behind
$r = Run "$dir\pcbash-setup.exe" 'uninstall --quiet'; $r.Out; foreach ($i in 1..12) { if (Gone) { break }; Start-Sleep 1 }
Check 'the installed setup takes all of it away, itself too' ((Gone) -and $r.Code -eq 0 -and -not (Test-Path $dir) -and -not (Test-Path $menu)) (Get-ChildItem $dir -ErrorAction SilentlyContinue)
Check 'the rules stay without --remove-data' (Test-Path "$data\rules.json")
[void](Run $setup 'install --quiet'); $r = Run $setup 'uninstall --quiet --remove-data'
Check 'with --remove-data they go too' ((Gone) -and $r.Code -eq 0 -and -not (Test-Path $data)) $r.Out
New-Item -ItemType Directory $data | Out-Null; icacls $data /setowner WDAGUtilityAccount | Out-Null
$r = Run $setup 'install --quiet'; Check 'a data folder that somebody else made is refused, and nothing stays' ($r.Code -eq 1 -and (Gone)) $r.Out
Remove-Item $data -Recurse -Force -ErrorAction SilentlyContinue   # else the next test in this sandbox can't install
$all = if ($tray) { 37 } else { 34 }   # a check that did not run is not a pass
if ($tries -ne $all) { $bad++; "ONLY $tries OF $all CHECKS RAN" }
"$tries tries, $bad wrong"
exit $bad
