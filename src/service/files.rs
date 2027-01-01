//! What the `pcbash` command does once the service has started it outside the filter: a command line, or reading and changing files.
use super::win::Res;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;

pub const USAGE: &str = "pcbash: lets an AI agent behind the filter work on your projects. Everything it does is written into pcbash's log.

  pcbash COMMAND...                 runs it with Git Bash        pcbash \"cargo test | tail -5\"
  pcbash --ps COMMAND...            runs it with PowerShell      pcbash --ps \"Get-ChildItem\"
  pcbash -c COMMAND...              Git Bash, also when the command is called read, write, edit, search or list
  pcbash --dir FOLDER ...           in this folder (first)       pcbash --dir C:\\project git status
  pcbash read FILE [LINE [COUNT]]   the file, or COUNT lines from LINE on
  pcbash write FILE                 writes what comes in as its input
  pcbash edit FILE OLD NEW [--all]  replaces a text that is there once, or every one of them
  pcbash search TEXT [PATH] [-i]    lines with this text; -i: capitals don't matter
  pcbash list [FOLDER]              what is in it
It runs as you, without administrator rights, in the folder you are in.";

/// `args` without the program's name. Gives the exit code.
pub fn run(dir: &str, args: &[String], input: &mut dyn Read, out: &mut dyn Write) -> Res<i32> {
    let dir = PathBuf::from(dir);
    if !dir.is_dir() {
        return Err(format!("{} is not a folder", dir.display()));
    }
    let a: Vec<&str> = args.iter().map(String::as_str).collect();
    let at = |p: &str| dir.join(p);
    let said = |e: std::io::Error| e.to_string();
    match a[..] {
        ["--ps", ref c @ ..] if !c.is_empty() => shell(&dir, &powershell(), &["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", &ps(&c.join(" "))]),
        ["-c", ref c @ ..] if !c.is_empty() => shell(&dir, &bash()?, &["-c", &c.join(" ")]),
        ["read", f] => read(&at(f), None, out),
        ["read", f, from] => read(&at(f), Some((number(from)?, usize::MAX)), out),
        ["read", f, from, count] => read(&at(f), Some((number(from)?, number(count)?)), out),
        ["write", f] => {
            let (f, mut b) = (at(f), vec![]);
            input.read_to_end(&mut b).map_err(said)?;
            if let Some(d) = f.parent() {
                fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
            }
            fs::write(&f, &b).map_err(|e| format!("{}: {e}", f.display()))?;
            writeln!(out, "{}: {} bytes", f.display(), b.len()).map_err(said)?;
            Ok(0)
        }
        ["edit", f, old, new] => edit(&at(f), old, new, false, out),
        ["edit", f, old, new, "--all"] | ["edit", f, "--all", old, new] => edit(&at(f), old, new, true, out),
        ["list"] => list(&dir, out),
        ["list", d] => list(&at(d), out),
        ["search", ref more @ ..] => {
            let any_case = more.contains(&"-i");
            match more.iter().filter(|x| **x != "-i").collect::<Vec<_>>()[..] {
                [t] if !t.is_empty() => search(&dir, t, any_case, out),
                [t, p] if !t.is_empty() => search(&at(p), t, any_case, out),
                _ => Err("usage: pcbash search TEXT [PATH] [-i]".into()),
            }
        }
        ["read" | "write" | "edit" | "list" | "--ps" | "-c", ..] | [] => Err(USAGE.into()),
        _ => shell(&dir, &bash()?, &["-c", &a.join(" ")]),
    }
}

fn number(t: &str) -> Res<usize> {
    t.parse().ok().filter(|n| *n > 0).ok_or(format!("{t} is not a line number"))
}

// ---------------------------------------------------------------- command lines

fn shell(dir: &Path, exe: &Path, args: &[&str]) -> Res<i32> {
    let s = Command::new(exe).args(args).current_dir(dir).status().map_err(|e| format!("{}: {e}", exe.display()))?;
    Ok(s.code().unwrap_or(1))
}

fn from_env(name: &str, more: &str) -> Option<PathBuf> {
    std::env::var_os(name).map(|d| Path::new(&d).join(more))
}

