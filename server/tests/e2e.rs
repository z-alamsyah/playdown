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
