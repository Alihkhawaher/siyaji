//! The `pcbash` command: the agent's way to the projects. The service runs it outside the filter and writes it into the log.
use pcbash::service::{command, files};

fn main() {
    let mut a: Vec<String> = std::env::args_os().skip(1).map(|x| x.to_string_lossy().into_owned()).collect();
    if a.is_empty() || matches!(a[0].as_str(), "--help" | "-h" | "/?") {
        println!("{}", files::USAGE);
        return;
    }
    let r = match a[0].as_str() {
        // started by the service, as the signed-in user
        "--direct" if a.len() > 2 => files::run(&a[1], &a[2..], &mut std::io::stdin(), &mut std::io::stdout()),
        "--dir" if a.len() > 2 => std::env::set_current_dir(&a[1]).map_err(|e| format!("{}: {e}", a[1])).and_then(|_| command::ask(&a.split_off(2))),
        _ => command::ask(&a),
    };
    std::process::exit(r.unwrap_or_else(|e| {
        eprintln!("pcbash: {e}");
        2
    }));
}
