//! The part that Windows talks to: starting and stopping the service, and loading the driver.
use super::win::{wide, why, Handle, Res};
use super::{Server, Setup, Wake};
use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicPtr, Ordering::SeqCst};
use std::sync::{mpsc, Mutex};
use windows_sys::Win32::Foundation::{GetLastError, ERROR_CALL_NOT_IMPLEMENTED, ERROR_FAILED_SERVICE_CONTROLLER_CONNECT, LUID, NO_ERROR};
use windows_sys::Win32::Security::{AdjustTokenPrivileges, LookupPrivilegeValueW, LUID_AND_ATTRIBUTES, SE_PRIVILEGE_ENABLED, TOKEN_ADJUST_PRIVILEGES, TOKEN_PRIVILEGES};
use windows_sys::Win32::Storage::InstallableFileSystems::{FilterLoad, FilterUnload};
use windows_sys::Win32::System::Services::*;
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

pub const SERVICE: &str = "pcbash-service";
pub const DRIVER: &str = "pcbash";
pub const NOT_INSTALLED: &str = "the file filter is not installed.";
pub const NOT_SIGNED: &str = "Windows did not accept the file filter's signature. It needs a version signed by Microsoft, or Windows' test mode.";

static ORDERS: Mutex<Option<mpsc::Sender<Wake>>> = Mutex::new(None);
static STATE: AtomicPtr<c_void> = AtomicPtr::new(null_mut());

pub fn start() -> Res<()> {
    let mut name = wide(SERVICE);
    let table = [SERVICE_TABLE_ENTRYW { lpServiceName: name.as_mut_ptr(), lpServiceProc: Some(main) }, SERVICE_TABLE_ENTRYW { lpServiceName: null_mut(), lpServiceProc: None }];
    if unsafe { StartServiceCtrlDispatcherW(table.as_ptr()) } != 0 {
        return Ok(());
    }
    match unsafe { GetLastError() } {
        ERROR_FAILED_SERVICE_CONTROLLER_CONNECT => Err("This is Siyaji's service; Windows starts it. Its state: pcbash-service status".into()),
        _ => Err(why("the service")),
    }
}

fn tell(state: u32, code: u32) {
    let accepts = if state == SERVICE_RUNNING { SERVICE_ACCEPT_STOP | SERVICE_ACCEPT_SHUTDOWN | SERVICE_ACCEPT_SESSIONCHANGE } else { 0 };
    let s = SERVICE_STATUS { dwServiceType: SERVICE_WIN32_OWN_PROCESS, dwCurrentState: state, dwControlsAccepted: accepts, dwWin32ExitCode: code, dwServiceSpecificExitCode: 0, dwCheckPoint: 0, dwWaitHint: 10_000 };
    unsafe { SetServiceStatus(STATE.load(SeqCst), &s) };
}

unsafe extern "system" fn order(what: u32, _: u32, _: *mut c_void, _: *mut c_void) -> u32 {
    let w = match what {
        SERVICE_CONTROL_STOP | SERVICE_CONTROL_SHUTDOWN => Wake::Stop,
        SERVICE_CONTROL_SESSIONCHANGE => Wake::Look, // somebody signed in: their folders
        SERVICE_CONTROL_INTERROGATE => return NO_ERROR,
        _ => return ERROR_CALL_NOT_IMPLEMENTED,
    };
    if let Some(s) = &*ORDERS.lock().unwrap() {
        let _ = s.send(w);
    }
    NO_ERROR
}

unsafe extern "system" fn main(_: u32, _: *mut *mut u16) {
    // a mistake in one part ends all of it, and Windows starts it again; the filter keeps its rules meanwhile
    std::panic::set_hook(Box::new(|_| std::process::abort()));
    let (s, r) = mpsc::channel();
    *ORDERS.lock().unwrap() = Some(s);
    STATE.store(RegisterServiceCtrlHandlerExW(wide(SERVICE).as_ptr(), Some(order), null()), SeqCst);
    tell(SERVICE_START_PENDING, 0);
    let go = Setup::real().and_then(Server::new).and_then(|s| {
        s.refresh(); // who calls must be known before the first one is served
        s.listen().map(|_| s)
    });
    match go {
        Ok(s) => {
            tell(SERVICE_RUNNING, 0);
            s.work(|t| match r.recv_timeout(t) {
                Ok(w) => w,
                Err(mpsc::RecvTimeoutError::Timeout) => Wake::Time,
                Err(_) => Wake::Stop,
            });
            tell(SERVICE_STOPPED, 0);
        }
        Err(e) => {
            eprintln!("{e}");
            tell(SERVICE_STOPPED, 1066); // it has its own reason
        }
    }
}

/// Loading and unloading a driver is a right that even an administrator's program must switch on first.
fn driver_right() {
    unsafe {
        let mut t = null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_PRIVILEGES, &mut t) != 0 {
            let t = Handle(t);
            let mut id = LUID { LowPart: 0, HighPart: 0 };
            LookupPrivilegeValueW(null(), wide("SeLoadDriverPrivilege").as_ptr(), &mut id);
            let p = TOKEN_PRIVILEGES { PrivilegeCount: 1, Privileges: [LUID_AND_ATTRIBUTES { Luid: id, Attributes: SE_PRIVILEGE_ENABLED }] };
            AdjustTokenPrivileges(t.0, 0, &p, 0, null_mut(), null_mut());
        }
    }
}

/// Takes the driver out of memory. Fine when it isn't loaded.
pub fn unload_driver() -> Res<()> {
    driver_right();
    match unsafe { FilterUnload(wide(DRIVER).as_ptr()) } as u32 {
        0 | 0x801F_0013 | 0x8007_0002 | 0x8007_0424 => Ok(()), // the last three: there is no such filter
        n => Err(format!("the file filter could not be stopped (0x{n:08X}). Restart the PC: until then it keeps the files closed.")),
    }
}

/// Loads the driver if it is installed. In plain words why not.
pub fn load_driver() -> Res<()> {
    driver_right();
    unsafe {
        let n = FilterLoad(wide(DRIVER).as_ptr()) as u32;
        match n & 0xFFFF {
            0 | 1056 | 183 => Ok(()), // loaded, or it was
            _ if n == 0x801F_0010 => Ok(()),
            2 | 3 | 1060 => Err(NOT_INSTALLED.into()),
            577 | 1275 => Err(NOT_SIGNED.into()),
            5 | 1314 => Err("the file filter can only be loaded by an administrator.".into()),
            _ => Err(format!("the file filter could not be loaded (0x{n:08X}).")),
        }
    }
}
