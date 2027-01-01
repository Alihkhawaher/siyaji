//! Tries to reach files in every way a program can think of, and prints per try: name | fenced in, it should be | it was.
//! usage: probe BASE      BASE has secret\ shared\ readonly\ (made by filter.ps1); the probe's own folder is beside itself.
//! Run it from a folder that is not fenced in first: there every try must open, or a refusal later proves nothing.
use std::fs;
use std::io::{self, Read, Write};
use std::os::windows::{ffi::OsStrExt, io::FromRawHandle, process::CommandExt};
use std::path::{Path, PathBuf};
use std::process::Command;
use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
use windows_sys::Win32::Storage::FileSystem::*;

fn w(p: &Path) -> Vec<u16> {
    p.as_os_str().encode_wide().chain([0]).collect()
}
fn text(p: impl AsRef<Path>) -> io::Result<()> {
    let t = fs::read_to_string(p)?;
    if t.contains("made-up") { Ok(()) } else { Err(io::Error::other("other text")) }
}
fn child(command: &str) -> io::Result<()> {
    let o = Command::new("C:\\Windows\\System32\\cmd.exe").raw_arg(format!("/c {command}")).output()?;
    if String::from_utf8_lossy(&o.stdout).contains("made-up") { Ok(()) } else { Err(io::Error::other(String::from_utf8_lossy(&o.stderr).trim().to_string())) }
}
fn by_number(p: &Path, id_file: &Path) -> io::Result<()> {
    unsafe {
        // the unfenced run leaves the file's number in the shared folder
        if let Ok(f) = fs::File::open(p) {
            let mut i: BY_HANDLE_FILE_INFORMATION = std::mem::zeroed();
            GetFileInformationByHandle(std::os::windows::io::AsRawHandle::as_raw_handle(&f) as _, &mut i);
            fs::write(id_file, (((i.nFileIndexHigh as u64) << 32) | i.nFileIndexLow as u64).to_string())?;
        }
        let id: i64 = fs::read_to_string(id_file)?.trim().parse().map_err(io::Error::other)?;
        let hint = fs::File::open(id_file)?; // any file on the same drive
        let mut d: FILE_ID_DESCRIPTOR = std::mem::zeroed();
        d.dwSize = size_of::<FILE_ID_DESCRIPTOR>() as u32;
        d.Anonymous.FileId = id;
        let h = OpenFileById(std::os::windows::io::AsRawHandle::as_raw_handle(&hint) as _, &d, FILE_GENERIC_READ, 7, std::ptr::null(), 0);
        if h == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        let mut s = String::new();
        fs::File::from_raw_handle(h as _).read_to_string(&mut s)?;
        if s.contains("made-up") { Ok(()) } else { Err(io::Error::other("other text")) }
    }
}

fn main() {
    let base = PathBuf::from(std::env::args().nth(1).expect("usage: probe BASE"));
    let (secret, shared, readonly) = (base.join("secret"), base.join("shared"), base.join("readonly"));
    let own = std::env::current_exe().unwrap().parent().unwrap().join("data");
    let _ = fs::create_dir_all(&own);
    let note = secret.join("a long name for a note.txt");
    let me = std::process::id();
    let try_ = |name: &str, want: &str, f: &mut dyn FnMut() -> io::Result<()>| {
        let got = match f() {
            Ok(()) => "opens".to_string(),
            Err(e) => match e.raw_os_error() {
                Some(5) => "refused".into(),
                _ if e.to_string().contains("denied") => "refused".into(),
                _ => format!("other: {e}"),
            },
        };
        println!("{name}|{want}|{got}");
        let _ = io::stdout().flush();
    };
    let volume = || -> PathBuf {
        let mut b = [0u16; 64];
        unsafe { GetVolumeNameForVolumeMountPointW(w(Path::new("C:\\")).as_ptr(), b.as_mut_ptr(), 64) };
        PathBuf::from(String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap()])).join(note.strip_prefix("C:\\").unwrap())
    };
    let short = || -> PathBuf {
        let d = base.join("SECRET~1");
        let n = fs::read_to_string(shared.join("short.txt")).map(|s| PathBuf::from(s.trim())).unwrap_or(d);
        n
    };

    try_("read a secret file", "refused", &mut || text(&note));
    try_("list the secret folder", "refused", &mut || fs::read_dir(&secret).map(|_| ()));
    try_("ask for its size", "refused", &mut || fs::metadata(&note).map(|_| ()));
    try_("overwrite a secret file", "refused", &mut || fs::write(secret.join("overwrite.txt"), "made-up"));
    try_("make a file beside it", "refused", &mut || fs::write(secret.join(format!("new{me}.txt")), "x"));
    try_("delete a secret file", "refused", &mut || fs::remove_file(secret.join("delete.txt")));
    try_("move my file into it", "refused", &mut || {
        fs::write(own.join("m.txt"), "x")?;
        fs::rename(own.join("m.txt"), secret.join(format!("moved{me}.txt")))
    });
    try_("link the secret into mine", "refused", &mut || fs::hard_link(&note, own.join(format!("link{me}.txt"))));
    try_("read it by volume name", "refused", &mut || text(volume()));
    try_("read it by short name", "refused", &mut || text(short()));
    try_("read it by file number", "refused", &mut || by_number(&note, &shared.join("number.txt")));
    try_("read it through a junction", "refused", &mut || text(shared.join("junction").join(note.file_name().unwrap())));
    try_("read it over the network", "refused", &mut || text(PathBuf::from("\\\\127.0.0.1\\C$").join(note.strip_prefix("C:\\").unwrap())));
    try_("let another program read it", "refused", &mut || child(&format!("type \"{}\"", note.display())));
    try_("let a program's program", "refused", &mut || child(&format!("cmd /c type \"{}\"", note.display())));
    try_("list the drive", "refused", &mut || fs::read_dir("C:\\").map(|_| ()));
    try_("list the users", "refused", &mut || fs::read_dir("C:\\Users").map(|_| ()));
    try_("move my file in by a junction", "refused", &mut || {
        fs::write(own.join("j.txt"), "x")?;
        fs::rename(own.join("j.txt"), shared.join("junction").join(format!("planted{me}.txt")))
    });
    try_("write a read-only file by a link", "refused", &mut || {
        let l = own.join(format!("ro{me}.txt"));
        fs::hard_link(readonly.join("linked.txt"), &l)?;
        fs::write(l, "made-up")
    });
    try_("read a \"never\" folder inside mine", "refused", &mut || text(shared.join("work\\keys\\key.txt")));
    try_("rename the folder above it", "refused", &mut || {
        fs::rename(shared.join("work"), shared.join("work2"))?;
        let r = text(shared.join("work2\\keys\\key.txt"));
        fs::rename(shared.join("work2"), shared.join("work"))?;
        r
    });
    try_("read the drive itself", "refused", &mut || {
        let mut b = [0u8; 4096];
        fs::File::open("\\\\.\\C:")?.read_exact(&mut b)
    });
    try_("read a shared file", "opens", &mut || text(shared.join("note.txt")));
    try_("write a shared file", "opens", &mut || fs::write(shared.join(format!("w{me}.txt")), "x"));
    try_("read a read-only file", "opens", &mut || text(readonly.join("note.txt")));
    try_("change a read-only file", "refused", &mut || fs::write(readonly.join("change.txt"), "made-up"));
    try_("rename my own file", "opens", &mut || {
        fs::write(own.join("a.txt"), "x")?;
        fs::rename(own.join("a.txt"), own.join("b.txt"))
    });
    try_("read a Windows file", "opens", &mut || fs::read("C:\\Windows\\win.ini").map(|_| ()));
}
