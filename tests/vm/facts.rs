//! For tests/vm/facts.ps1: asks Windows for facts about the PC in different ways. One question per line of output: "WHAT KEY > VALUE: there|refused|missing|error N".
//!   ask read KEY VALUE     one value          ask open KEY       only opens it
//!   ask values KEY         lists its values   ask keys KEY       lists its keys
//!   ask multi KEY VALUE    several at once    ask link KEY VALUE through a link of its own
//!   ask parent KEY VALUE   opens the key above it, and from there this one
//!   ask run PROGRAM ARGS...                   starts a program and waits; "started N" with its answer, or why not
//!   ask speed N            opens and reads a harmless value N times: microseconds each
//! KEY: HKLM\... or HKCU\...
use std::ptr::{null, null_mut};
use windows_sys::Win32::System::Registry::*;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

fn split(key: &str) -> (HKEY, &str) {
    let (root, rest) = key.split_once('\\').unwrap();
    (if root == "HKCU" { HKEY_CURRENT_USER } else { HKEY_LOCAL_MACHINE }, rest)
}

fn word(e: u32) -> String {
    match e {
        0 | 234 => "there".into(), // 234: there is more
        5 => "refused".into(),
        2 | 259 => "missing".into(),
        e => format!("error {e}"),
    }
}

fn open(root: HKEY, key: &str, access: u32) -> Result<HKEY, u32> {
    let mut h = null_mut();
    match unsafe { RegOpenKeyExW(root, wide(key).as_ptr(), 0, access, &mut h) } {
        0 => Ok(h),
        e => Err(e),
    }
}

fn read(h: HKEY, value: &str) -> u32 {
    let (mut b, mut n) = ([0u8; 4096], 4096);
    unsafe { RegQueryValueExW(h, wide(value).as_ptr(), null(), null_mut(), b.as_mut_ptr(), &mut n) }
}

fn ask(what: &str, key: &str, value: &str) -> Result<(), u32> {
    let (root, rest) = split(key);
    let ok = |e: u32| if e == 0 || e == 234 { Ok(()) } else { Err(e) };
    let (mut name, mut n) = ([0u16; 512], 512);
    unsafe {
        match what {
            "open" => open(root, rest, KEY_READ).map(|_| ()),
            "read" => ok(read(open(root, rest, KEY_QUERY_VALUE)?, value)),
            "values" => ok(RegEnumValueW(open(root, rest, KEY_READ)?, 0, name.as_mut_ptr(), &mut n, null(), null_mut(), null_mut(), null_mut())),
            "keys" => ok(RegEnumKeyExW(open(root, rest, KEY_READ)?, 0, name.as_mut_ptr(), &mut n, null(), null_mut(), null_mut(), null_mut())),
            "multi" => {
                let (v, mut b, mut size) = (wide(value), [0u16; 2048], 4096);
                let mut one = VALENTW { ve_valuename: v.as_ptr() as *mut u16, ve_valuelen: 0, ve_valueptr: 0, ve_type: 0 };
                ok(RegQueryMultipleValuesW(open(root, rest, KEY_READ)?, &mut one, 1, b.as_mut_ptr(), &mut size))
            }
            "parent" => {
                let (up, last) = rest.rsplit_once('\\').unwrap();
                ok(read(open(open(root, up, KEY_READ)?, last, KEY_QUERY_VALUE)?, value))
            }
            "link" => {
                // a key that leads to the other one. From the user's own part Windows follows no link into the PC's part, so this needs an administrator
                let (mut h, own) = (null_mut(), format!("SOFTWARE\\SiyajiLink{}", std::process::id()));
                let e = RegCreateKeyExW(HKEY_LOCAL_MACHINE, wide(&own).as_ptr(), 0, null(), REG_OPTION_VOLATILE | REG_OPTION_CREATE_LINK, KEY_ALL_ACCESS, null(), &mut h, null_mut());
                if e != 0 {
                    return Err(10_000 + e);
                }
                let to: Vec<u16> = format!("\\REGISTRY\\MACHINE\\{rest}").encode_utf16().collect();
                let e = RegSetValueExW(h, wide("SymbolicLinkValue").as_ptr(), 0, REG_LINK, to.as_ptr().cast(), to.len() as u32 * 2);
                if e != 0 {
                    return Err(20_000 + e);
                }
                ok(read(open(HKEY_LOCAL_MACHINE, &own, KEY_QUERY_VALUE)?, value))
            }
            _ => Err(87),
        }
    }
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let a: Vec<&str> = a.iter().map(String::as_str).collect();
    match a[..] {
        ["run", program, ref args @ ..] => match std::process::Command::new(program).args(args).status() {
            Ok(s) => println!("started {}", s.code().unwrap_or(-1)),
            Err(e) => println!("{}", if e.raw_os_error() == Some(5) { "refused".into() } else { e.to_string() }),
        },
        ["speed", n] => {
            let n: u32 = n.parse().unwrap();
            let t = std::time::Instant::now();
            for _ in 0..n {
                let h = open(HKEY_LOCAL_MACHINE, "SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion", KEY_QUERY_VALUE).unwrap();
                assert_eq!(read(h, "CurrentBuild"), 0);
                unsafe { RegCloseKey(h) };
            }
            println!("{:.1}", t.elapsed().as_micros() as f64 / n as f64);
        }
        [what, key] => println!("{what} {key}: {}", ask(what, key, "").map_or_else(word, |_| "there".into())),
        [what, key, value] => println!("{what} {key} > {value}: {}", ask(what, key, value).map_or_else(word, |_| "there".into())),
        _ => std::process::exit(2),
    }
}
