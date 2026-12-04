//! End-to-end: drive the real binary the way Playdown will (through
//! `connect` pipes), each test with its own state folder and daemon.

use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

const WAIT: Duration = Duration::from_secs(10);

/// The binary under test. `PLAYDOWN_SERVER_BIN` points a cross-built test
/// run at a binary copied to another machine.
fn bin() -> String {
    std::env::var("PLAYDOWN_SERVER_BIN")
        .unwrap_or_else(|_| env!("CARGO_BIN_EXE_playdown-server").into())
}

struct Env {
    dir: PathBuf,
    idle: &'static str,
}

impl Env {
    fn new(name: &str) -> Env {
        Env::with_idle(name, "60")
    }
    fn with_idle(name: &str, idle: &'static str) -> Env {
        let dir = std::env::temp_dir().join(format!("pds-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Env { dir, idle }
    }
    fn cmd(&self, args: &[&str]) -> Command {
        let mut c = Command::new(bin());
        c.args(args)
            .env("PLAYDOWN_SERVER_DIR", &self.dir)
            .env("PLAYDOWN_SERVER_IDLE_SECS", self.idle)
            .env("SHELL", "/bin/sh");
        c
    }
    fn connect(&self) -> Conn {
        self.connect_env(&[])
    }
    fn connect_env(&self, extra: &[(&str, &str)]) -> Conn {
        let mut cmd = self.cmd(&["connect"]);
        cmd.envs(extra.iter().copied());
        let mut child = cmd
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let stdin = child.stdin.take().unwrap();
        let stdout = child.stdout.take().unwrap();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            for l in BufReader::new(stdout).lines() {
                let Ok(l) = l else { break };
                if let Ok(v) = serde_json::from_str::<Value>(&l) {
                    if tx.send(v).is_err() {
                        break;
                    }
                }
            }
        });
        Conn {
            child,
            stdin: Some(stdin),
            rx,
            out: HashMap::new(),
        }
    }
    fn run(&self, args: &[&str]) -> (i32, String) {
        let o = self.cmd(args).output().unwrap();
        (
            o.status.code().unwrap_or(-1),
            String::from_utf8_lossy(&o.stdout).into_owned(),
        )
    }
}