fn bash() -> Res<PathBuf> {
    let git = std::env::var_os("PATH").and_then(|p| std::env::split_paths(&p).find(|d| d.join("git.exe").is_file() && d.ends_with("cmd"))).and_then(|d| Some(d.parent()?.join("bin\\bash.exe")));
    [from_env("ProgramFiles", "Git\\bin\\bash.exe"), from_env("LOCALAPPDATA", "Programs\\Git\\bin\\bash.exe"), git]
        .into_iter().flatten().find(|p| p.is_file()).ok_or("Git Bash is not installed (Git for Windows). PowerShell works: pcbash --ps COMMAND".into())
}

fn powershell() -> PathBuf {
    let new = from_env("ProgramFiles", "PowerShell\\7\\pwsh.exe").filter(|p| p.is_file());
    new.or_else(|| from_env("SystemRoot", "System32\\WindowsPowerShell\\v1.0\\powershell.exe")).unwrap_or("powershell.exe".into())
}

/// UTF-8, and the exit code of the command.
fn ps(c: &str) -> String {
    format!("[Console]::OutputEncoding = New-Object Text.UTF8Encoding $false\n$global:LASTEXITCODE = 0\n{c}\n$pcbashOk = $?; if ($LASTEXITCODE) {{ exit $LASTEXITCODE }}; if (-not $pcbashOk) {{ exit 1 }}")
}

// ---------------------------------------------------------------- files

fn bytes(f: &Path) -> Res<Vec<u8>> {
    fs::read(f).map_err(|e| format!("{}: {e}", f.display()))
}

fn read(f: &Path, part: Option<(usize, usize)>, out: &mut dyn Write) -> Res<i32> {
    let b = bytes(f)?;
    match part {
        None => out.write_all(&b),
        Some((from, count)) => b.split_inclusive(|c| *c == b'\n').skip(from - 1).take(count).try_for_each(|l| out.write_all(l)),
    }.map_err(|e| e.to_string())?;
    Ok(0)
}

fn edit(f: &Path, old: &str, new: &str, all: bool, out: &mut dyn Write) -> Res<i32> {
    let t = String::from_utf8(bytes(f)?).map_err(|_| format!("{} is not a UTF-8 text", f.display()))?;
    let (mut old, mut new) = (old.to_string(), new.to_string());
    if t.contains("\r\n") && !t.contains(&old) {
        // the file has Windows' line ends, the caller wrote plain ones
        (old, new) = (old.replace("\r\n", "\n").replace('\n', "\r\n"), new.replace("\r\n", "\n").replace('\n', "\r\n"));
    }
    match if old.is_empty() { 0 } else { t.matches(&old).count() } {
        0 => Err(format!("{}: the text is not in it; nothing was changed", f.display())),
        n if n > 1 && !all => Err(format!("{}: the text is in it {n} times; give more of it, or --all. Nothing was changed", f.display())),
        n => {
            fs::write(f, t.replace(&old, &new)).map_err(|e| format!("{}: {e}", f.display()))?;
            writeln!(out, "{}: {n} changed", f.display()).map_err(|e| e.to_string())?;
            Ok(0)
        }
    }
}

fn entries(d: &Path) -> Res<Vec<fs::DirEntry>> {
    let mut e: Vec<_> = fs::read_dir(d).map_err(|e| format!("{}: {e}", d.display()))?.flatten().collect();
    e.sort_by_key(|e| e.file_name().to_string_lossy().to_lowercase());
    Ok(e)
}

fn list(d: &Path, out: &mut dyn Write) -> Res<i32> {
    for e in entries(d)? {
        let name = e.file_name();
        match e.metadata() {
            Ok(m) if m.is_dir() => writeln!(out, "{:>12}  {}\\", "", name.to_string_lossy()),
            m => writeln!(out, "{:>12}  {}", m.map_or(0, |m| m.len()), name.to_string_lossy()),
        }.map_err(|e| e.to_string())?;
    }
    Ok(0)
}

const MOST: usize = 1000;

