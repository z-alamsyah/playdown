//! The session daemon: owns the PTYs, keeps each session's recent output,
//! and serves any number of clients (each one a `connect` pipe) over a
//! same-user Unix socket. JSON lines both ways; see SERVER_PROTOCOL.md.
//!
//! Plain threads, no async runtime. Per session: one PTY reader, one input
//! feeder, one waiter (it reaps, so no zombies). Per client: one reader and
//! one writer. Nothing blocking ever runs under the state lock.

use crate::{paths, ring::Ring, PROTOCOL, VERSION};
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use portable_pty::{native_pty_system, Child, ChildKiller, CommandBuilder, MasterPty, PtySize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{BufRead, BufReader, BufWriter, ErrorKind, Read, Write};
use std::net::Shutdown;
use std::os::fd::AsRawFd;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Output kept per session for a reattach (a few screens of a busy TUI).
const SCROLLBACK: usize = 512 * 1024;
/// What one client may have queued (lines, bytes). A client this far behind
/// is cut off rather than stalling every terminal; it reconnects and
/// replays the scrollback.
const CLIENT_QUEUE: usize = 4096;
const CLIENT_BYTES: usize = 16 * 1024 * 1024;
/// Input waiting for a program that isn't reading it (a big paste into a
/// busy program). Past this, input is refused instead of piling up.
const INPUT_BYTES: usize = 4 * 1024 * 1024;
/// Requests longer than this drop the client.
const MAX_LINE: usize = 8 * 1024 * 1024;
/// Seconds with no session and no client before the daemon exits.
const DEFAULT_IDLE_SECS: u64 = 300;
/// How long a closed session gets to exit on SIGHUP before SIGKILL.
const KILL_GRACE: Duration = Duration::from_secs(3);

struct Session {
    cwd: String,
    created: u64,
    pid: u32,
    cols: u16,
    rows: u16,
    master: Box<dyn MasterPty + Send>,
    /// Bytes for the PTY, written by the session's feeder thread: a write to
    /// a program that isn't reading blocks, and must block nobody else.
    input: mpsc::Sender<Vec<u8>>,
    input_queued: Arc<AtomicUsize>,
    killer: Box<dyn ChildKiller + Send + Sync>,
    scroll: Ring,
    closing: bool,
}

struct Client {
    tx: mpsc::SyncSender<Arc<str>>,
    queued: Arc<AtomicUsize>,
    /// To cut a client off at once, even mid-write.
    stream: UnixStream,
}

impl Client {
    /// Queue a line; false (and the connection cut) if the client is too far behind.
    fn offer(&self, l: &Arc<str>) -> bool {
        let n = l.len();
        if self.queued.load(Ordering::Relaxed) + n > CLIENT_BYTES
            || self.tx.try_send(l.clone()).is_err()
        {
            let _ = self.stream.shutdown(Shutdown::Both);
            return false;
        }
        self.queued.fetch_add(n, Ordering::Relaxed);
        true
    }
}

struct State {
    dir: PathBuf,
    sessions: HashMap<String, Session>,
    /// Creation order, so every client lists sessions the same way.
    order: Vec<String>,
    clients: HashMap<u64, Client>,
    next_client: u64,
    /// Shells not reaped yet (shutdown waits for this to reach 0).
    live: usize,
    idle_since: Option<Instant>,
    stopping: bool,
}

type Shared = Arc<Mutex<State>>;

/// Survive a panic in one thread instead of poisoning every other one.
fn lock(s: &Shared) -> MutexGuard<'_, State> {
    s.lock().unwrap_or_else(|e| e.into_inner())
}