impl Drop for Env {
    fn drop(&mut self) {
        let _ = self.cmd(&["stop"]).output();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

struct Conn {
    child: Child,
    stdin: Option<ChildStdin>,
    rx: mpsc::Receiver<Value>,
    /// Decoded output seen so far, per session.
    out: HashMap<String, String>,
}

impl Conn {
    fn send(&mut self, v: Value) {
        let s = self.stdin.as_mut().unwrap();
        writeln!(s, "{v}").unwrap();
        s.flush().unwrap();
    }
    fn input(&mut self, id: &str, text: &str) {
        self.send(json!({ "op": "input", "id": id, "data": B64.encode(text) }));
    }
    fn next(&mut self, until: Instant) -> Option<Value> {
        let left = until.checked_duration_since(Instant::now())?;
        let v = self.rx.recv_timeout(left).ok()?;
        if v["ev"] == "output" {
            let data = B64.decode(v["data"].as_str().unwrap()).unwrap();
            self.out
                .entry(v["id"].as_str().unwrap().to_string())
                .or_default()
                .push_str(&String::from_utf8_lossy(&data));
        }
        Some(v)
    }
    /// The first event matching `pred` (others are kept as output or skipped).
    fn wait(&mut self, what: &str, pred: impl Fn(&Value) -> bool) -> Value {
        let until = Instant::now() + WAIT;
        while let Some(v) = self.next(until) {
            if pred(&v) {
                return v;
            }
        }
        panic!("timed out waiting for {what}");
    }
    fn wait_ev(&mut self, ev: &str) -> Value {
        self.wait(ev, |v| v["ev"] == ev)
    }
    fn wait_output(&mut self, id: &str, needle: &str) {
        let until = Instant::now() + WAIT;
        loop {
            if self.out.get(id).is_some_and(|o| o.contains(needle)) {
                return;
            }
            if self.next(until).is_none() {
                panic!(
                    "timed out waiting for {needle:?} in {id}; got {:?}",
                    self.out.get(id)
                );
            }
        }
    }
    fn hello(&mut self) -> Value {
        self.send(json!({ "op": "hello", "v": 1, "name": "test" }));
        self.wait_ev("hello")
    }
    fn open(&mut self, id: &str, cwd: &str) {
        self.send(json!({ "op": "open", "id": id, "cwd": cwd, "cols": 100, "rows": 30, "req": 7 }));
        let v = self.wait("opened", |v| v["ev"] == "opened" || v["ev"] == "error");
        assert_eq!(v["ev"], "opened", "{v}");
        assert_eq!(v["req"], 7);
    }
    fn sessions(&mut self) -> Vec<Value> {
        self.send(json!({ "op": "sessions" }));
        self.wait_ev("sessions")["sessions"]
            .as_array()
            .unwrap()
            .clone()
    }
    /// Drop the pipe the way a dead SSH link would.
    fn kill(mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
    /// Close stdin and let `connect` exit on its own.
    fn hang_up(mut self) {
        drop(self.stdin.take());
        let until = Instant::now() + WAIT;
        while Instant::now() < until {
            if let Ok(Some(_)) = self.child.try_wait() {
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        panic!("connect did not exit after its stdin closed");
    }
}

impl Drop for Conn {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// The process exists, zombie or not (a zombie child of the daemon would
/// mean the daemon didn't reap it).
fn alive(pid: i64) -> bool {
    unsafe { libc::kill(pid as i32, 0) == 0 }
}

/// The process exists and isn't a zombie. For the daemon itself, whose
/// parent (init, or a container's shell) reaps it on its own schedule.
fn running(pid: i64) -> bool {
    if let Ok(stat) = std::fs::read_to_string(format!("/proc/{pid}/stat")) {
        return stat
            .rfind(')')
            .is_some_and(|i| !stat[i + 1..].trim_start().starts_with('Z'));
    }
    alive(pid)
}

/// A `sleep` command line unique to this test run, so `pgrep` can't match
/// another run's (or another test's) process.
fn nap(tag: u32) -> String {
    format!("sleep {tag}{:07}", std::process::id())
}

fn wait_started(pattern: &str) {
    let until = Instant::now() + WAIT;
    while !pgrep(pattern) {
        assert!(Instant::now() < until, "{pattern} never started");
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn wait_gone(what: &str, check: impl Fn() -> bool) {
    let until = Instant::now() + WAIT;
    while Instant::now() < until {
        if !check() {
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    panic!("{what} is still there");
}

fn pgrep(pattern: &str) -> bool {
    Command::new("pgrep")
        .args(["-f", pattern])
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

#[test]
fn version_and_hello() {
    let env = Env::new("hello");
    let (code, out) = env.run(&["--version"]);
    assert_eq!(code, 0);
    assert!(
        out.contains(env!("CARGO_PKG_VERSION")) && out.contains("protocol 1"),
        "{out}"
    );
    let mut c = env.connect();
    let h = c.hello();
    assert_eq!(h["v"], 1);
    assert_eq!(h["app"], "playdown-server");
    assert_eq!(h["version"], env!("CARGO_PKG_VERSION"));
    assert!(h["home"].as_str().is_some_and(|s| !s.is_empty()));
    c.send(json!({ "op": "ping", "req": "p1" }));
    assert_eq!(c.wait_ev("pong")["req"], "p1");
}

#[test]
fn session_survives_a_dropped_link() {
    let env = Env::new("survive");
    let cwd = env.dir.to_str().unwrap().to_string();
    let mut a = env.connect();
    let pid = a.hello()["pid"].clone();
    a.open("t1", &cwd);
    a.input("t1", "echo pd-$((40+2))\r");
    a.wait_output("t1", "pd-42");
    a.kill(); // SSH link gone, no goodbye

    let mut b = env.connect();
    assert_eq!(b.hello()["pid"], pid, "same daemon after reconnecting");
    let list = b.sessions();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0]["id"], "t1");
    assert_eq!(list[0]["cwd"], cwd.as_str());
    b.send(json!({ "op": "attach", "id": "t1" }));
    let sb = b.wait_ev("scrollback");
    let replay =
        String::from_utf8_lossy(&B64.decode(sb["data"].as_str().unwrap()).unwrap()).into_owned();
    assert!(
        replay.contains("pd-42"),
        "scrollback replays the earlier output: {replay:?}"
    );
    b.input("t1", "echo back-$((1+1))\r");
    b.wait_output("t1", "back-2");
}

#[test]
fn exit_and_close_leave_no_process_behind() {
    let env = Env::new("reap");
    let cwd = env.dir.to_str().unwrap().to_string();
    let mut c = env.connect();
    c.hello();

    // The shell exits by itself.
    c.open("e1", &cwd);
    c.input("e1", "exit 3\r");
    let ex = c.wait("exit of e1", |v| v["ev"] == "exit" && v["id"] == "e1");
    assert_eq!(ex["code"], 3);
    assert_eq!(ex["closed"], false);

    // Closed while a foreground job runs: the job and the shell both go.
    c.open("e2", &cwd);
    let pid = c.sessions().iter().find(|s| s["id"] == "e2").unwrap()["pid"]
        .as_i64()
        .unwrap();
    let job = nap(1);
    c.input("e2", &format!("{job}\r"));
    wait_started(&job);
    c.send(json!({ "op": "close", "id": "e2" }));
    let ex = c.wait("exit of e2", |v| v["ev"] == "exit" && v["id"] == "e2");
    assert_eq!(ex["closed"], true);
    wait_gone("the foreground job", || pgrep(&job));
    // kill(pid, 0) still succeeds on a zombie, so this also proves the reap.
    wait_gone("the shell", || alive(pid));
    assert!(c.sessions().is_empty());
}

#[test]
fn idle_daemon_exits_by_itself() {
    let env = Env::with_idle("idle", "2");
    let cwd = env.dir.to_str().unwrap().to_string();
    let mut c = env.connect();
    let pid = c.hello()["pid"].as_i64().unwrap();
    c.open("i1", &cwd);
    c.input("i1", "exit\r");
    c.wait("exit", |v| v["ev"] == "exit");
    c.hang_up();
    wait_gone("the idle daemon", || running(pid));
    assert!(
        !env.dir.join("daemon.sock").exists(),
        "socket removed on exit"
    );
    let (code, out) = env.run(&["status"]);
    assert_eq!((code, out.trim()), (3, "not running"));
}

#[test]
fn a_daemon_with_sessions_does_not_idle_out() {
    let env = Env::with_idle("busy", "2");
    let cwd = env.dir.to_str().unwrap().to_string();
    let mut c = env.connect();
    let pid = c.hello()["pid"].as_i64().unwrap();
    c.open("b1", &cwd);
    c.hang_up();
    std::thread::sleep(Duration::from_secs(4));
    assert!(running(pid), "a session is open, so the daemon stays");
    let (code, out) = env.run(&["status"]);
    assert_eq!(code, 0);
    assert!(out.contains("1 session(s)") && out.contains("b1"), "{out}");
}

#[test]
fn concurrent_connects_share_one_daemon() {
    let env = Env::new("one");
    let mut a = env.connect();
    let mut b = env.connect();
    let pa = a.hello()["pid"].clone();
    let pb = b.hello()["pid"].clone();
    assert_eq!(pa, pb);
    // Both see a session either one opens.
    let cwd = env.dir.to_str().unwrap().to_string();
    a.open("o1", &cwd);
    let snap = b.wait("sessions with o1", |v| {
        v["ev"] == "sessions" && v["sessions"].as_array().is_some_and(|l| l.len() == 1)
    });
    assert_eq!(snap["sessions"][0]["id"], "o1");
}

#[test]
fn stop_closes_sessions_and_exits() {
    let env = Env::new("stop");
    let cwd = env.dir.to_str().unwrap().to_string();
    let mut c = env.connect();
    let pid = c.hello()["pid"].as_i64().unwrap();
    c.open("s1", &cwd);
    // A job that ignores the hangup: stop must still take it down.
    let job = nap(2);
    c.input("s1", &format!("sh -c 'trap \"\" HUP; exec {job}'\r"));
    wait_started(&job);
    let (code, out) = env.run(&["stop"]);
    assert_eq!((code, out.trim()), (0, "stopped"));
    c.wait_ev("bye");
    // Its sessions are gone before it exits; the exit itself is the last step.
    wait_gone("the daemon", || running(pid));
    assert!(
        !pgrep(&job),
        "the session's job is gone before the daemon exits"
    );
}

#[test]
fn bad_requests_get_errors_and_keep_the_link() {
    let env = Env::new("bad");
    let mut c = env.connect();
    c.hello();
    c.send(json!({ "op": "nope" }));
    assert!(c.wait_ev("error")["msg"]
        .as_str()
        .unwrap()
        .contains("unknown op"));
    c.send(json!({ "op": "open", "id": "x", "cwd": "/no/such/folder/here" }));
    assert!(c.wait_ev("error")["msg"]
        .as_str()
        .unwrap()
        .contains("no such folder"));
    c.send(json!({ "op": "open", "id": "../bad" }));
    assert_eq!(c.wait_ev("error")["op"], "open");
    c.send(json!({ "op": "input", "id": "missing", "data": "aGk=" }));
    assert!(c.wait_ev("error")["msg"]
        .as_str()
        .unwrap()
        .contains("no session"));
    {
        let s = c.stdin.as_mut().unwrap();
        writeln!(s, "this is not json").unwrap();
    }
    assert!(c.wait_ev("error")["msg"].as_str().unwrap().contains("JSON"));
    let cwd = env.dir.to_str().unwrap().to_string();
    c.open("ok", &cwd);
    c.send(json!({ "op": "open", "id": "ok", "cwd": cwd }));
    assert!(c.wait_ev("error")["msg"]
        .as_str()
        .unwrap()
        .contains("already exists"));
    c.send(json!({ "op": "resize", "id": "ok", "cols": 80 }));
    assert!(c.wait_ev("error")["msg"]
        .as_str()
        .unwrap()
        .contains("required"));
    assert_eq!(c.hello()["v"], 1, "still talking after all that");
}

#[test]
fn resize_reaches_the_program() {
    let env = Env::new("resize");
    let cwd = env.dir.to_str().unwrap().to_string();
    let mut c = env.connect();
    c.hello();
    c.open("r1", &cwd);
    c.send(json!({ "op": "resize", "id": "r1", "cols": 123, "rows": 45 }));
    c.input("r1", "stty size\r");
    c.wait_output("r1", "45 123");
    let s = c.sessions();
    assert_eq!(
        (s[0]["cols"].as_i64(), s[0]["rows"].as_i64()),
        (Some(123), Some(45))
    );
}

#[test]
fn close_takes_down_jobs_that_ignore_the_hangup() {
    let env = Env::new("hup");
    let cwd = env.dir.to_str().unwrap().to_string();
    let mut c = env.connect();
    c.hello();
    c.open("h1", &cwd);
    let (bg, fg) = (nap(3), nap(4));
    // A background job (dash doesn't pass SIGHUP on to jobs) and a
    // foreground one that ignores it.
    c.input("h1", &format!("{bg} &\r"));
    c.input("h1", &format!("sh -c 'trap \"\" HUP; exec {fg}'\r"));
    wait_started(&bg);
    wait_started(&fg);
    c.send(json!({ "op": "close", "id": "h1" }));
    c.wait("exit of h1", |v| v["ev"] == "exit" && v["id"] == "h1");
    wait_gone("the background job", || pgrep(&bg));
    wait_gone("the job that ignores SIGHUP", || pgrep(&fg));
}

#[test]
fn input_for_a_busy_program_never_blocks_the_link() {
    let env = Env::new("paste");
    let cwd = env.dir.to_str().unwrap().to_string();
    let mut c = env.connect();
    c.hello();
    c.open("p1", &cwd);
    let job = nap(5);
    // Raw mode, like a full-screen program: the terminal holds a few KB of
    // unread input and then stops taking more (line mode would drop it).
    // sleep never reads it.
    c.input("p1", &format!("stty raw -echo; {job}\r"));
    wait_started(&job);
    let chunk = "a".repeat(30 * 1024);
    for _ in 0..10 {
        c.input("p1", &chunk); // 300 KB, far more than a terminal buffers
    }
    let t = Instant::now();
    c.send(json!({ "op": "ping", "req": "after-paste" }));
    let pong = c.wait("pong", |v| v["ev"] == "pong");
    assert_eq!(pong["req"], "after-paste");
    assert!(
        t.elapsed() < Duration::from_secs(2),
        "pong took {:?}",
        t.elapsed()
    );
    // Past 4 MiB waiting, input is refused instead of piling up.
    let big = "b".repeat(2560 * 1024);
    c.input("p1", &big);
    c.input("p1", &big);
    let err = c.wait("refusal", |v| v["ev"] == "error");
    assert!(
        err["msg"].as_str().unwrap().contains("isn't reading"),
        "{err}"
    );
    c.send(json!({ "op": "close", "id": "p1" }));
    c.wait("exit of p1", |v| v["ev"] == "exit" && v["id"] == "p1");
    wait_gone("the busy job", || pgrep(&job));
}

#[test]
fn sessions_get_a_live_agent_link_and_no_stale_ssh_vars() {
    let env = Env::new("agent");
    let cwd = env.dir.to_str().unwrap().to_string();
    let agent = env.dir.join("forwarded-agent");
    std::fs::write(&agent, "").unwrap();
    let mut c = env.connect_env(&[
        ("SSH_AUTH_SOCK", agent.to_str().unwrap()),
        ("SSH_CONNECTION", "10.0.0.1 50000 10.0.0.2 22"),
    ]);
    c.hello();
    let link = env.dir.join("agent.sock");
    assert_eq!(
        std::fs::read_link(&link).unwrap(),
        agent,
        "connect points agent.sock at its agent"
    );
    c.open("a1", &cwd);
    c.input(
        "a1",
        "echo \"A=$SSH_AUTH_SOCK C=${SSH_CONNECTION:-none}\"\r",
    );
    c.wait_output("a1", &format!("A={} C=none", link.display()));
}

// ---- the file channel (`fs`) and uploads (`recv`) ------------------------

/// A `playdown-server fs` the way the app runs it over its second channel.
struct Files {
    child: Child,
    stdin: Option<ChildStdin>,
    rx: mpsc::Receiver<Value>,
    next: u64,
    /// `{"ev":"fs"}` events seen while waiting for replies.
    events: Vec<Value>,
}

impl Files {
    fn start(env: &Env) -> Files {
        let mut child = Command::new(bin())
            .arg("fs")
            .env("PLAYDOWN_TRASH", env.dir.join("trash"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let stdin = child.stdin.take();
        let stdout = child.stdout.take().unwrap();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            for l in BufReader::new(stdout).lines() {
                let Ok(l) = l else { break };
                if tx.send(serde_json::from_str::<Value>(&l).unwrap()).is_err() {
                    break;
                }
            }
        });
        Files {
            child,
            stdin,
            rx,
            next: 1,
            events: Vec::new(),
        }
    }
    /// Send a request, return its reply.
    fn ask(&mut self, mut v: Value) -> Value {
        let req = self.next;
        self.next += 1;
        v["req"] = json!(req);
        let s = self.stdin.as_mut().unwrap();
        writeln!(s, "{v}").unwrap();
        s.flush().unwrap();
        let until = Instant::now() + WAIT;
        loop {
            let left = until
                .checked_duration_since(Instant::now())
                .expect("no reply");
            let r = self.rx.recv_timeout(left).expect("no reply");
            if r["req"] == req {
                return r;
            }
            self.events.push(r);
        }
    }
    fn ok(&mut self, v: Value) -> Value {
        let r = self.ask(v.clone());
        assert!(r["error"].is_null(), "{v} -> {r}");
        r
    }
    fn err(&mut self, v: Value) -> String {
        let r = self.ask(v.clone());
        r["error"]
            .as_str()
            .unwrap_or_else(|| panic!("{v} should fail: {r}"))
            .to_string()
    }
    /// The next change event naming a path that contains `needle`.
    #[cfg(target_os = "linux")]
    fn wait_change(&mut self, needle: &str) -> Value {
        let hit = |e: &Value| {
            e["paths"]
                .as_array()
                .is_some_and(|a| a.iter().any(|p| p.as_str().unwrap_or("").contains(needle)))
        };
        if let Some(i) = self.events.iter().position(hit) {
            return self.events.drain(..=i).next_back().unwrap();
        }
        let until = Instant::now() + WAIT;
        while let Some(left) = until.checked_duration_since(Instant::now()) {
            match self.rx.recv_timeout(left) {
                Ok(e) if e["ev"] == "fs" && hit(&e) => return e,
                Ok(_) => {}
                Err(_) => break,
            }
        }
        panic!("no change event for {needle}");
    }
}

impl Drop for Files {
    fn drop(&mut self) {
        drop(self.stdin.take());
        let until = Instant::now() + WAIT;
        while Instant::now() < until {
            if let Ok(Some(_)) = self.child.try_wait() {
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
        panic!("fs did not exit after its stdin closed");
    }
}

fn p(dir: &std::path::Path, rel: &str) -> String {
    dir.join(rel).to_string_lossy().into_owned()
}

#[test]
fn files_can_be_listed_edited_moved_and_trashed() {
    let env = Env::new("files");
    let w = env.dir.join("work");
    std::fs::create_dir_all(w.join("node_modules/x")).unwrap();
    std::fs::create_dir_all(w.join("Zeta")).unwrap();
    std::fs::write(w.join("Zeta/inner.md"), "inner\n").unwrap();
    std::fs::write(w.join("b.md"), "# Bee\nfind the Needle here\n").unwrap();
    std::fs::write(w.join("A.txt"), "a").unwrap();
    std::os::unix::fs::symlink(&w, w.join("loop")).unwrap();
    let mut f = Files::start(&env);

    // Home and real paths.
    let home = f.ok(json!({ "op": "realpath", "path": "~" }));
    assert_eq!(home["dir"], true);
    assert!(f
        .err(json!({ "op": "read", "path": "relative.md" }))
        .contains("absolute"));

    // The tree: folders first, case-insensitive, heavy folders left out,
    // a symlinked folder without its contents.
    let t = f.ok(json!({ "op": "tree", "path": p(&w, "") }));
    let names: Vec<&str> = t["tree"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n["n"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["loop", "Zeta", "A.txt", "b.md"], "{t}");
    assert_eq!(t["tree"][0]["c"], json!([]));
    assert_eq!(t["tree"][1]["c"], json!([{ "n": "inner.md" }]));
    assert_eq!(t["truncated"], false);

    // Read, then save against the stamp it was read at.
    let r = f.ok(json!({ "op": "read", "path": p(&w, "b.md") }));
    assert_eq!(
        B64.decode(r["data"].as_str().unwrap()).unwrap(),
        b"# Bee\nfind the Needle here\n"
    );
    let stamp = r["stamp"].as_str().unwrap().to_string();
    assert_eq!(
        f.ok(json!({ "op": "stat", "path": p(&w, "b.md") }))["stamp"],
        stamp
    );
    // (A permission change doesn't make it a different version.)
    std::fs::set_permissions(
        w.join("b.md"),
        std::os::unix::fs::PermissionsExt::from_mode(0o640),
    )
    .unwrap();
    let saved = f.ok(json!({ "op": "write", "path": p(&w, "b.md"), "data": B64.encode("v2\n"), "expect": stamp }));
    assert_eq!(std::fs::read_to_string(w.join("b.md")).unwrap(), "v2\n");
    let mode = std::os::unix::fs::PermissionsExt::mode(
        &std::fs::metadata(w.join("b.md")).unwrap().permissions(),
    );
    assert_eq!(mode & 0o777, 0o640, "a save keeps the file's permissions");
    // Changed on the server since: the next save is refused, not lost.
    std::thread::sleep(Duration::from_millis(20));
    std::fs::write(w.join("b.md"), "edited by an agent\n").unwrap();
    let c = f.ask(json!({ "op": "write", "path": p(&w, "b.md"), "data": B64.encode("v3\n"), "expect": saved["stamp"] }));
    assert_eq!(c["conflict"], true, "{c}");
    assert_eq!(
        std::fs::read_to_string(w.join("b.md")).unwrap(),
        "edited by an agent\n"
    );
    // Without `expect` (the user chose to overwrite) it goes through.
    f.ok(json!({ "op": "write", "path": p(&w, "b.md"), "data": B64.encode("v3\n") }));
    assert_eq!(std::fs::read_to_string(w.join("b.md")).unwrap(), "v3\n");
    // No temporary files left next to it.
    let left: Vec<String> = std::fs::read_dir(&w)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.contains(".pd-"))
        .collect();
    assert!(left.is_empty(), "{left:?}");
    // Saving through a symlink keeps the link.
    std::os::unix::fs::symlink(w.join("A.txt"), w.join("alias.txt")).unwrap();
    f.ok(json!({ "op": "write", "path": p(&w, "alias.txt"), "data": B64.encode("via link") }));
    assert!(std::fs::symlink_metadata(w.join("alias.txt"))
        .unwrap()
        .file_type()
        .is_symlink());
    assert_eq!(
        std::fs::read_to_string(w.join("A.txt")).unwrap(),
        "via link"
    );

    // New folder and file; names already taken are refused.
    f.ok(json!({ "op": "mkdir", "path": p(&w, "docs/2026") }));
    assert!(w.join("docs/2026").is_dir());
    assert!(f
        .err(json!({ "op": "mkdir", "path": p(&w, "docs") }))
        .contains("already exists"));
    f.ok(json!({ "op": "create", "path": p(&w, "docs/new.md") }));
    assert!(f
        .err(json!({ "op": "create", "path": p(&w, "docs/new.md") }))
        .contains("already exists"));

    // Rename, never over something else.
    f.ok(json!({ "op": "rename", "from": p(&w, "docs/new.md"), "to": p(&w, "docs/2026/plan.md") }));
    assert!(w.join("docs/2026/plan.md").is_file());
    assert!(f
        .err(json!({ "op": "rename", "from": p(&w, "A.txt"), "to": p(&w, "b.md") }))
        .contains("already exists"));

    // Search: case-insensitive, absolute paths, heavy folders skipped.
    std::fs::write(w.join("node_modules/x/n.md"), "needle in modules").unwrap();
    let s = f.ok(json!({ "op": "search", "path": p(&w, ""), "query": "NEEDLE" }));
    assert_eq!(
        s["matches"],
        json!([]),
        "v3 replaced the line; nothing outside node_modules has it"
    );
    std::fs::write(w.join("Zeta/inner.md"), "one\ntwo needle\n").unwrap();
    let s = f.ok(json!({ "op": "search", "path": p(&w, ""), "query": "NEEDLE" }));
    assert_eq!(
        s["matches"],
        json!([{ "path": p(&w, "Zeta/inner.md"), "line": 1, "text": "two needle" }])
    );
    assert_eq!(s["partial"], false);

    // Trash: moved under the trash folder with the time in front.
    let tr = f.ok(json!({ "op": "trash", "path": p(&w, "docs") }));
    assert!(!w.join("docs").exists());
    let to = std::path::PathBuf::from(tr["to"].as_str().unwrap());
    assert_eq!(to.parent().unwrap(), env.dir.join("trash"));
    assert!(to.file_name().unwrap().to_string_lossy().ends_with("-docs"));
    assert!(to.join("2026/plan.md").is_file());
    assert!(f
        .err(json!({ "op": "trash", "path": p(&w, "docs") }))
        .contains("doesn't exist"));

    // A folder isn't read as a file, nor a pipe (it would never end).
    assert!(f
        .err(json!({ "op": "read", "path": p(&w, "Zeta") }))
        .contains("is a folder"));
    assert!(Command::new("mkfifo")
        .arg(w.join("pipe"))
        .status()
        .unwrap()
        .success());
    assert!(f
        .err(json!({ "op": "read", "path": p(&w, "pipe") }))
        .contains("regular file"));

    // A file with a second hard link is saved in place: both names still
    // show the same (new) text.
    std::fs::write(w.join("linked.md"), "one").unwrap();
    std::fs::hard_link(w.join("linked.md"), w.join("twin.md")).unwrap();
    f.ok(json!({ "op": "write", "path": p(&w, "linked.md"), "data": B64.encode("two") }));
    assert_eq!(std::fs::read_to_string(w.join("twin.md")).unwrap(), "two");

    // A line too long to take is skipped; the channel keeps working.
    {
        let s = f.stdin.as_mut().unwrap();
        let long = vec![b'x'; (16 << 20) + 10];
        s.write_all(&long).unwrap();
        s.write_all(b"\n").unwrap();
    }
    assert_eq!(f.ok(json!({ "op": "ping" }))["ok"], true);
}

#[test]
fn requests_sent_before_the_end_are_still_answered() {
    let env = Env::new("drain");
    let w = env.dir.join("d");
    std::fs::create_dir_all(&w).unwrap();
    let mut f = Files::start(&env);
    {
        let s = f.stdin.as_mut().unwrap();
        for i in 0..20 {
            let name = format!("f{i}.txt");
            writeln!(s, "{}", json!({ "op": "write", "req": i + 1, "path": p(&w, &name), "data": B64.encode("x") })).unwrap();
        }
    }
    drop(f.stdin.take());
    let mut answered = 0;
    while let Ok(r) = f.rx.recv_timeout(WAIT) {
        assert!(r["error"].is_null(), "{r}");
        answered += 1;
    }
    assert_eq!(answered, 20);
    assert_eq!(std::fs::read_dir(&w).unwrap().count(), 20);
}

/// Run `recv`, feeding it `input`; returns its output lines and exit code.
fn recv(env: &Env, input: &[u8]) -> (Vec<Value>, i32) {
    let _ = env;
    let mut child = Command::new(bin())
        .arg("recv")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let data = input.to_vec();
    let writer = std::thread::spawn(move || {
        let _ = stdin.write_all(&data);
    });
    let o = child.wait_with_output().unwrap();
    writer.join().unwrap();
    let lines = String::from_utf8_lossy(&o.stdout)
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    (lines, o.status.code().unwrap_or(-1))
}

fn entry(out: &mut Vec<u8>, path: &str, data: &[u8]) {
    out.extend(
        format!(
            "{}\n",
            json!({ "path": path, "size": data.len(), "mode": 0o755 })
        )
        .as_bytes(),
    );
    out.extend(data);
}

#[test]
fn uploads_land_whole_and_never_overwrite() {
    let env = Env::new("recv");
    let to = env.dir.join("in");
    std::fs::create_dir_all(&to).unwrap();
    std::fs::write(to.join("photo.png"), "already here").unwrap();

    let big = vec![7u8; 600 * 1024];
    let mut input = format!("{}\n", json!({ "to": p(&to, "") })).into_bytes();
    entry(&mut input, "photo.png", b"new photo");
    input.extend(format!("{}\n", json!({ "path": "proj", "dir": true })).as_bytes());
    input.extend(format!("{}\n", json!({ "path": "proj/empty", "dir": true })).as_bytes());
    entry(&mut input, "proj/src/big.bin", &big);
    entry(&mut input, "proj/run.sh", b"#!/bin/sh\n");
    // Two dropped files with one name (from different folders): both land.
    entry(&mut input, "notes.txt", b"first");
    entry(&mut input, "notes.txt", b"second");
    input.extend(b"{\"end\":true}\n");
    let (out, code) = recv(&env, &input);
    assert_eq!(code, 0, "{out:?}");
    let done = out.last().unwrap();
    assert_eq!(done["done"], true, "{out:?}");
    assert_eq!(
        done["top"],
        json!([
            p(&to, "photo (1).png"),
            p(&to, "proj"),
            p(&to, "notes.txt"),
            p(&to, "notes (1).txt")
        ])
    );
    assert_eq!(
        std::fs::read_to_string(to.join("notes.txt")).unwrap(),
        "first"
    );
    assert_eq!(
        std::fs::read_to_string(to.join("notes (1).txt")).unwrap(),
        "second"
    );
    assert!(
        out.iter()
            .any(|v| v["got"].as_u64().is_some_and(|g| g >= 256 * 1024)),
        "progress: {out:?}"
    );
    assert_eq!(
        std::fs::read_to_string(to.join("photo.png")).unwrap(),
        "already here"
    );
    assert_eq!(
        std::fs::read_to_string(to.join("photo (1).png")).unwrap(),
        "new photo"
    );
    assert_eq!(std::fs::read(to.join("proj/src/big.bin")).unwrap(), big);
    assert!(to.join("proj/empty").is_dir());
    let mode = std::os::unix::fs::PermissionsExt::mode(
        &std::fs::metadata(to.join("proj/run.sh"))
            .unwrap()
            .permissions(),
    );
    assert_eq!(mode & 0o777, 0o755);

    // The same folder again: a second copy, not a merge.
    let mut again = format!("{}\n", json!({ "to": p(&to, "") })).into_bytes();
    entry(&mut again, "proj/x.txt", b"x");
    again.extend(b"{\"end\":true}\n");
    let (out, code) = recv(&env, &again);
    assert_eq!(code, 0);
    assert_eq!(out.last().unwrap()["top"], json!([p(&to, "proj (1)")]));

    // Cut off mid-file (cancel, dropped link): no half file stays.
    let mut cut = format!("{}\n", json!({ "to": p(&to, "") })).into_bytes();
    cut.extend(format!("{}\n", json!({ "path": "half.bin", "size": 1000 })).as_bytes());
    cut.extend(&[1u8; 400]);
    let (out, code) = recv(&env, &cut);
    assert_ne!(code, 0);
    assert!(out.last().unwrap()["error"]
        .as_str()
        .unwrap()
        .contains("cut off"));
    let names: Vec<String> = std::fs::read_dir(&to)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    assert!(!names.iter().any(|n| n.contains("half")), "{names:?}");

    // Paths that climb out of the target are refused.
    let mut evil = format!("{}\n", json!({ "to": p(&to, "") })).into_bytes();
    entry(&mut evil, "../escaped.txt", b"x");
    let (out, code) = recv(&env, &evil);
    assert_ne!(code, 0);
    assert!(out.last().unwrap()["error"]
        .as_str()
        .unwrap()
        .contains("bad path"));
    assert!(!env.dir.join("escaped.txt").exists());
}

#[cfg(target_os = "linux")]
#[test]
fn watched_folders_report_changes() {
    let env = Env::new("watch");
    let w = env.dir.join("w");
    std::fs::create_dir_all(w.join("sub")).unwrap();
    let mut f = Files::start(&env);
    let r = f.ok(json!({ "op": "watch", "paths": [p(&w, "")] }));
    assert_eq!(r["dirs"], 2, "{r}");
    std::fs::write(w.join("sub/a.md"), "x").unwrap();
    assert_eq!(f.wait_change("sub/a.md")["tree"], true, "a new file");
    std::thread::sleep(Duration::from_millis(300));
    std::fs::write(w.join("sub/a.md"), "edited").unwrap();
    assert_eq!(f.wait_change("sub/a.md")["tree"], false, "only edited");
    // A folder made after the watch started is watched too.
    std::fs::create_dir(w.join("later")).unwrap();
    std::thread::sleep(Duration::from_millis(100));
    std::fs::write(w.join("later/b.md"), "y").unwrap();
    f.wait_change("later/b.md");
    // Watching something else instead: the old folder goes quiet.
    let r = f.ok(json!({ "op": "watch", "paths": [p(&w, "sub")] }));
    assert_eq!(r["dirs"], 1, "{r}");
}
