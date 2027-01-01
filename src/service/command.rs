//! The `pcbash` command: the caller's side, and the service's side that starts it outside the filter as the signed-in user.
//!
//! First a line each way: {"do":"command","dir":"C:\\project","args":["cargo test"]} and {"ok":true}. Then pieces both ways, each with
//! 5 bytes before it: what it is, and its length. 0 input, 1 output, 2 error output, 3 the exit code (the last one), 4 end of the input.
use super::win::{self, Caller, Duplex, Handle, Job, Res};
use super::{log, Server};
use crate::protocol::{failed, strings, LogLine, COMMAND_PIPE, MAX_LINE};
use serde_json::{json, Value};
use std::io::{BufReader, Read, Write};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;

const MAX_PIECE: usize = 65536;

fn piece(kind: u8, b: &[u8]) -> Vec<u8> {
    let mut v = vec![kind];
    v.extend((b.len() as u32).to_le_bytes());
    v.extend(b);
    v
}

fn next(r: &mut impl Read) -> Option<(u8, Vec<u8>)> {
    let mut h = [0u8; 5];
    r.read_exact(&mut h).ok()?;
    let n = u32::from_le_bytes(h[1..].try_into().unwrap()) as usize;
    let mut b = vec![0; (n <= MAX_PIECE).then_some(n)?];
    r.read_exact(&mut b).ok()?;
    Some((h[0], b))
}

// ---------------------------------------------------------------- the caller's side

pub fn ask(args: &[String]) -> Res<i32> {
    ask_on(COMMAND_PIPE, args, std::io::stdin(), &mut std::io::stdout(), &mut std::io::stderr())
}

pub fn ask_on(pipe: &str, args: &[String], mut input: impl Read + Send + 'static, out: &mut dyn Write, err: &mut dyn Write) -> Res<i32> {
    let d = Arc::new(Duplex::open(pipe)?);
    let dir = std::env::current_dir().map_err(|e| e.to_string())?;
    (&*d).write_all(format!("{}\n", json!({"do": "command", "dir": dir.to_string_lossy(), "args": args})).as_bytes()).map_err(|e| e.to_string())?;
    let mut r = BufReader::new(&*d);
    let a: Value = serde_json::from_str(&win::read_line(&mut r, MAX_LINE)?.ok_or("The Siyaji service closed the connection.")?).map_err(|e| e.to_string())?;
    if a["ok"] != true {
        return Err(a["error"].as_str().unwrap_or("The Siyaji service refused.").into());
    }
    let to = d.clone();
    std::thread::spawn(move || {
        let mut b = vec![0; MAX_PIECE];
        while let Ok(n @ 1..) = input.read(&mut b) {
            if (&*to).write_all(&piece(0, &b[..n])).is_err() {
                return;
            }
        }
        let _ = (&*to).write_all(&piece(4, &[]));
    });
    while let Some((kind, b)) = next(&mut r) {
        match kind {
            1 => _ = out.write_all(&b).and_then(|_| out.flush()),
            2 => _ = err.write_all(&b).and_then(|_| err.flush()),
            3 if b.len() == 4 => return Ok(i32::from_le_bytes(b.try_into().unwrap())),
            _ => {}
        }
    }
    Err("The Siyaji service stopped before the command ended.".into())
}

// ---------------------------------------------------------------- the service's side