fn line(v: Value) -> Arc<str> {
    let mut s = v.to_string();
    s.push('\n');
    s.into()
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn log(msg: impl std::fmt::Display) {
    eprintln!("[{}] {msg}", now_secs());
}

impl State {
    fn broadcast(&mut self, l: Arc<str>) {
        self.clients.retain(|_, c| c.offer(&l));
    }

    fn send_to(&mut self, client: u64, l: Arc<str>) {
        if self.clients.get(&client).is_some_and(|c| !c.offer(&l)) {
            self.clients.remove(&client);
        }
    }

    fn snapshot(&self) -> Value {
        let list: Vec<Value> = self
            .order
            .iter()
            .filter_map(|id| {
                self.sessions.get(id).map(|s| {
                    json!({
                        "id": id, "cwd": s.cwd, "pid": s.pid, "created": s.created,
                        "cols": s.cols, "rows": s.rows,
                    })
                })
            })
            .collect();
        json!({ "ev": "sessions", "sessions": list })
    }

    /// Start (or stop) the idle clock.
    fn touch(&mut self) {
        if self.sessions.is_empty() && self.clients.is_empty() {
            self.idle_since.get_or_insert_with(Instant::now);
        } else {
            self.idle_since = None;
        }
    }
}

static TERMINATE: AtomicBool = AtomicBool::new(false);

extern "C" fn on_terminate(_: libc::c_int) {
    TERMINATE.store(true, Ordering::SeqCst);
}

pub fn run() -> ExitCode {
    let dir = match paths::base_dir() {
        Ok(d) => d,
        Err(e) => {
            log(format!("cannot use the state folder: {e}"));
            return ExitCode::FAILURE;
        }
    };
    // One daemon per state folder. The lock lives as long as this process
    // and the OS releases it however we exit.
    let lock_file = match File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join(paths::LOCK))
    {
        Ok(f) => f,
        Err(e) => {
            log(format!("cannot open the lock file: {e}"));
            return ExitCode::FAILURE;
        }
    };
    if unsafe { libc::flock(lock_file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
        return ExitCode::SUCCESS; // another daemon already serves this folder
    }
    unsafe {
        libc::signal(libc::SIGHUP, libc::SIG_IGN);
        let handler = on_terminate as extern "C" fn(libc::c_int) as libc::sighandler_t;
        libc::signal(libc::SIGTERM, handler);
        libc::signal(libc::SIGINT, handler);
    }

    let sock = dir.join(paths::SOCKET);
    let _ = fs::remove_file(&sock); // left by a crash; only the lock holder may remove it
    let listener = match UnixListener::bind(&sock) {
        Ok(l) => l,
        Err(e) => {
            log(format!("cannot listen on {}: {e}", sock.display()));
            return ExitCode::FAILURE;
        }
    };
    let _ = fs::set_permissions(&sock, fs::Permissions::from_mode(0o600));

    let idle = Duration::from_secs(
        std::env::var("PLAYDOWN_SERVER_IDLE_SECS")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(DEFAULT_IDLE_SECS),
    );
    log(format!(
        "started: pid {}, version {VERSION}, idle exit after {}s",
        std::process::id(),
        idle.as_secs()
    ));

    let state: Shared = Arc::new(Mutex::new(State {
        dir,
        sessions: HashMap::new(),
        order: Vec::new(),
        clients: HashMap::new(),
        next_client: 0,
        live: 0,
        idle_since: Some(Instant::now()),
        stopping: false,
    }));

    {
        let state = state.clone();
        let sock = sock.clone();
        std::thread::spawn(move || loop {
            std::thread::sleep(Duration::from_millis(250));
            if TERMINATE.load(Ordering::SeqCst) {
                shutdown(&state, &sock, "signal", None);
            } else if lock(&state).idle_since.is_some_and(|t| t.elapsed() >= idle) {
                shutdown(&state, &sock, "idle", Some(idle));
            }
        });
    }

    let mut last_error_log: Option<Instant> = None;
    for conn in listener.incoming() {
        match conn {
            Ok(stream) => {
                let state = state.clone();
                std::thread::spawn(move || serve_client(state, stream));
            }
            Err(e) => {
                // Out of file handles and the like: back off, log once a minute.
                if last_error_log.is_none_or(|t| t.elapsed() > Duration::from_secs(60)) {
                    log(format!("accept failed: {e}"));
                    last_error_log = Some(Instant::now());
                }
                std::thread::sleep(Duration::from_millis(200));
            }
        }
    }
    ExitCode::SUCCESS
}

/// Close every session, wait for its processes to go, then exit the process.
/// Returns (doing nothing) if another thread is already stopping, or if this
/// is an idle stop and a client or session turned up in the meantime.
fn shutdown(state: &Shared, sock: &Path, why: &str, idle: Option<Duration>) {
    let shells: Vec<u32> = {
        let mut st = lock(state);
        // An idle stop is off if a client or session showed up meanwhile.
        if st.stopping || idle.is_some_and(|d| st.idle_since.is_none_or(|t| t.elapsed() < d)) {
            return;
        }
        st.stopping = true;
        // New `connect`s now start a fresh daemon, which waits for our lock.
        let _ = fs::remove_file(sock);
        log(format!(
            "stopping ({why}), {} session(s)",
            st.sessions.len()
        ));
        st.broadcast(line(json!({ "ev": "bye", "reason": why })));
        let ids: Vec<String> = st.sessions.keys().cloned().collect();
        for id in &ids {
            hang_up(&mut st, id);
        }
        st.sessions.values().map(|s| s.pid).collect()
    };
    let everything_gone = || lock(state).live == 0 && shells.iter().all(|p| members(*p).is_empty());
    let deadline = Instant::now() + KILL_GRACE;
    while !everything_gone() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(50));
    }
    for shell in &shells {
        kill_session(*shell, libc::SIGKILL);
    }
    let deadline = Instant::now() + Duration::from_secs(1);
    while lock(state).live > 0 && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(50));
    }
    // Give the writer threads a moment to deliver `bye`. Client sockets close
    // when the process exits, so `playdown-server stop` returns only then.
    std::thread::sleep(Duration::from_millis(150));
    log("stopped");
    std::process::exit(0);
}

