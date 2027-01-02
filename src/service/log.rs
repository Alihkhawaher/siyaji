//! The log: log\YYYY-MM-DD.jsonl, one line per thing that was refused, in UTC days. Numbers go on for ever.
//!
//! The number is the order, not the day: when a PC's clock is set back past midnight, lines go to the older file again. So a file's numbers always grow, but two files
//! can have numbers in between each other.
use super::win::Res;
use crate::filter;
use crate::protocol::LogLine;
use serde_json::Value;
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{sync_channel, Receiver, SyncSender};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};
use windows_sys::Win32::Storage::FileSystem::{GetLogicalDrives, QueryDosDeviceW};

pub struct Log {
    dir: PathBuf,
    inner: Mutex<Inner>,
}

struct Inner {
    next: u64,
    watchers: Vec<SyncSender<String>>,
}

impl Log {
    pub fn open(dir: &Path) -> Res<Log> {
        fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        // the highest number in any file; a file's last line may be half a line after a crash
        let last = files(dir).iter().filter_map(|f| last_number(f)).max();
        for f in files(dir).iter().filter(|f| ends_half(f)) {
            fs::OpenOptions::new().append(true).open(f).and_then(|mut f| f.write_all(b"\n")).map_err(|e| format!("{}: {e}", f.display()))?;
        }
        Ok(Log { dir: dir.into(), inner: Mutex::new(Inner { next: last.unwrap_or(0) + 1, watchers: vec![] }) })
    }

    /// Writes the lines and gives them their numbers.
    pub fn add(&self, lines: Vec<LogLine>) -> Res<()> {
        if lines.is_empty() {
            return Ok(());
        }
        let mut i = self.inner.lock().unwrap();
        let mut t = String::new();
        for mut l in lines {
            l.n = i.next;
            i.next += 1;
            let one = l.to_text() + "\n";
            i.watchers.retain(|w| w.try_send(one.clone()).is_ok()); // one that doesn't read any more is dropped
            t += &one;
        }
        let file = self.dir.join(format!("{}.jsonl", &time(now())[..10]));
        let mut f = fs::OpenOptions::new().create(true).append(true).open(&file).map_err(|e| format!("{}: {e}", file.display()))?;
        f.write_all(t.as_bytes()).map_err(|e| format!("{}: {e}", file.display()))
    }

    pub fn watch(&self) -> Receiver<String> {
        let (s, r) = sync_channel(4096);
        self.inner.lock().unwrap().watchers.push(s);
        r
    }

    /// Lines from number `since` on, and what to ask for the next time.
    pub fn read(&self, since: u64, max: usize) -> (Vec<Value>, u64) {
        let end = self.inner.lock().unwrap().next;
        if since > end {
            return (vec![], end); // the log began again, after an uninstall that deleted it: the caller sees a smaller number
        }
        // from each file the first of its lines from there on, and of all these the first
        let mut out: Vec<(u64, Value)> = vec![];
        for f in files(&self.dir).iter().filter(|f| last_number(f).is_some_and(|n| n >= since)) {
            let Ok(f) = File::open(f) else { continue };
            let lines = BufReader::new(f).split(b'\n').map_while(Result::ok).filter_map(|l| Some((number(&l).filter(|n| *n >= since)?, serde_json::from_slice(&l).ok()?)));
            out.extend(lines.take(max));
        }
        out.sort_by_key(|x| x.0);
        out.truncate(max);
        let out: Vec<Value> = out.into_iter().map(|x| x.1).collect();
        let next = out.last().and_then(|l| l["n"].as_u64()).map_or(since, |n| n + 1);
        (out, next)
    }
}

fn files(dir: &Path) -> Vec<PathBuf> {
    let mut f: Vec<PathBuf> = fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "jsonl")).collect();
    f.sort();
    f
}

