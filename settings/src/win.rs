//! What only Windows can do: its folders, its file dialogs, starting a program elevated, text size, one window at a time.

use std::path::PathBuf;
use windows::core::{w, GUID, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, WPARAM};
use windows::Win32::Security::Authorization::{GetSecurityInfo, SE_KERNEL_OBJECT};
use windows::Win32::Security::{IsWellKnownSid, WinBuiltinAdministratorsSid, WinLocalSystemSid, OWNER_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID};
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED};
use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
use windows::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject, INFINITE};
use windows::Win32::UI::Shell::{Common::COMDLG_FILTERSPEC, *};
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, PostMessageW, SetForegroundWindow, SW_HIDE, SW_SHOWNORMAL};

/// Is the other end of the service's pipe Windows' own account or an administrator? Anyone can make a pipe with a free name.
pub fn owned_by_windows(pipe: &std::fs::File) -> bool {
    use std::os::windows::io::AsRawHandle;
    let (mut owner, mut all) = (PSID::default(), PSECURITY_DESCRIPTOR::default());
    unsafe {
        let r = GetSecurityInfo(HANDLE(pipe.as_raw_handle()), SE_KERNEL_OBJECT, OWNER_SECURITY_INFORMATION, Some(&mut owner), None, None, None, Some(&mut all));
        let good = r.is_ok() && (IsWellKnownSid(owner, WinLocalSystemSid).as_bool() || IsWellKnownSid(owner, WinBuiltinAdministratorsSid).as_bool());
        if !all.0.is_null() {
            windows::Win32::Foundation::LocalFree(Some(windows::Win32::Foundation::HLOCAL(all.0)));
        }
        good
    }
}

fn known(id: &GUID) -> Option<String> {
    unsafe {
        let p: PWSTR = SHGetKnownFolderPath(id, KNOWN_FOLDER_FLAG(0), None).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as _));
        s
    }
}

/// Where Windows really keeps the user's folders: Documents can lie in OneDrive or on another drive.
pub fn personal_folders() -> Vec<(&'static str, String)> {
    [("documents", &FOLDERID_Documents), ("desktop", &FOLDERID_Desktop), ("downloads", &FOLDERID_Downloads), ("pictures", &FOLDERID_Pictures),
        ("videos", &FOLDERID_Videos), ("music", &FOLDERID_Music)].into_iter().filter_map(|(n, id)| Some((n, known(id)?))).collect()
}

/// The user chooses a folder, or a program file. Blocks: call it on a thread of its own.
pub fn choose(folder: bool, title: &str) -> Option<PathBuf> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        d.SetTitle(&HSTRING::from(title)).ok()?;
        if folder {
            d.SetOptions(d.GetOptions().ok()? | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM).ok()?;
        } else {
            d.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: w!("exe"), pszSpec: w!("*.exe") }]).ok()?;
        }
        d.Show(front_window()).ok()?;
        path_of(&d.GetResult().ok()?)
    }
}

/// Where to save a file. Its ending is added if the user types a name without one.
pub fn choose_save(title: &str, name: &str) -> Option<PathBuf> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let d: IFileSaveDialog = CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        d.SetTitle(&HSTRING::from(title)).ok()?;
        d.SetFileName(&HSTRING::from(name)).ok()?;
        d.SetDefaultExtension(&HSTRING::from(name.rsplit('.').next().unwrap_or(""))).ok()?;
        d.Show(front_window()).ok()?;
        path_of(&d.GetResult().ok()?)
    }
}

unsafe fn path_of(i: &IShellItem) -> Option<PathBuf> {
    let p = i.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
    let s = p.to_string().ok();
    CoTaskMemFree(Some(p.0 as _));
    s.map(PathBuf::from)
}

/// The title of the window of "Ask me".
pub const QUESTION: &str = "Siyaji asks";
static ASKS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// This program is the window of "Ask me", not the big one.
pub fn question_window() {
    ASKS.store(true, std::sync::atomic::Ordering::Relaxed);
}

fn front_window() -> Option<HWND> {
    let title = if ASKS.load(std::sync::atomic::Ordering::Relaxed) { QUESTION } else { crate::ui::TITLE };
    unsafe { FindWindowW(PCWSTR::null(), &HSTRING::from(title)).ok() }
}

/// Opens the big window on what this app asked for.
pub fn open_page(app: u64) {
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::process::Command::new(exe).args(["--asked", &app.to_string()]).spawn();
    }
}

