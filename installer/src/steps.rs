//! What installing and removing do, step by step.
use crate::sys::{self, New, Val};
use crate::driver;
use pcbash::filter::Res;
use pcbash::protocol::{Client, Request, Status, PIPE};
use pcbash::service::{host::SERVICE, link};
use std::path::{Path, PathBuf};
use windows_sys::Win32::System::Services::{SERVICE_AUTO_START, SERVICE_WIN32_OWN_PROCESS};

include!(concat!(env!("OUT_DIR"), "/files.rs"));

const SETUP: &str = "pcbash-setup.exe";
/// Explorer's menu for programs and for shortcuts
const MENUS: [&str; 2] = ["SOFTWARE\\Classes\\exefile\\shell\\pcbash", "SOFTWARE\\Classes\\lnkfile\\shell\\pcbash"];
/// What Windows starts when somebody signs in: the tray icon
const SIGN_IN: &str = "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Run";
const SETTINGS: &str = "pcbash-settings.exe";
const LIST: &str = "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\pcbash";

fn from_windows(name: &str, default: &str) -> PathBuf {
    std::env::var(name).unwrap_or(default.into()).into()
}
fn programs() -> PathBuf {
    from_windows("ProgramW6432", "C:\\Program Files").join("pcbash")
}
fn data() -> PathBuf {
    from_windows("ProgramData", "C:\\ProgramData").join("pcbash")
}

pub fn has_data() -> bool {
    data().is_dir()
}

pub fn install() -> Res<String> {
    if PROGRAMS.len() < 3 {
        return Err("The programs are not in this setup. Build it with installer\\build.ps1.".into());
    }
    let first = !sys::exists(SERVICE);
    go().map_err(|e| {
        if first {
            let _ = uninstall(false); // nothing half installed stays
        }
        format!("Siyaji was not installed: {e}")
    })
}

/// Siyaji in everybody's Start menu.
fn start_menu() -> PathBuf {
    from_windows("ProgramData", "C:\\ProgramData").join("Microsoft\\Windows\\Start Menu\\Programs\\Siyaji.lnk")
}

/// After the setup, for the person in front of it: Explorer opens the window, so that it doesn't get the setup's administrator rights. It
/// starts the icon next to the clock too.
pub fn open_window() {
    if start_menu().is_file() {
        let _ = std::process::Command::new(from_windows("SystemRoot", "C:\\Windows").join("explorer.exe")).arg(start_menu()).spawn();
    }
}

fn go() -> Res<String> {
    let (dir, data) = (programs(), data());
    if data.exists() && !sys::is_ours(&data) {
        return Err(format!("{} is there already and was not made by an administrator. Look at it, rename it, and try again.", data.display()));
    }
    sys::stop(SERVICE)?;
    sys::end_all(&dir.join(SETTINGS)); // the tray icon; it comes back at the next sign-in
    let made = |p: &Path| std::fs::create_dir_all(p).map_err(|e| format!("{}: {e}", p.display()));
    made(&dir)?;
    for (name, bytes) in PROGRAMS {
        sys::put(&dir.join(name), bytes)?;
    }
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    if me != dir.join(SETUP) {
        sys::put(&dir.join(SETUP), &std::fs::read(&me).map_err(|e| e.to_string())?)?;
    }
    made(&data)?;
    sys::protect(&data)?;
    made(&data.join("log"))?;

    let filter = DRIVER.ok_or("the file filter is not in this setup.".to_string()).and_then(|d| driver::install(d, &dir));
    let path = |name: &str| dir.join(name).to_string_lossy().into_owned();
    sys::create(&New { name: SERVICE, title: "Siyaji", kind: SERVICE_WIN32_OWN_PROCESS, start: SERVICE_AUTO_START, path: &format!("\"{}\"", path("pcbash-service.exe")), group: "", needs: "" })?;
    sys::describe(SERVICE, "Gives Siyaji's rules to its file filter and writes its log. Without it, no app is kept away from your files.")?;
    for m in MENUS {
        sys::set(m, "", Val::Text("Run in sandbox"))?;
        sys::set(m, "Icon", Val::Text(&path("pcbash-sandbox.exe")))?;
        sys::set(&format!("{m}\\command"), "", Val::Text(&format!("\"{}\" \"%1\"", path("pcbash-sandbox.exe"))))?;
    }
    if PROGRAMS.iter().any(|p| p.0 == SETTINGS) {
        sys::set(SIGN_IN, "pcbash", Val::Text(&format!("\"{}\" --tray", path(SETTINGS))))?;
        link::make(&start_menu().to_string_lossy(), &path(SETTINGS), "What your apps may open")?;
    }
    let remove = format!("\"{}\" uninstall", path(SETUP));
    for (k, v) in [("DisplayName", "Siyaji"), ("DisplayVersion", env!("CARGO_PKG_VERSION")), ("Publisher", "Siyaji contributors"), ("InstallLocation", &dir.to_string_lossy()),
        ("DisplayIcon", &path("pcbash-service.exe")), ("UninstallString", &remove), ("QuietUninstallString", &format!("{remove} --quiet"))] {
        sys::set(LIST, k, Val::Text(v))?;
    }
    for k in ["NoModify", "NoRepair"] {
        sys::set(LIST, k, Val::Number(1))?;
    }
    sys::tell_explorer();
    sys::start(SERVICE)?;

    let status = Status::from_json(&Client::connect(PIPE)?.ask(&Request::Status)?);
    if status.loaded() {
        return Ok("Siyaji is installed. Files are protected for the apps that you add.".into());
    }
    let reason = match filter {
        Err(e) => e, // it was left out
        Ok(()) => {
            driver::uninstall()?; // Windows had the last word
            status.filter.trim_start_matches("Files are not protected: ").to_string()
        }
    };
    Ok(format!("Siyaji is installed, but FILES ARE NOT PROTECTED YET: {reason}\n\nNo app is kept away from your files, and \"Run in sandbox\" starts nothing until the file filter is there."))
}

