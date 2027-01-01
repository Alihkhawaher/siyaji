//! pcbash-service. Windows starts it without arguments. By hand, for an administrator:
//!   pcbash-service status                      what the running service says
//!   pcbash-service filter apply RULES.json     the rules from now on (the app must be started again)
//!   pcbash-service filter log                  what was refused since the last time; in monitor mode, what would have been
//!   pcbash-service filter status
//! The `filter` commands talk to the driver directly. While the service runs, it fetches the log itself and gives the filter its own rules.
use pcbash::filter::{rules, Filter, Res};
use pcbash::protocol::{Client, Request, PIPE};
use pcbash::service::host;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let a: Vec<&str> = a.iter().map(String::as_str).collect();
    let r = match a[..] {
        [] => host::start(),
        ["status"] => Client::connect(PIPE).and_then(|mut c| c.ask(&Request::Status)).map(|v| println!("{v:#}")),
        ["filter", "apply", file] => apply(file),
        ["filter", "log"] => log(),
        ["filter", "status"] => Filter::open().and_then(|f| f.status()).map(|s| println!("rules {}, fenced programs {}, log lines lost {}", s[0], s[1], s[2])),
        _ => Err("usage: pcbash-service status | filter apply RULES.json | filter log | filter status".into()),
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