/// The program in front, and when the user last clicked or typed (seconds since 1970).
pub fn in_front() -> Option<(String, i64)> {
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
    windows::core::link!("kernel32.dll" "system" fn GetTickCount() -> u32);
    unsafe {
        let mut i = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
        let mut pid = 0;
        GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut pid));
        if pid == 0 || !GetLastInputInfo(&mut i).as_bool() {
            return None;
        }
        Some((program_of(pid)?, crate::ui::now() - (GetTickCount().wrapping_sub(i.dwTime) / 1000) as i64))
    }
}

/// "Do not disturb", a full-screen program or a presentation: nothing may pop up.
pub fn quiet() -> bool {
    unsafe { SHQueryUserNotificationState().is_ok_and(|s| s != QUNS_ACCEPTS_NOTIFICATIONS) }
}

fn program_of(pid: u32) -> Option<String> {
    use windows::Win32::System::Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION};
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let (mut b, mut n) = ([0u16; 1024], 1024u32);
        let r = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut n);
        let _ = CloseHandle(h);
        r.is_ok().then(|| String::from_utf16_lossy(&b[..n as usize]))
    }
}

/// Starts this program once more, as an administrator, and waits for it. Err(None): the user said no.
pub fn run_elevated(args: &str) -> Result<u32, Option<String>> {
    let exe = HSTRING::from(std::env::current_exe().map_err(|e| Some(e.to_string()))?.as_os_str());
    let args = HSTRING::from(args);
    let mut i = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        hwnd: front_window().unwrap_or_default(),
        lpVerb: w!("runas"),
        lpFile: PCWSTR(exe.as_ptr()),
        lpParameters: PCWSTR(args.as_ptr()),
        nShow: SW_HIDE.0,
        ..Default::default()
    };
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        // 1223: cancelled by the user
        ShellExecuteExW(&mut i).map_err(|e| if e.code().0 as u32 == 0x8007_04C7 { None } else { Some(e.message()) })?;
        WaitForSingleObject(i.hProcess, INFINITE);
        let mut code = u32::MAX;
        let r = GetExitCodeProcess(i.hProcess, &mut code);
        let _ = CloseHandle(i.hProcess);
        r.map(|_| code).map_err(|e| Some(e.message()))
    }
}

/// Opens a folder or a web page as Explorer would.
pub fn open(what: &str) {
    unsafe {
        ShellExecuteW(None, w!("open"), &HSTRING::from(what), PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL);
    }
}

/// Opens the folder of this file in Explorer, with the file chosen.
pub fn show_in_folder(file: &std::path::Path) {
    use std::os::windows::process::CommandExt;
    let explorer = std::env::var("SystemRoot").unwrap_or("C:\\Windows".into()) + "\\explorer.exe";
    // Explorer has rules of its own for this, so the name can't be quoted as a whole; no file name can have a quote in it
    let _ = std::process::Command::new(explorer).raw_arg(format!("/select,\"{}\"", file.display())).spawn();
}

/// Starts the service again; Windows asks for permission.
pub fn start_service() -> Result<u32, Option<String>> {
    run_elevated("--start-service")
}

/// The language of Windows' own menus.
pub fn language() -> u16 {
    windows::core::link!("kernel32.dll" "system" fn GetUserDefaultUILanguage() -> u16);
    unsafe { GetUserDefaultUILanguage() }
}

/// Windows' "Make text bigger", 1.0 to 2.25.
pub fn text_scale() -> f32 {
    let (mut v, mut n) = (100u32, 4u32);
    let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, w!("Software\\Microsoft\\Accessibility"), w!("TextScaleFactor"), RRF_RT_REG_DWORD, None, Some(&mut v as *mut u32 as _), Some(&mut n)) };
    if r.is_ok() { v.clamp(100, 225) as f32 / 100.0 } else { 1.0 }
}