/// The number of the last whole line. Only the end of the file is read, unless there is no whole line in it.
fn last_number(f: &Path) -> Option<u64> {
    let mut f = File::open(f).ok()?;
    let size = f.metadata().ok()?.len();
    for part in [64 * 1024, size] {
        f.seek(SeekFrom::Start(size.saturating_sub(part))).ok()?;
        let mut b = vec![];
        Read::take(&mut f, part).read_to_end(&mut b).ok()?;
        if let Some(n) = b.split(|c| *c == b'\n').rev().find_map(number) {
            return Some(n);
        }
    }
    None
}

fn ends_half(f: &Path) -> bool {
    let mut b = [0u8];
    File::open(f).and_then(|mut f| f.seek(SeekFrom::End(-1)).and_then(|_| f.read_exact(&mut b))).is_ok() && b[0] != b'\n'
}

/// The number at the start of a whole line.
fn number(l: &[u8]) -> Option<u64> {
    let t = l.strip_prefix(b"{\"n\":")?;
    let n = t.iter().take_while(|c| c.is_ascii_digit()).count();
    (l.ends_with(b"}")).then(|| std::str::from_utf8(&t[..n]).ok()?.parse().ok())?
}

// ---------------------------------------------------------------- the time

/// Seconds since 1970.
pub fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// 2027-01-01T03:41:00Z
pub fn time(unix: i64) -> String {
    let (day, s) = (unix.div_euclid(86400), unix.rem_euclid(86400));
    let z = day + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (d, m) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
    let y = yoe + era * 400 + (m <= 2) as i64;
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", s / 3600, s / 60 % 60, s % 60)
}

// ---------------------------------------------------------------- the filter's lines

/// \Device\HarddiskVolume3\x is C:\x again.
pub struct Drives(Vec<(String, String)>);

impl Drives {
    pub fn now() -> Drives {
        let mask = unsafe { GetLogicalDrives() };
        Drives((0..26).filter(|i| mask >> i & 1 == 1).filter_map(|i| {
            let d = format!("{}:", (b'A' + i) as char);
            let mut b = [0u16; 512];
            let n = unsafe { QueryDosDeviceW(filter::wide(&d).as_ptr(), b.as_mut_ptr(), 512) };
            let t = String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0)?]);
            (n > 0 && t.starts_with("\\Device\\")).then_some((t, d))
        }).collect())
    }

    pub fn path(&self, kernel: &str) -> String {
        for (dev, letter) in &self.0 {
            match kernel.get(..dev.len()).filter(|p| p.eq_ignore_ascii_case(dev)).map(|_| &kernel[dev.len()..]) {
                Some("") => return format!("{letter}\\"),
                Some(rest) if rest.starts_with('\\') => return format!("{letter}{rest}"),
                _ => {}
            }
        }
        match kernel.strip_prefix("\\Device\\Mup\\") {
            Some(share) => format!("\\\\{share}"),
            None => kernel.into(),
        }
    }
}

/// The filter's lines as log lines; the same thing again in one go is counted, not repeated.
pub fn from_filter(lines: &[filter::Line], name: impl Fn(u64) -> String) -> Vec<LogLine> {
    if lines.is_empty() {
        return vec![];
    }
    let drives = Drives::now();
    let mut seen: HashMap<(u16, u32, u16, String), usize> = HashMap::new();
    let mut out: Vec<LogLine> = vec![];
    for l in lines {
        let (path, times) = (drives.path(&l.path()), l.more as u32 + 1);
        let at = *seen.entry((l.app, l.pid, l.kind, path.clone())).or_insert(out.len());
        if at < out.len() {
            out[at].times += times;
            continue;
        }
        out.push(LogLine {
            time: time(l.time / 10_000_000 - 11_644_473_600), // Windows counts from 1601
            app: l.app as u64, name: name(l.app as u64), pid: l.pid, part: "file".into(), what: l.what().into(), path,
            refused: !l.allowed() && l.what() != "not-recognised", times, ..Default::default()
        });
    }
    out
}

