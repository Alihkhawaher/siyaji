//! pcbash-setup install | uninstall [--remove-data] [--quiet]. Without a word it asks whether to install.
//! It asks for administrator rights once. It never turns on test mode and never touches Secure Boot or BitLocker.
#![windows_subsystem = "windows"]
mod driver;
mod steps;
mod sys;

use pcbash::filter::Res;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

fn main() {
    let mut a: Vec<String> = std::env::args().skip(1).collect();
    let mut flag = |f: &str| {
        let n = a.len();
        a.retain(|x| x != f);
        a.len() != n
    };
    let (quiet, data) = (flag("--quiet"), flag("--remove-data"));
    let what = match a.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["install"] => "install",
        ["uninstall"] => "uninstall",
        [] if !quiet && sys::ask("Install Siyaji on this PC?\n\nIt closes your files to the apps that you choose. It lowers the risk; it is not full protection.", MB_YESNO | MB_ICONQUESTION) == IDYES => "install",
        [] if !quiet => return,
        _ => return end(quiet, Err("usage: pcbash-setup install | uninstall [--remove-data] [--quiet]".into())),
    };
    if !sys::is_admin() {
        let mut again = vec![what];
        again.extend(quiet.then_some("--quiet"));
        again.extend(data.then_some("--remove-data"));
        match sys::again_as_admin(&again.join(" ")) {
            Ok(code) => std::process::exit(code),
            Err(e) => return end(quiet, Err(e)),
        }
    }
    let r = if what == "install" { steps::install() } else { uninstall(quiet, data) };
    if what == "install" && !quiet && r.is_ok() {
        end_then(r, steps::open_window);
    }
    end(quiet, r);
}

fn uninstall(quiet: bool, mut data: bool) -> Res<String> {
    if !quiet {
        if sys::ask("Remove Siyaji from this PC?\n\nThe apps in its list can open your files again.", MB_YESNO | MB_ICONQUESTION) != IDYES {
            return Ok(String::new());
        }
        if !data && steps::has_data() {
            // "No" is what Enter does
            data = sys::ask("Also delete the rules, the log and everyone's own Siyaji settings?\n\nThis is for all users of this PC and can't be undone. \"No\" keeps them in C:\\ProgramData\\pcbash for the next time.", MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2) == IDYES;
        }
    }
    steps::uninstall(data)
}

/// Says how it went in a window, and does one thing when that is closed.
fn end_then(r: Res<String>, then: fn()) -> ! {
    if let Ok(t) = &r {
        sys::ask(&format!("{t}\n\nYou find Siyaji in the Start menu."), MB_ICONINFORMATION);
    }
    then();
    std::process::exit(0);
}

fn end(quiet: bool, r: Res<String>) {
    let (text, code) = match r {
        Ok(t) => (t, 0),
        Err(e) => (e, 1),
    };
    if quiet {
        println!("{text}");
    } else if !text.is_empty() {
        sys::ask(&text, if code == 0 { MB_ICONINFORMATION } else { MB_ICONERROR });
    }
    std::process::exit(code);
}
