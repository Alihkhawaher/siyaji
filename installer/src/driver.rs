//! The file filter: installed only if Windows will load it. Otherwise everything else is installed, and the user is told.
use crate::sys::{self, Val};
use pcbash::filter::{wide, Res};
use pcbash::service::host::{unload_driver, DRIVER};
use std::ffi::c_void;
use std::mem::{size_of, zeroed};
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
use windows_sys::Win32::Security::Cryptography::{CertGetNameStringW, CERT_NAME_SIMPLE_DISPLAY_TYPE};
use windows_sys::Win32::Security::WinTrust::*;
use windows_sys::Win32::System::Services::{SERVICE_DEMAND_START, SERVICE_FILE_SYSTEM_DRIVER};

const KEY: &str = "SYSTEM\\CurrentControlSet\\Services\\pcbash\\Instances";
/// For tests. A release needs its own number from Microsoft.
const ALTITUDE: &str = "370031";

#[link(name = "ntdll", kind = "raw-dylib")]
extern "system" {
    fn NtQuerySystemInformation(what: u32, out: *mut c_void, size: u32, got: *mut u32) -> i32;
}

/// Does Windows run in test mode (bcdedit -set TESTSIGNING ON, and a restart)? Only looked at, never changed.
pub fn test_mode() -> bool {
    let mut v = [8u32, 0]; // its size, the options; 0x2: test signed drivers may load
    unsafe { NtQuerySystemInformation(103, v.as_mut_ptr().cast(), 8, null_mut()) >= 0 && v[1] & 2 != 0 }
}

/// Is the file signed, does Windows trust the signature, and who signed it?
pub fn signature(f: &Path) -> (bool, bool, String) {
    unsafe {
        let name = wide(&f.to_string_lossy());
        let mut file: WINTRUST_FILE_INFO = zeroed();
        file.cbStruct = size_of::<WINTRUST_FILE_INFO>() as u32;
        file.pcwszFilePath = name.as_ptr();
        let mut d: WINTRUST_DATA = zeroed();
        d.cbStruct = size_of::<WINTRUST_DATA>() as u32;
        (d.dwUIChoice, d.fdwRevocationChecks, d.dwUnionChoice, d.dwStateAction) = (WTD_UI_NONE, WTD_REVOKE_NONE, WTD_CHOICE_FILE, WTD_STATEACTION_VERIFY);
        d.Anonymous.pFile = &mut file;
        let mut how = WINTRUST_ACTION_GENERIC_VERIFY_V2;
        let r = WinVerifyTrust(INVALID_HANDLE_VALUE, &mut how, (&mut d as *mut WINTRUST_DATA).cast());
        let mut who = String::new();
        let p = WTHelperProvDataFromStateData(d.hWVTStateData);
        let s = if p.is_null() { null_mut() } else { WTHelperGetProvSignerFromChain(p, 0, 0, 0) };
        let c = if s.is_null() { null_mut() } else { WTHelperGetProvCertFromChain(s, 0) };
        if !c.is_null() {
            let mut b = [0u16; 256];
            let n = CertGetNameStringW((*c).pCert, CERT_NAME_SIMPLE_DISPLAY_TYPE, 0, null(), b.as_mut_ptr(), 256);
            who = String::from_utf16_lossy(&b[..(n as usize).saturating_sub(1)]);
        }
        d.dwStateAction = WTD_STATEACTION_CLOSE;
        WinVerifyTrust(INVALID_HANDLE_VALUE, &mut how, (&mut d as *mut WINTRUST_DATA).cast());
        (!who.is_empty(), r == 0, who)
    }
}

/// Will Windows load it? In plain words why not.
pub fn loadable(f: &Path) -> Res<()> {
    let (signed, trusted, who) = signature(f);
    decide(signed, trusted, &who, test_mode())
}

fn decide(signed: bool, trusted: bool, who: &str, test_mode: bool) -> Res<()> {
    if trusted && who == "Microsoft Windows Hardware Compatibility Publisher" || signed && test_mode {
        return Ok(());
    }
    Err(if !signed { "this version's file filter is not signed, and Windows loads only signed ones." } else { "this version's file filter is not signed by Microsoft. Windows loads it only in its test mode, which is off. Beta testers: switch test mode on, restart, and run this setup again. How: https://github.com/Alihkhawaher/siyaji#for-beta-testers" }.into())
}

fn file() -> PathBuf {
    PathBuf::from(std::env::var("SystemRoot").unwrap_or("C:\\Windows".into())).join("System32\\drivers\\pcbash.sys")
}

/// `folder`: the program folder, where only administrators may write.
pub fn install(bytes: &[u8], folder: &Path) -> Res<()> {
    let look = folder.join("pcbash.sys");
    std::fs::write(&look, bytes).map_err(|e| format!("{}: {e}", look.display()))?;
    let ok = loadable(&look);
    let _ = std::fs::remove_file(&look);
    ok?;
    unload_driver()?;
    sys::put(&file(), bytes)?;
    sys::create(&sys::New { name: DRIVER, title: "Siyaji file filter", kind: SERVICE_FILE_SYSTEM_DRIVER, start: SERVICE_DEMAND_START, path: "\\SystemRoot\\System32\\drivers\\pcbash.sys", group: "FSFilter Activity Monitor", needs: "FltMgr" })?;
    sys::set(KEY, "DefaultInstance", Val::Text(DRIVER))?;
    sys::set(&format!("{KEY}\\{DRIVER}"), "Altitude", Val::Text(ALTITUDE))?;
    sys::set(&format!("{KEY}\\{DRIVER}"), "Flags", Val::Number(0))
}

pub fn uninstall() -> Res<()> {
    let asked = pcbash::network::off();
    if sys::exists(DRIVER) {
        let gone = unload_driver();
        sys::delete(DRIVER)?;
        gone?; // also told when the rest worked: the apps are still fenced in
        asked?;
    }
    sys::remove(&file())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_windows_will_load() {
        let ms = "Microsoft Windows Hardware Compatibility Publisher";
        for (signed, trusted, who, test, ok) in [(true, true, ms, false, true), (true, false, "pcbash test only", true, true), (true, false, "pcbash test only", false, false),
            (true, true, "Some Company", false, false), (false, false, "", true, false), (false, false, "", false, false), (true, false, ms, false, false)] {
            assert_eq!(decide(signed, trusted, who, test).is_ok(), ok, "{signed} {trusted} {who} {test}");
        }
    }

    #[test]
    fn signatures_are_read() {
        let (signed, _, _) = signature(&std::env::current_exe().unwrap());
        assert!(!signed);
        let w = std::env::var("SystemRoot").unwrap();
        let (signed, trusted, who) = signature(&Path::new(&w).join("explorer.exe"));
        assert!(signed && trusted && who.contains("Microsoft"), "{who}");
    }
}