/// A line of the network filter. `path` is the program that connected.
pub fn from_network(l: &crate::network::Line) -> LogLine {
    let mut v = l.json();
    (v["n"], v["path"]) = (0.into(), l.program.clone().into());
    LogLine::from_json(&v).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(path: &str) -> LogLine {
        LogLine { time: time(now()), path: path.into(), part: "file".into(), what: "read".into(), times: 1, ..Default::default() }
    }

    #[test]
    fn the_time_is_right() {
        assert_eq!(time(0), "1970-01-01T00:00:00Z");
        assert_eq!(time(1798774860), "2027-01-01T03:41:00Z");
        assert_eq!(time(1709210096), "2024-02-29T12:34:56Z");
    }

    #[test]
    fn numbers_go_on_after_a_restart_and_half_a_line() {
        let d = std::env::temp_dir().join(format!("pcbash-log-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        fs::write(d.join("2026-12-31.jsonl"), "{\"n\":1,\"path\":\"old\"}\n{\"n\":2,\"path\":\"old\"}\n").unwrap();
        let l = Log::open(&d).unwrap();
        let w = l.watch();
        l.add(vec![line("a"), line("b")]).unwrap();
        assert!(w.recv().unwrap().starts_with("{\"n\":3,"));
        let today = files(&d).pop().unwrap();
        fs::OpenOptions::new().append(true).open(&today).unwrap().write_all(b"{\"n\":9,\"pa").unwrap();
        let l = Log::open(&d).unwrap();
        l.add(vec![line("c")]).unwrap();
        let (all, next) = l.read(0, 500);
        assert_eq!(all.iter().map(|x| x["n"].as_u64().unwrap()).collect::<Vec<_>>(), [1, 2, 3, 4, 5]);
        assert_eq!(next, 6);
        let (some, next) = l.read(2, 2);
        assert_eq!((some.len(), some[0]["n"].as_u64(), next), (2, Some(2), 4));
        assert_eq!(l.read(6, 10), (vec![], 6));
        assert_eq!(l.read(500, 10), (vec![], 6), "a log that began again");
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_clock_that_is_set_back_loses_no_line_and_no_number() {
        let d = std::env::temp_dir().join(format!("pcbash-clock-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        let some = |from: u64, to: u64| (from..=to).map(|n| format!("{{\"n\":{n},\"path\":\"x\"}}\n")).collect::<String>();
        // the evening, past midnight, back to the evening, and past midnight again
        fs::write(d.join("2027-01-01.jsonl"), some(1, 40) + &some(71, 90)).unwrap();
        fs::write(d.join("2027-01-02.jsonl"), some(41, 70) + &some(91, 95)).unwrap();
        let l = Log::open(&d).unwrap();
        assert_eq!(l.inner.lock().unwrap().next, 96);
        for page in [1, 7, 30, 1000] {
            let (mut since, mut all) = (0, vec![]);
            loop {
                let (some, next) = l.read(since, page);
                if some.is_empty() {
                    break;
                }
                all.extend(some.iter().map(|x| x["n"].as_u64().unwrap()));
                since = next;
            }
            assert_eq!(all, (1..=95).collect::<Vec<u64>>(), "{page} at a time");
        }
        // the newest number is in the older file
        fs::write(d.join("2027-01-02.jsonl"), some(41, 70)).unwrap();
        let l = Log::open(&d).unwrap();
        assert_eq!(l.inner.lock().unwrap().next, 91, "no number is given out twice");
        // a last line longer than what is read at first, and a half one after it
        fs::write(d.join("2027-01-03.jsonl"), format!("{{\"n\":200,\"path\":\"{}\"}}\n{{\"n\":20", "y".repeat(100_000))).unwrap();
        assert_eq!(Log::open(&d).unwrap().inner.lock().unwrap().next, 201);
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn a_kernel_path_gets_its_letter_back() {
        let t = std::env::temp_dir();
        let t = t.to_str().unwrap().trim_end_matches('\\');
        let d = Drives::now();
        assert!(d.path(&filter::kernel_path(t).unwrap()).eq_ignore_ascii_case(t));
        assert_eq!(d.path("\\Device\\Mup\\server\\x"), "\\\\server\\x");
        assert_eq!(d.path("\\Device\\HarddiskVolume9999\\x"), "\\Device\\HarddiskVolume9999\\x");
    }
}