/// Like grep: 0 found, 1 nothing found. Skips .git, links and files that are not text.
fn search(at: &Path, t: &str, any_case: bool, out: &mut dyn Write) -> Res<i32> {
    let want = if any_case { t.to_lowercase() } else { t.to_string() };
    let (mut todo, mut found) = (vec![at.to_path_buf()], 0);
    if !at.exists() {
        return Err(format!("{}: not there", at.display()));
    }
    while let Some(p) = todo.pop() {
        if p.is_dir() {
            let Ok(all) = entries(&p) else { continue };
            todo.extend(all.iter().rev().filter(|e| e.file_name() != ".git" && e.file_type().is_ok_and(|t| !t.is_symlink())).map(|e| e.path()));
            continue;
        }
        if fs::metadata(&p).is_ok_and(|m| m.len() > 20_000_000) {
            continue;
        }
        let Ok(b) = fs::read(&p) else { continue };
        if b[..b.len().min(8000)].contains(&0) {
            continue;
        }
        for (n, l) in String::from_utf8_lossy(&b).lines().enumerate() {
            if if any_case { l.to_lowercase().contains(&want) } else { l.contains(&want) } {
                found += 1;
                if found > MOST {
                    writeln!(out, "... more than {MOST}; search for more of the text, or in one folder").map_err(|e| e.to_string())?;
                    return Ok(0);
                }
                writeln!(out, "{}:{}: {}", p.display(), n + 1, l.chars().take(400).collect::<String>()).map_err(|e| e.to_string())?;
            }
        }
    }
    Ok((found == 0) as i32)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn go(d: &Path, args: &[&str], input: &str) -> Res<(i32, String)> {
        let mut out = vec![];
        let a: Vec<String> = args.iter().map(|x| x.to_string()).collect();
        run(d.to_str().unwrap(), &a, &mut input.as_bytes(), &mut out).map(|c| (c, String::from_utf8(out).unwrap()))
    }

    #[test]
    fn files_can_be_worked_on() {
        let d = std::env::temp_dir().join(format!("pcbash files {}", std::process::id()));
        fs::create_dir_all(d.join(".git")).unwrap();
        go(&d, &["write", "new folder\\a.txt"], "one\r\ntwo\r\nTwo\r\n").unwrap();
        fs::write(d.join(".git\\x"), "two").unwrap();
        assert_eq!(go(&d, &["read", "new folder\\a.txt", "2", "1"], "").unwrap().1, "two\r\n");
        assert_eq!(go(&d, &["read", "new folder\\a.txt"], "").unwrap().1, "one\r\ntwo\r\nTwo\r\n");
        let (code, t) = go(&d, &["search", "two"], "").unwrap();
        assert!(code == 0 && t.lines().count() == 1 && t.contains("a.txt:2: two"), "{t}");
        assert_eq!(go(&d, &["search", "two", ".", "-i"], "").unwrap().1.lines().count(), 2);
        assert_eq!(go(&d, &["search", "three"], "").unwrap().0, 1);
        go(&d, &["edit", "new folder\\a.txt", "one\ntwo", "1\n2"], "").unwrap();
        assert_eq!(fs::read_to_string(d.join("new folder\\a.txt")).unwrap(), "1\r\n2\r\nTwo\r\n");
        assert!(go(&d, &["edit", "new folder\\a.txt", "\r\n", "x"], "").is_err(), "three times, not once");
        assert!(go(&d, &["edit", "new folder\\a.txt", "", "x"], "").is_err());
        assert!(go(&d, &["list"], "").unwrap().1.contains("new folder\\"));
        for bad in [&["read"][..], &["read", "no"], &["write"], &["read", "new folder\\a.txt", "0"], &[]] {
            assert!(go(&d, bad, "").is_err(), "{bad:?}");
        }
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn commands_give_their_exit_code() {
        let d = std::env::temp_dir();
        assert_eq!(go(&d, &["--ps", "exit 7"], "").unwrap().0, 7);
        assert_eq!(go(&d, &["--ps", "cmd /c exit 5"], "").unwrap().0, 5);
        assert_eq!(go(&d, &["--ps", "$null = 1"], "").unwrap().0, 0);
        if bash().is_ok() {
            assert_eq!(go(&d, &["exit 6"], "").unwrap().0, 6);
            assert_eq!(go(&d, &["-c", "test", "-d", "."], "").unwrap().0, 0);
        }
    }
}