/// When the program file last changed: an update. Of a folder, the newest program in it or one folder below.
pub fn updated(program: &str) -> Option<i64> {
    let p = std::path::Path::new(program);
    let time = |p: &std::path::Path| Some(p.metadata().ok()?.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs() as i64);
    if p.is_file() {
        return time(p);
    }
    let exes = |d: &std::path::Path| std::fs::read_dir(d).into_iter().flatten().flatten().take(500).map(|e| e.path()).collect::<Vec<_>>();
    let top = exes(p);
    let below: Vec<_> = top.iter().filter(|x| x.is_dir()).take(50).flat_map(|d| exes(d)).collect();
    top.iter().chain(&below).filter(|x| x.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe"))).filter_map(|x| time(x)).max()
}

/// Brings a window of this program to the front and tells it what to show. False: there is none.
pub fn tell_window(show: crate::tray::Show) -> bool {
    use crate::tray::{Show, SHOW_FACTS, SHOW_LINE};
    let (message, line, app) = match show {
        Show::Line(n) => (SHOW_LINE, n, 0),
        Show::Asked(app) => (SHOW_LINE, 0, app),
        Show::Facts(app) => (SHOW_FACTS, 0, app),
    };
    unsafe {
        let Ok(ear) = FindWindowW(w!("pcbash-settings-ear"), PCWSTR::null()) else { return false };
        if let Some(h) = front_window() {
            let _ = SetForegroundWindow(h);
        }
        PostMessageW(Some(ear), message, WPARAM(line as usize), LPARAM(app as isize)).is_ok()
    }
}

/// The program isn't there, and we would be allowed to see it.
pub fn is_gone(program: &str) -> bool {
    std::fs::metadata(program).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
}

/// What the program calls itself in its file details, else its file name.
pub fn program_name(exe: &str) -> String {
    let file = exe.rsplit('\\').next().unwrap_or(exe);
    description(exe).filter(|s| !s.trim().is_empty()).unwrap_or_else(|| file.strip_suffix(".exe").or(file.strip_suffix(".EXE")).unwrap_or(file).into())
}

fn description(exe: &str) -> Option<String> {
    use windows::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};
    unsafe {
        let p = HSTRING::from(exe);
        let n = GetFileVersionInfoSizeW(&p, None);
        if n == 0 {
            return None;
        }
        let mut data = vec![0u8; n as usize];
        GetFileVersionInfoW(&p, None, n, data.as_mut_ptr() as _).ok()?;
        let get = |name: &str| {
            let (mut at, mut len) = (std::ptr::null_mut(), 0u32);
            VerQueryValueW(data.as_ptr() as _, &HSTRING::from(name), &mut at, &mut len).as_bool().then_some((at, len as usize)).filter(|x| x.1 > 0 && !x.0.is_null())
        };
        let (l, _) = get("\\VarFileInfo\\Translation").filter(|x| x.1 >= 4)?;
        let l = std::slice::from_raw_parts(l as *const u16, 2);
        let (s, n) = get(&format!("\\StringFileInfo\\{:04x}{:04x}\\FileDescription", l[0], l[1]))?;
        Some(String::from_utf16_lossy(std::slice::from_raw_parts(s as *const u16, n)).trim_end_matches('\0').to_string())
    }
}

/// Programs that have a window now: (name, program file). Store apps are found this way too; their folder can't be browsed.
pub fn running_apps() -> Vec<(String, String)> {
    use windows::core::BOOL;
    use windows::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowTextLengthW, GetWindowThreadProcessId, IsWindowVisible};
    unsafe extern "system" fn each(h: HWND, to: LPARAM) -> BOOL {
        let pids = &mut *(to.0 as *mut Vec<u32>);
        if IsWindowVisible(h).as_bool() && GetWindowTextLengthW(h) > 0 {
            let mut pid = 0;
            GetWindowThreadProcessId(h, Some(&mut pid));
            if !pids.contains(&pid) {
                pids.push(pid);
            }
        }
        true.into()
    }
    let mut pids: Vec<u32> = vec![];
    let mut out: Vec<(String, String)> = vec![];
    let windows = std::env::var("SystemRoot").unwrap_or("C:\\Windows".into());
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&mut pids as *mut _ as isize));
        for pid in pids.into_iter().filter(|p| *p != std::process::id()) {
            let Some(exe) = program_of(pid) else { continue };
            if !crate::rules::inside(&exe, &windows) && !out.iter().any(|x| x.1 == exe) {
                out.push((program_name(&exe), exe));
            }
        }
    }
    out.sort_by_key(|x| x.0.to_lowercase());
    out
}

pub fn message(title: &str, text: &str) {
    use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONWARNING};
    unsafe {
        MessageBoxW(None, &HSTRING::from(text), &HSTRING::from(title), MB_ICONWARNING);
    }
}