/// Every process in the session a shell leads (the PTY spawn made the shell
/// a session leader), including jobs that ignore SIGHUP and orphans whose
/// shell is gone. A process that started its own session (a real daemon the
/// user launched) is left alone.
#[cfg(target_os = "linux")]
fn members(sid: u32) -> Vec<i32> {
    let mut out = Vec::new();
    let Ok(dir) = fs::read_dir("/proc") else {
        return out;
    };
    for e in dir.flatten() {
        let Some(pid) = e.file_name().to_str().and_then(|n| n.parse::<i32>().ok()) else {
            continue;
        };
        let Ok(stat) = fs::read_to_string(format!("/proc/{pid}/stat")) else {
            continue;
        };
        // "pid (comm) state ppid pgrp session ..." - comm may hold spaces.
        let Some(rest) = stat.rfind(')').map(|i| &stat[i + 1..]) else {
            continue;
        };
        let f: Vec<&str> = rest.split_whitespace().collect();
        if f.first() != Some(&"Z") && f.get(3).and_then(|s| s.parse::<u32>().ok()) == Some(sid) {
            out.push(pid);
        }
    }
    out
}

/// macOS has no /proc: list processes with `ps`, then ask each one's session.
#[cfg(not(target_os = "linux"))]
fn members(sid: u32) -> Vec<i32> {
    let Ok(o) = std::process::Command::new("ps")
        .args(["-A", "-o", "pid=,stat="])
        .output()
    else {
        return Vec::new();
    };
    String::from_utf8_lossy(&o.stdout)
        .lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split_whitespace().collect();
            if f.get(1).is_some_and(|s| s.starts_with('Z')) {
                return None;
            }
            let pid: i32 = f.first()?.parse().ok()?;
            (unsafe { libc::getsid(pid) } == sid as i32).then_some(pid)
        })
        .collect()
}

fn kill_session(shell: u32, sig: libc::c_int) {
    for pid in members(shell) {
        if pid > 1 {
            unsafe {
                libc::kill(pid, sig);
            }
        }
    }
}

/// Hang up a session: SIGHUP to everything in it (what a closing terminal
/// does, plus jobs the shell wouldn't forward it to). The waiter reports
/// the exit.
fn hang_up(st: &mut State, id: &str) {
    if let Some(s) = st.sessions.get_mut(id) {
        s.closing = true;
        kill_session(s.pid, libc::SIGHUP);
        let _ = s.killer.kill();
    }
}