pub fn serve(s: &Server, d: Duplex) {
    let d = Arc::new(d);
    let mut r = BufReader::new(&*d);
    let started = (|| {
        let v: Value = serde_json::from_str(&win::read_line(&mut r, MAX_LINE)?.ok_or("no request")?).map_err(|e| format!("the request can't be read: {e}"))?;
        if v["do"] != "command" {
            return Err("this pipe runs commands only".to_string());
        }
        let args = strings(&v["args"]).filter(|a| !a.is_empty()).ok_or("the command is missing")?;
        let dir = v["dir"].as_str().ok_or("the folder is missing")?;
        let c = Caller::of(&d)?;
        if c.system {
            return Err("Only a signed-in user can run a command.".into());
        }
        let app = write_down(s, &c, dir, &args)?;
        start(s, &c, dir, &args, app)
    })();
    let (process, job, input, outs) = match started {
        Ok(x) => x,
        Err(e) => {
            let _ = (&*d).write_all(format!("{}\n", failed(e)).as_bytes());
            return d.finish();
        }
    };
    let _ = (&*d).write_all(b"{\"ok\":true}\n");
    let (to, done) = (Arc::new(Mutex::new(())), Arc::new(AtomicBool::new(false)));
    let (tell, ended) = mpsc::channel();
    for (kind, h) in [(1, outs.0), (2, outs.1)] {
        let (d, to, tell, done) = (d.clone(), to.clone(), tell.clone(), done.clone());
        std::thread::spawn(move || {
            let mut b = vec![0; MAX_PIECE];
            // something the command left running may write on after the end; that is read and dropped, so it isn't stopped
            while let n @ 1.. = win::read(&h, &mut b) {
                let _one = to.lock().unwrap();
                if !done.load(SeqCst) {
                    let _ = (&*d).write_all(&piece(kind, &b[..n]));
                }
            }
            let _ = tell.send(());
        });
    }
    std::thread::scope(|all| {
        all.spawn(|| {
            let mut input = Some(input);
            loop {
                match next(&mut r) {
                    Some((0, b)) => _ = input.as_ref().map(|i| win::write_all(i, &b)),
                    Some(_) => input = None,
                    None => break,
                }
            }
            if !done.load(SeqCst) {
                job.stop(); // the caller is gone, like Ctrl+C
            }
        });
        let code = win::wait_end(&process);
        for _ in 0..2 {
            let _ = ended.recv_timeout(Duration::from_secs(2));
        }
        {
            let _one = to.lock().unwrap();
            done.store(true, SeqCst);
            let _ = (&*d).write_all(&piece(3, &code.to_le_bytes()));
        }
        d.finish();
        d.hang_up();
    });
}

type Started = (Handle, Job, Arc<Handle>, (Arc<Handle>, Arc<Handle>));

fn start(s: &Server, c: &Caller, dir: &str, args: &[String], app: Option<u64>) -> Res<Started> {
    let ((in_r, in_w), (out_r, out_w), (err_r, err_w)) = (win::pipe()?, win::pipe()?, win::pipe()?);
    let all: Vec<String> = ["--direct", dir].into_iter().map(String::from).chain(args.iter().cloned()).collect();
    let p = win::start_paused(c.token()?, &s.setup.pcbash.to_string_lossy(), &all, None, Some([in_r.0, out_w.0, err_w.0]))?;
    let job = Job::new()?;
    if let Some(a) = app {
        s.fence_command(p.pid, a)?; // while it still waits; with an error it never runs
    }
    Ok((p.go(&job)?, job, in_w, (out_r, err_r)))
}

/// Every command goes into the log, because pcbash doesn't check who calls. If it can't be written down, it doesn't run.
/// Returns the app that the caller is fenced in as.
fn write_down(s: &Server, c: &Caller, dir: &str, args: &[String]) -> Res<Option<u64>> {
    let (what, path) = match args[0].as_str() {
        w @ ("read" | "write" | "edit" | "list") => (w, args.get(1).filter(|_| args.len() > 1)),
        "search" => ("search", args.iter().skip(2).find(|a| *a != "-i")),
        _ => ("run", None),
    };
    let path = path.map_or(dir.to_string(), |p| std::path::Path::new(dir).join(p).to_string_lossy().into());
    let who = win::program_of(c.pid).unwrap_or_default();
    let parent = win::line_up(c.pid).get(1).and_then(|p| win::program_of(*p)).unwrap_or_default();
    let app = {
        let i = s.inner.lock().unwrap();
        s.calls_for(&i, c.pid).map(|id| (id, Server::name(&i, id)))
    };
    let fenced = app.as_ref().map(|a| a.0);
    let file = |p: &str| p.rsplit('\\').next().unwrap_or("").to_string();
    let (app, name) = app.unwrap_or((0, if parent.is_empty() { file(&who) } else { file(&parent) }));
    let mut l = LogLine { time: log::time(log::now()), app, name, pid: c.pid, part: "command".into(), what: what.into(), path, times: 1, ..Default::default() };
    // for an edit: which file, not the text
    let text = if matches!(what, "run" | "search") { args.join(" ") } else { args.iter().take(2).cloned().collect::<Vec<_>>().join(" ") };
    l.more.insert("command".into(), json!(text.chars().take(4000).collect::<String>()));
    s.log.add(vec![l]).map(|_| fenced)
}
