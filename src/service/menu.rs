//! pcbash-sandbox PROGRAM.exe or SHORTCUT.lnk: "Run in sandbox" in Explorer's right-click menu. Says it in a window when it can't.
#![windows_subsystem = "windows"]
use pcbash::filter::wide;
use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONWARNING, MB_SETFOREGROUND};

fn main() {
    let a: Vec<String> = std::env::args_os().skip(1).map(|x| x.to_string_lossy().into_owned()).collect();
    // for tests: says it on the error output instead
    let quiet = a.first().is_some_and(|x| x == "--quiet");
    let a = &a[quiet as usize..];
    let r = match a {
        [] => Err("usage: pcbash-sandbox PROGRAM.exe".into()),
        [what, more @ ..] => pcbash::service::link::run_in_sandbox(what, more),
    };
    match r {
        Ok(pid) if quiet => println!("{pid}"),
        Ok(_) => {}
        Err(e) => {
            if quiet {
                eprintln!("{e}");
            } else {
                unsafe { MessageBoxW(std::ptr::null_mut(), wide(&e).as_ptr(), wide("Run in sandbox").as_ptr(), MB_ICONWARNING | MB_SETFOREGROUND) };
            }
            std::process::exit(1);
        }
    }
}
