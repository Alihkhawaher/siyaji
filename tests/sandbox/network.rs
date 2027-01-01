//! For tests/sandbox/network.ps1. One file with two jobs: the network filter, and the programs that try to connect.
//!   network serve RULES.json LOG     the filter, until it is killed; reads the rules again when the file changes
//!   network try WAIT-MS NAME:PORT... waits, then connects to each
//!   network udp ADDRESS:PORT         asks a name server over UDP, and waits for its answer
//!   network hold NAME:PORT SECONDS   connects, then keeps sending
//!   network run PROGRAM ARGS...      starts a program and waits
//!   network sleep SECONDS
use std::io::Write;
use std::net::{TcpStream, ToSocketAddrs, UdpSocket};
use std::time::{Duration, Instant};

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let a: Vec<&str> = a.iter().map(String::as_str).collect();
    match a[..] {
        ["serve", rules, log] => serve(rules, log),
        ["try", wait, ref to @ ..] => {
            std::thread::sleep(Duration::from_millis(wait.parse().unwrap()));
            for t in to {
                println!("{t} {}", connect(t).map_or_else(|e| e, |_| "open".into()));
            }
        }
        ["udp", to] => {
            // a question for example.com: only an answer proves that it got through
            let s = UdpSocket::bind("0.0.0.0:0").unwrap();
            s.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
            let ask = b"\x12\x34\x01\x00\x00\x01\x00\x00\x00\x00\x00\x00\x07example\x03com\x00\x00\x01\x00\x01";
            let r = s.send_to(ask, to).and_then(|_| s.recv_from(&mut [0; 600]));
            println!("udp {to} {}", r.map_or_else(|e| if e.raw_os_error() == Some(10060) { "no answer".into() } else { said(&e) }, |_| "open".into()));
        }
        ["hold", to, seconds] => {
            let mut s = connect(to).unwrap();
            let start = Instant::now();
            s.write_all(b"GET / HTTP/1.1\r\n").unwrap();
            while start.elapsed().as_secs() < seconds.parse().unwrap() {
                std::thread::sleep(Duration::from_millis(200));
                if let Err(e) = s.write_all(b"X-a: b\r\n") {
                    return println!("hold {to} ended: {}", said(&e));
                }
            }
            println!("hold {to} open to the end");
        }
        ["run", program, ref args @ ..] => {
            let o = std::process::Command::new(program).args(args).output().unwrap();
            print!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
        }
        ["sleep", seconds] => std::thread::sleep(Duration::from_secs(seconds.parse().unwrap())),
        _ => panic!("see the top of tests/sandbox/network.rs"),
    }
}

fn said(e: &std::io::Error) -> String {
    match e.raw_os_error() {
        Some(10013) => "refused".into(), // WSAEACCES: a filter said no
        _ => format!("error: {e}"),
    }
}

/// One of its addresses answers: open. Else what the first one said that is not "no way there" (no IPv6 in the sandbox).
fn connect(to: &str) -> Result<TcpStream, String> {
    let mut last = "no address".to_string();
    for a in to.to_socket_addrs().map_err(|e| format!("not found: {e}"))? {
        match TcpStream::connect_timeout(&a, Duration::from_secs(4)) {
            Ok(s) => return Ok(s),
            Err(e) if e.raw_os_error() == Some(10051) => {}
            Err(e) => last = said(&e),
        }
    }
    Err(last)
}

fn serve(file: &str, log: &str) {
    let read = || serde_json::from_str(std::fs::read_to_string(file).unwrap().trim_start_matches('\u{feff}')).unwrap();
    let mut log = std::fs::File::options().create(true).append(true).open(log).unwrap();
    let changed = || std::fs::metadata(file).and_then(|m| m.modified()).ok();
    let mut at = changed();
    let n = pcbash::network::Network::start(&read()).unwrap_or_else(|e| panic!("{e}"));
    writeln!(log, "ready").unwrap();
    let mut before = String::new();
    loop {
        std::thread::sleep(Duration::from_millis(200));
        if changed() != at {
            at = changed();
            let t = Instant::now();
            writeln!(log, "rules again: {:?} in {:?}", n.set_rules(&read()), t.elapsed()).unwrap();
        }
        for l in n.log() {
            writeln!(log, "{}  <- {}", l.json(), l.program).unwrap();
        }
        let now = format!("{:?}\nchecks {:?}", n.status(), n.checks());
        if now != before {
            writeln!(log, "{now}").unwrap();
            before = now;
        }
    }
}