fn serve_client(state: Shared, stream: UnixStream) {
    let (tx, rx) = mpsc::sync_channel::<Arc<str>>(CLIENT_QUEUE);
    let queued = Arc::new(AtomicUsize::new(0));
    let (Ok(cut), Ok(w)) = (stream.try_clone(), stream.try_clone()) else {
        return;
    };
    let id = {
        let mut st = lock(&state);
        if st.stopping {
            let _ =
                (&stream).write_all(line(json!({ "ev": "bye", "reason": "stopping" })).as_bytes());
            return;
        }
        let id = st.next_client;
        st.next_client += 1;
        st.clients.insert(
            id,
            Client {
                tx,
                queued: queued.clone(),
                stream: cut,
            },
        );
        st.touch();
        id
    };

    std::thread::spawn(move || {
        let mut out = BufWriter::with_capacity(64 * 1024, &w);
        let send = |out: &mut BufWriter<&UnixStream>, l: Arc<str>| {
            queued.fetch_sub(l.len(), Ordering::Relaxed);
            out.write_all(l.as_bytes())
        };
        // Write what's queued in one go, flush when the queue runs dry.
        'outer: while let Ok(first) = rx.recv() {
            if send(&mut out, first).is_err() {
                break;
            }
            while let Ok(more) = rx.try_recv() {
                if send(&mut out, more).is_err() {
                    break 'outer;
                }
            }
            if out.flush().is_err() {
                break;
            }
        }
        drop(out);
        let _ = w.shutdown(Shutdown::Both);
    });

    let mut reader = BufReader::with_capacity(64 * 1024, &stream);
    let mut buf = Vec::new();
    loop {
        buf.clear();
        // Bounded, so a line that never ends can't eat the memory every
        // session lives in.
        match (&mut reader)
            .take(MAX_LINE as u64 + 1)
            .read_until(b'\n', &mut buf)
        {
            Ok(0) => break,
            Ok(_) if buf.len() > MAX_LINE => {
                log(format!(
                    "client {id}: request over {MAX_LINE} bytes, dropping it"
                ));
                break;
            }
            Ok(_) => match serde_json::from_slice::<Value>(&buf) {
                Ok(req) => handle(&state, id, &req),
                Err(_) => {
                    let msg = json!({ "ev": "error", "msg": "not a JSON line" });
                    lock(&state).send_to(id, line(msg));
                }
            },
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            Err(_) => break,
        }
    }
    // The writer thread sends what's still queued, then closes the socket.
    let mut st = lock(&state);
    st.clients.remove(&id);
    st.touch();
}

fn handle(state: &Shared, client: u64, req: &Value) {
    let op = req["op"].as_str().unwrap_or("");
    let rq = req.get("req").cloned();
    let reply = |st: &mut State, mut v: Value| {
        if let Some(r) = &rq {
            v["req"] = r.clone();
        }
        st.send_to(client, line(v));
    };
    let error = |st: &mut State, msg: String| {
        let mut v = json!({ "ev": "error", "op": op, "msg": msg });
        if let Some(id) = req.get("id") {
            v["id"] = id.clone();
        }
        reply(st, v);
    };
    let sid = req["id"].as_str().unwrap_or("");

    match op {
        "hello" => {
            let v = json!({
                "ev": "hello", "v": PROTOCOL, "app": "playdown-server", "version": VERSION,
                "pid": std::process::id(), "caps": ["term"],
                "os": std::env::consts::OS, "arch": std::env::consts::ARCH,
                "host": paths::hostname(),
                "home": paths::home().map(|h| h.display().to_string()).unwrap_or_default(),
                "shell": paths::login_shell(),
            });
            reply(&mut lock(state), v);
        }
        "ping" => reply(&mut lock(state), json!({ "ev": "pong" })),
        "sessions" => {
            let mut st = lock(state);
            let snap = st.snapshot();
            reply(&mut st, snap);
        }
        "open" => {
            if let Err(msg) = open_session(state, client, req, &rq) {
                error(&mut lock(state), msg);
            }
        }
        "attach" => {
            let mut st = lock(state);
            match st.sessions.get(sid) {
                Some(s) => {
                    let data = B64.encode(s.scroll.snapshot());
                    reply(
                        &mut st,
                        json!({ "ev": "scrollback", "id": sid, "data": data }),
                    );
                }
                None => error(&mut st, format!("no session {sid}")),
            }
        }
        "input" => {
            let bytes = match req["data"].as_str().map(|d| B64.decode(d)) {
                Some(Ok(b)) => b,
                _ => return error(&mut lock(state), "data must be base64".into()),
            };
            let mut st = lock(state);
            let r = match st.sessions.get(sid) {
                None => Err(format!("no session {sid}")),
                Some(s) if s.input_queued.load(Ordering::Relaxed) + bytes.len() > INPUT_BYTES => {
                    Err("input not taken: the program isn't reading what was already sent".into())
                }
                Some(s) => {
                    s.input_queued.fetch_add(bytes.len(), Ordering::Relaxed);
                    let _ = s.input.send(bytes);
                    Ok(())
                }
            };
            if let Err(msg) = r {
                error(&mut st, msg);
            }
        }
        "resize" => {
            let (Some(cols), Some(rows)) = (req["cols"].as_u64(), req["rows"].as_u64()) else {
                return error(&mut lock(state), "cols and rows are required".into());
            };
            let (cols, rows) = (cols.clamp(1, 1000) as u16, rows.clamp(1, 1000) as u16);
            let mut st = lock(state);
            let r = match st.sessions.get_mut(sid) {
                Some(s) => {
                    s.cols = cols;
                    s.rows = rows;
                    s.master
                        .resize(PtySize {
                            rows,
                            cols,
                            pixel_width: 0,
                            pixel_height: 0,
                        })
                        .map_err(|e| e.to_string())
                }
                None => Err(format!("no session {sid}")),
            };
            if let Err(msg) = r {
                error(&mut st, msg);
            }
        }
        "close" => {
            let mut st = lock(state);
            let Some(pid) = st.sessions.get(sid).map(|s| s.pid) else {
                return error(&mut st, format!("no session {sid}"));
            };
            hang_up(&mut st, sid);
            drop(st);
            // Whatever ignored the hangup goes now, whether or not the shell
            // itself already exited. The waiter reports the exit.
            std::thread::spawn(move || {
                std::thread::sleep(KILL_GRACE);
                kill_session(pid, libc::SIGKILL);
            });
        }
        "shutdown" => {
            let state = state.clone();
            let sock = lock(&state).dir.join(paths::SOCKET);
            std::thread::spawn(move || shutdown(&state, &sock, "stop", None));
        }
        _ => error(&mut lock(state), format!("unknown op {op:?}")),
    }
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b':'))
}

