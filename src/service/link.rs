//! "Run in sandbox" from Explorer: what a shortcut stands for, and asking the service to start it.
use super::win::{wide, why, Res};
use crate::protocol::{Client, Request, PIPE};
use std::ffi::c_void;
use std::ptr::null_mut;
use windows_sys::core::GUID;
use windows_sys::Win32::Foundation::LocalFree;
use windows_sys::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED};
use windows_sys::Win32::UI::Shell::CommandLineToArgvW;

type Call1 = unsafe extern "system" fn(*mut c_void) -> u32;
type Query = unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> i32;
type Load = unsafe extern "system" fn(*mut c_void, *const u16, u32) -> i32;
type GetPath = unsafe extern "system" fn(*mut c_void, *mut u16, i32, *mut c_void, u32) -> i32;
type GetText = unsafe extern "system" fn(*mut c_void, *mut u16, i32) -> i32;
type SetText = unsafe extern "system" fn(*mut c_void, *const u16) -> i32;
type Save = unsafe extern "system" fn(*mut c_void, *const u16, i32) -> i32;

const fn com(a: u32) -> GUID {
    GUID { data1: a, data2: 0, data3: 0, data4: [0xC0, 0, 0, 0, 0, 0, 0, 0x46] }
}

/// The `n`th function of a COM object.
unsafe fn f(o: *mut c_void, n: usize) -> *const c_void {
    *(*(o as *const *const *const c_void)).add(n)
}

fn until_0(b: &[u16]) -> String {
    String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(b.len())])
}

/// A shortcut's program and arguments.
pub fn target(lnk: &str) -> Res<(String, Vec<String>)> {
    unsafe {
        CoInitializeEx(null_mut(), COINIT_APARTMENTTHREADED as u32);
        let (mut link, mut file) = (null_mut(), null_mut());
        // IShellLinkW and its IPersistFile
        if CoCreateInstance(&com(0x0002_1401), null_mut(), CLSCTX_INPROC_SERVER, &com(0x0002_14F9), &mut link) < 0 {
            return Err(format!("{lnk}: Windows can't read shortcuts now"));
        }
        let mut read = || {
            if std::mem::transmute::<*const c_void, Query>(f(link, 0))(link, &com(0x0000_010B), &mut file) < 0 {
                return Err(format!("{lnk}: Windows can't read shortcuts now"));
            }
            if std::mem::transmute::<*const c_void, Load>(f(file, 5))(file, wide(lnk).as_ptr(), 0) < 0 {
                return Err(format!("{lnk} can't be read"));
            }
            let (mut path, mut args) = (vec![0u16; 32768], vec![0u16; 32768]);
            std::mem::transmute::<*const c_void, GetPath>(f(link, 3))(link, path.as_mut_ptr(), 32768, null_mut(), 0);
            std::mem::transmute::<*const c_void, GetText>(f(link, 10))(link, args.as_mut_ptr(), 32768);
            match until_0(&path) {
                p if p.is_empty() => Err(format!("{lnk} doesn't lead to a program file (apps from the Store have no such file)")),
                p => Ok((p, split(&until_0(&args))?)),
            }
        };
        let r = read();
        for o in [file, link].into_iter().filter(|o| !o.is_null()) {
            std::mem::transmute::<*const c_void, Call1>(f(o, 2))(o);
        }
        r
    }
}

/// Makes a shortcut to a program, for example in the Start menu.
pub fn make(lnk: &str, program: &str, about: &str) -> Res<()> {
    let failed = || format!("{lnk}: Windows could not make the shortcut");
    unsafe {
        CoInitializeEx(null_mut(), COINIT_APARTMENTTHREADED as u32);
        let (mut link, mut file) = (null_mut(), null_mut());
        if CoCreateInstance(&com(0x0002_1401), null_mut(), CLSCTX_INPROC_SERVER, &com(0x0002_14F9), &mut link) < 0 {
            return Err(failed());
        }
        let set = |n: usize, t: &str| std::mem::transmute::<*const c_void, SetText>(f(link, n))(link, wide(t).as_ptr()) >= 0;
        // SetPath, SetDescription, then IPersistFile::Save
        let ok = set(20, program) && set(7, about) && std::mem::transmute::<*const c_void, Query>(f(link, 0))(link, &com(0x0000_010B), &mut file) >= 0
            && std::mem::transmute::<*const c_void, Save>(f(file, 6))(file, wide(lnk).as_ptr(), 1) >= 0;
        for o in [file, link].into_iter().filter(|o| !o.is_null()) {
            std::mem::transmute::<*const c_void, Call1>(f(o, 2))(o);
        }
        if ok { Ok(()) } else { Err(failed()) }
    }
}

/// A line of arguments as the program would see them.
fn split(line: &str) -> Res<Vec<String>> {
    if line.trim().is_empty() {
        return Ok(vec![]);
    }
    unsafe {
        let mut n = 0;
        let p = CommandLineToArgvW(wide(&format!("x {line}")).as_ptr(), &mut n);
        if p.is_null() {
            return Err(why("the shortcut's arguments"));
        }
        let all = (1..n as usize).map(|i| {
            let t = *p.add(i);
            let n = (0..).take_while(|i| *t.add(*i) != 0).count();
            String::from_utf16_lossy(std::slice::from_raw_parts(t, n))
        }).collect();
        LocalFree(p.cast());
        Ok(all)
    }
}

/// Asks the service to start a program or a shortcut's program fenced in. Gives its number.
pub fn run_in_sandbox(what: &str, more: &[String]) -> Res<u64> {
    let (program, mut args) = if what.to_lowercase().ends_with(".lnk") { target(what)? } else { (what.to_string(), vec![]) };
    args.extend(more.iter().cloned());
    let v = Client::connect(PIPE)?.ask(&Request::Run { program, args, app: None })?;
    v["pid"].as_u64().ok_or("The Siyaji service gave no answer that makes sense.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shortcut_gives_its_program_and_arguments() {
        let l = std::env::temp_dir().join(format!("pcbash {}.lnk", std::process::id()));
        let l = l.to_str().unwrap();
        let make = format!("$s = (New-Object -ComObject WScript.Shell).CreateShortcut('{l}'); $s.TargetPath = \"$env:SystemRoot\\System32\\cmd.exe\"; $s.Arguments = '/k \"a b\" c'; $s.Save()");
        assert!(std::process::Command::new("powershell").args(["-NoProfile", "-Command", &make]).status().unwrap().success());
        let (p, a) = target(l).unwrap();
        std::fs::remove_file(l).unwrap();
        assert!(p.to_lowercase().ends_with("\\system32\\cmd.exe"), "{p}");
        assert_eq!(a, ["/k", "a b", "c"]);
        assert!(target("C:\\no-such.lnk").is_err());
    }

    #[test]
    fn a_shortcut_that_is_made_leads_to_its_program() {
        let l = std::env::temp_dir().join(format!("pcbash made {}.lnk", std::process::id()));
        let l = l.to_str().unwrap();
        make(l, "C:\\Windows\\System32\\cmd.exe", "made-up").unwrap();
        let (p, a) = target(l).unwrap();
        std::fs::remove_file(l).unwrap();
        assert!(p.to_lowercase() == "c:\\windows\\system32\\cmd.exe" && a.is_empty(), "{p} {a:?}");
        assert!(make("C:\\no-such-folder\\x.lnk", "C:\\Windows\\System32\\cmd.exe", "").is_err());
    }
}