pub fn uninstall(with_data: bool) -> Res<String> {
    let (dir, data) = (programs(), data());
    let mut wrong = vec![];
    let mut step = |r: Res<()>| wrong.extend(r.err());
    for m in MENUS {
        step(sys::unset(m));
    }
    step(sys::unset_value(SIGN_IN, "pcbash"));
    step(sys::remove(&start_menu()));
    sys::end_all(&dir.join(SETTINGS));
    sys::tell_explorer();
    step(sys::stop(SERVICE));
    step(sys::delete(SERVICE));
    step(driver::uninstall());
    for (name, _) in PROGRAMS {
        step(sys::remove(&dir.join(name)));
    }
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    let inside = me == dir.join(SETUP);
    if !inside {
        step(sys::remove(&dir.join(SETUP)));
        if std::fs::remove_dir(&dir).is_err() && dir.exists() {
            sys::at_restart(&dir); // a program that still runs was moved aside in it
        }
    }
    let mut kept = String::new();
    if with_data {
        step(remove_data(&data));
    } else if data.is_dir() {
        kept = format!("\n\nThe rules, the log and the settings are still in {}.", data.display());
    }
    step(sys::unset(LIST));
    if !wrong.is_empty() {
        return Err(format!("Siyaji was not removed completely:\n{}", wrong.join("\n")));
    }
    if inside {
        sys::at_restart(&dir);
        after_me(&me, &dir)?;
    }
    Ok(format!("Siyaji is removed.{kept}"))
}

/// Only what pcbash made; a folder with something else in it stays.
fn remove_data(d: &Path) -> Res<()> {
    if !d.exists() {
        return Ok(());
    }
    if !sys::is_ours(d) {
        return Err(format!("{} was not made by an administrator; it was left alone", d.display()));
    }
    for f in ["rules.json", "rules.json.new", "facts.json", "facts.json.new", "facts.unreadable"] {
        sys::remove(&d.join(f))?;
    }
    for f in std::fs::read_dir(d.join("log")).into_iter().flatten().flatten().map(|f| f.path()).filter(|f| f.extension().is_some_and(|x| x == "jsonl")) {
        sys::remove(&f)?;
    }
    // each user's own small file: users\S-1-....json
    for f in std::fs::read_dir(d.join("users")).into_iter().flatten().flatten().map(|f| f.path()) {
        let name = f.file_name().unwrap_or_default().to_string_lossy();
        if name.starts_with("S-1-") && (name.ends_with(".json") || name.ends_with(".json.new")) {
            sys::remove(&f)?;
        }
    }
    let _ = std::fs::remove_dir(d.join("users"));
    let _ = std::fs::remove_dir(d.join("log"));
    std::fs::remove_dir(d).map_err(|_| format!("{} has other files in it and stays", d.display()))
}

/// A running program can't delete itself: Windows' command line does it a moment later.
fn after_me(me: &Path, dir: &Path) -> Res<()> {
    use std::os::windows::process::CommandExt;
    let sys = from_windows("SystemRoot", "C:\\Windows").join("System32");
    let (ping, me, dir) = (sys.join("ping.exe"), me.display(), dir.display());
    let line = format!("/d /c \"for /l %i in (1,1,30) do @if exist \"{me}\" (\"{}\" -n 2 127.0.0.1 >nul & del /q \"{me}\" 2>nul) & rd \"{dir}\"\"", ping.display());
    std::process::Command::new(sys.join("cmd.exe")).raw_arg(line).current_dir(&sys).creation_flags(0x0800_0000).spawn().map(|_| ()).map_err(|e| e.to_string())
}