fn new_id() -> String {
    let n = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    format!("s{:x}{:x}", n, std::process::id())
}

fn open_session(
    state: &Shared,
    client: u64,
    req: &Value,
    rq: &Option<Value>,
) -> Result<(), String> {
    let id = match req["id"].as_str() {
        Some(id) if valid_id(id) => id.to_string(),
        Some(_) => return Err("id: up to 128 of A-Z a-z 0-9 - _ . :".into()),
        None => new_id(),
    };
    let cols = req["cols"].as_u64().unwrap_or(80).clamp(1, 1000) as u16;
    let rows = req["rows"].as_u64().unwrap_or(24).clamp(1, 1000) as u16;
    let cwd = paths::expand_home(req["cwd"].as_str().unwrap_or("~"));
    if !cwd.is_dir() {
        return Err(format!("no such folder: {}", cwd.display()));
    }
    let agent = {
        let st = lock(state);
        if st.stopping {
            return Err("the daemon is stopping".into());
        }
        if st.sessions.contains_key(&id) {
            return Err(format!("session {id} already exists"));
        }
        st.dir.join(paths::AGENT)
    };

    let pair = native_pty_system()
        .openpty(PtySize {
            rows,
            cols,
            pixel_width: 0,
            pixel_height: 0,
        })
        .map_err(|e| format!("cannot open a terminal: {e}"))?;
    let shell = paths::login_shell();
    let mut cmd = CommandBuilder::new(&shell);
    // A login shell, so it reads the user's profile: a daemon started from a
    // bare SSH command has a minimal PATH.
    cmd.arg("-l");
    cmd.cwd(&cwd);
    cmd.env("TERM", "xterm-256color");
    cmd.env("COLORTERM", "truecolor");
    // The daemon outlives the SSH connection that started it, so these would
    // describe a link that is gone. The agent socket goes through a link that
    // every `connect` repoints at its own forwarded agent.
    for k in ["SSH_CONNECTION", "SSH_CLIENT", "SSH_TTY", "SSH_AUTH_SOCK"] {
        cmd.env_remove(k);
    }
    if fs::symlink_metadata(&agent).is_ok() {
        cmd.env("SSH_AUTH_SOCK", &agent);
    }
    if let Some(env) = req["env"].as_object() {
        for (k, v) in env {
            if let (Some(v), true) = (v.as_str(), !k.is_empty() && !k.contains('=')) {
                cmd.env(k, v);
            }
        }
    }
    let child = pair
        .slave
        .spawn_command(cmd)
        .map_err(|e| format!("cannot start {shell}: {e}"))?;
    drop(pair.slave);
    let pid = child.process_id().unwrap_or(0);
    let killer = child.clone_killer();
    let reader = pair.master.try_clone_reader().map_err(|e| e.to_string());
    let writer = pair.master.take_writer().map_err(|e| e.to_string());
    let (reader, writer) = match (reader, writer) {
        (Ok(r), Ok(w)) => (r, w),
        (Err(e), _) | (_, Err(e)) => {
            let mut k = killer;
            let _ = k.kill();
            reap_later(child);
            return Err(e);
        }
    };

    let (in_tx, in_rx) = mpsc::channel::<Vec<u8>>();
    let input_queued = Arc::new(AtomicUsize::new(0));
    let (done_tx, done_rx) = mpsc::channel::<()>();
    {
        let mut st = lock(state);
        if st.stopping || st.sessions.contains_key(&id) {
            drop(st);
            let mut k = killer;
            let _ = k.kill();
            reap_later(child);
            return Err(format!(
                "session {id} already exists, or the daemon is stopping"
            ));
        }
        st.sessions.insert(
            id.clone(),
            Session {
                cwd: cwd.display().to_string(),
                created: now_secs(),
                pid,
                cols,
                rows,
                master: pair.master,
                input: in_tx,
                input_queued: input_queued.clone(),
                killer,
                scroll: Ring::new(SCROLLBACK),
                closing: false,
            },
        );
        st.order.push(id.clone());
        st.live += 1;
        st.touch();
        // Before any output, so a client knows the id first.
        let mut opened = json!({ "ev": "opened", "id": id });
        if let Some(r) = rq {
            opened["req"] = r.clone();
        }
        st.send_to(client, line(opened));
        let snap = st.snapshot();
        st.broadcast(line(snap));
    }

    std::thread::spawn(move || feed(writer, in_rx, input_queued));
    {
        let (state, id) = (state.clone(), id.clone());
        std::thread::spawn(move || pump(state, id, reader, done_tx));
    }
    {
        let state = state.clone();
        std::thread::spawn(move || wait_exit(state, id, child, done_rx));
    }
    Ok(())
}

