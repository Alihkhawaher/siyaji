//! pcbash-settings.exe                 the window
//!   --tray                            only the icon next to the clock and the notifications; started at sign-in
//!   --line N                          the window, with this log line open
//!   --asked APP                       the window, with what this app asked for
//!   --facts APP                       the window, with what this app may know about the PC
//!   --question APP PATH...            the small window of "Ask me"; started by the tray
//!   --demo                            the window with a made-up service, apps and log; changes nothing on the PC
//!   --apply FILE, --start-service     started by the window itself, elevated, for one change
//! For pictures and tests, with --demo: --demo-state empty|stopped|dead|old, --page NAME, --theme light|dark, --language en|ar, --scale N, --shot FILE
#![windows_subsystem = "windows"]

use pcbash_settings::tray::Show;
use pcbash_settings::{apply, tray, ui};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let after = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
    if let Some(file) = after("--apply") {
        std::process::exit(apply::apply_file(&file));
    }
    if args.iter().any(|a| a == "--start-service") {
        std::process::exit(apply::start_service());
    }
    let demo = args.iter().any(|a| a == "--demo");
    pcbash_settings::text::set_language(&after("--language").unwrap_or_default());
    if args.iter().any(|a| a == "--tray") {
        return tray::run(demo);
    }
    if let Some(i) = args.iter().position(|a| a == "--question") {
        let app = args.get(i + 1).and_then(|n| n.parse().ok()).unwrap_or(0);
        return ui::question::run(demo, app, &args[(i + 2).min(args.len())..]);
    }
    ui::run(ui::Start {
        demo,
        show: [("--asked", Show::Asked as fn(u64) -> Show), ("--facts", Show::Facts), ("--line", Show::Line)].into_iter()
            .find_map(|(name, show)| Some(show(after(name)?.parse().ok().filter(|n| *n > 0)?))).unwrap_or(Show::Line(0)),
        state: after("--demo-state").unwrap_or_default(),
        page: after("--page").unwrap_or_default(),
        theme: after("--theme").unwrap_or_default(),
        scale: after("--scale").and_then(|n| n.parse().ok()),
        shot: after("--shot"),
        size: after("--size").and_then(|s| s.split_once('x').and_then(|(a, b)| Some([a.parse().ok()?, b.parse().ok()?]))),
    });
}
