//! pcbash-service. So far only the filter's commands, for an administrator:
//!   pcbash-service filter apply RULES.json     the rules from now on (the app must be started again)
//!   pcbash-service filter log                  what was refused since the last time; in monitor mode, what would have been
//!   pcbash-service filter status
use pcbash::filter::{rules, Filter, Res};

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let a: Vec<&str> = a.iter().map(String::as_str).collect();
    let r = match a[..] {
        ["filter", "apply", file] => apply(file),
        ["filter", "log"] => log(),
        ["filter", "status"] => Filter::open().and_then(|f| f.status()).map(|s| println!("rules {}, fenced programs {}, log lines lost {}", s[0], s[1], s[2])),
        _ => Err("usage: pcbash-service filter apply RULES.json | filter log | filter status".into()),
    };
    if let Err(e) = r {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

fn apply(file: &str) -> Res<()> {
    let t = std::fs::read_to_string(file).map_err(|e| format!("{file}: {e}"))?;
    let r = rules(t.trim_start_matches('\u{feff}'))?;
    Filter::open()?.set_rules(&r)
}

fn log() -> Res<()> {
    for l in Filter::open()?.log()? {
        println!("{} app {} process {} {} 0x{:X} x{} {}", if l.allowed() { "monitor " } else { "refused " }, l.app, l.pid, l.what(), l.access, l.more as u32 + 1, l.path());
    }
    Ok(())
}