/// Wait for a child we gave up on, so it doesn't linger as a zombie.
fn reap_later(mut child: Box<dyn Child + Send + Sync>) {
    std::thread::spawn(move || {
        let _ = child.wait();
    });
}

/// Input to the PTY. Ends once the session is gone (its sender dropped).
/// The writer is dropped here too, never under the state lock: dropping it
/// writes EOF to the terminal, which can block.
fn feed(mut w: Box<dyn Write + Send>, rx: mpsc::Receiver<Vec<u8>>, queued: Arc<AtomicUsize>) {
    for chunk in rx {
        let _ = w.write_all(&chunk).and_then(|_| w.flush());
        queued.fetch_sub(chunk.len(), Ordering::Relaxed);
    }
}

/// PTY output: keep it for reattach and send it to every client.
fn pump(state: Shared, id: String, mut reader: Box<dyn Read + Send>, done: mpsc::Sender<()>) {
    let mut buf = vec![0u8; 16 * 1024];
    loop {
        let n = match reader.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == ErrorKind::Interrupted => continue,
            Err(_) => break, // EIO once the last writer to the terminal is gone
        };
        let data = &buf[..n];
        let ev = line(json!({ "ev": "output", "id": id, "data": B64.encode(data) }));
        let mut st = lock(&state);
        let Some(s) = st.sessions.get_mut(&id) else {
            break;
        };
        s.scroll.push(data);
        st.broadcast(ev);
    }
    let _ = done.send(());
}

/// Reap the shell, then report the exit once its last output is out.
fn wait_exit(
    state: Shared,
    id: String,
    mut child: Box<dyn Child + Send + Sync>,
    done: mpsc::Receiver<()>,
) {
    let status = child.wait();
    // The reader ends when the terminal closes; a background job still
    // holding it open shouldn't delay the exit report for long.
    let _ = done.recv_timeout(Duration::from_millis(300));
    let code = status.ok().map(|s| s.exit_code());
    let mut st = lock(&state);
    st.live = st.live.saturating_sub(1);
    if let Some(s) = st.sessions.remove(&id) {
        st.order.retain(|x| x != &id);
        let closed = s.closing;
        drop(s); // closes our end of the terminal; the feeder ends on its own
        st.broadcast(line(
            json!({ "ev": "exit", "id": id, "code": code, "closed": closed }),
        ));
        let snap = st.snapshot();
        st.broadcast(line(snap));
    }
    st.touch();
}

#[cfg(test)]
mod tests {
    use super::{members, new_id, valid_id};

    #[test]
    fn ids() {
        assert!(valid_id("term-1"));
        assert!(valid_id("a:b.c_d"));
        assert!(!valid_id(""));
        assert!(!valid_id("has space"));
        assert!(!valid_id("../x"));
        assert!(!valid_id(&"x".repeat(129)));
        assert!(valid_id(&new_id()));
    }

    #[test]
    fn session_members() {
        assert!(members(999_999_999).is_empty());
        let sid = unsafe { libc::getsid(0) } as u32;
        assert!(members(sid).contains(&(std::process::id() as i32)));
    }
}
