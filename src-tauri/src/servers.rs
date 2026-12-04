//! Remote servers: terminals that run on another machine, over SSH.
//!
//! Per server Playdown runs the system `ssh` twice, both its own children:
//! - the master (`ssh -M`): logs in once, reports the server's OS and helper
//!   version, then just waits on its stdin;
//! - the channel, sharing the master's login: `playdown-server connect`,
//!   which speaks SERVER_PROTOCOL.md on stdin/stdout.
//!
//! Both read stdin from a pipe the app holds, so when the app exits (or
//! crashes) they see end-of-input and exit: no ssh process outlives it.
//! The helper on the server keeps the terminals through a dropped link; we
//! reconnect and replay their screens.

use base64::Engine;
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Output, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

/// Protocol this build speaks (SERVER_PROTOCOL.md `hello.v`).
const PROTOCOL: u64 = 1;
/// The helper version this build installs: always the app's own.
const VERSION: &str = env!("CARGO_PKG_VERSION");
const RELEASES: &str = "https://github.com/z-alamsyah/playdown/releases/download";
/// Long enough to approve a Tailscale SSH login in the browser.
const LOGIN_TIMEOUT: Duration = Duration::from_secs(180);
const REPLY_TIMEOUT: Duration = Duration::from_secs(15);
const PING_EVERY: Duration = Duration::from_secs(5);
/// Silence after which the link is taken for dead and rebuilt.
const DEAD_AFTER: Duration = Duration::from_secs(15);
const RETRY_MAX: Duration = Duration::from_secs(15);
/// Longest line taken from the helper (a replay is at most ~700 KB).
const LINE_MAX: u64 = 16 << 20;

/// Where the app's events go (the Tauri glue, or a test).
pub trait Sink: Send + Sync + 'static {
    /// Live output of a session, base64 as the server sent it.
    fn output(&self, id: &str, b64: &str);
    /// The session's recent output after a reconnect: replaces its screen.
    fn replay(&self, id: &str, b64: &str);
    /// The session's shell ended.
    fn exit(&self, id: &str);
    /// Connection progress for the UI.
    fn state(&self, ev: &StateEvent);
}

#[derive(Clone, Serialize, Debug)]
pub struct StateEvent {
    pub host: String,
    /// connecting | login | downloading | installing | connected |
    /// reconnecting | closed
    pub state: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

/// What a window learns when it connects.
#[derive(Clone, Serialize)]
pub struct ConnectInfo {
    pub host: String,
    pub os: String,
    pub arch: String,
    /// Login shell basename on the server, for tab labels.
    pub shell: String,
    pub home: String,
    pub version: String,
    /// Sessions running on the server that no window of this app shows
    /// (left by a crash or by another machine): the window may adopt them.
    pub sessions: Vec<Value>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Phase {
    /// Never connected, or the last try failed.
    Idle,
    Connecting,
    Up,
    /// The link dropped; a reconnect loop is running.
    Down,
    Closed,
}

struct Sess {
    window: String,
    cols: u16,
    rows: u16,
    /// Its screen is current. False between asking for a replay and getting
    /// it: output in between is part of the replay, so it isn't passed on.
    ready: bool,
    /// Taken over from a crash or another computer: letting go of it (window
    /// closed, disconnect, quit) leaves it running, the way it was found.
    /// Only closing its tab ends it.
    adopted: bool,
}

struct Link {
    master: Child,
    /// Held open: the master's remote side exits on end-of-input.
    master_in: Option<ChildStdin>,
    chan: Child,
    tx: mpsc::Sender<String>,
}

struct Inner {
    phase: Phase,
    info: Option<ConnectInfo>,
    windows: HashSet<String>,
    sessions: HashMap<String, Sess>,
    link: Option<Link>,
    /// Bumped per link, so threads of an old link can't act on a new one.
    gen: u64,
    waiters: HashMap<u64, mpsc::Sender<Value>>,
    next_req: u64,
    last_rx: Instant,
    /// The window whose connect runs establish() for the first time. It
    /// alone can cancel it, and the connection isn't unused until it joined.
    connector: Option<String>,
    cancel: bool,
    /// establish() is running and may own ssh or curl processes.
    busy: bool,
    /// Sessions we hung up and haven't seen end: hung up again after a
    /// reconnect, in case the request died with the old link.
    hanging_up: HashSet<String>,
    watchdog: bool,
}

pub struct Conn {
    host: String,
    /// Names the ssh control socket: unique per connection, so a new one
    /// never trips over an old one that is still closing.
    key: String,
    sink: Arc<dyn Sink>,
    inner: Mutex<Inner>,
    /// Run when the connection closes for good, before its link goes: the
    /// explorer's channels end cleanly (server_fs.rs).
    on_close: Mutex<Option<CloseHook>>,
}

type CloseHook = Box<dyn Fn() + Send + Sync>;

pub struct Servers {
    conns: Mutex<HashMap<String, Arc<Conn>>>,
    sink: Arc<dyn Sink>,
    tag: String,
    /// Connections being closed in the background (app exit waits on them).
    closing: Mutex<Vec<thread::JoinHandle<()>>>,
    /// Closed windows (labels are never reused): a connect that ends after
    /// its window closed must not keep the connection for it.
    gone: Mutex<HashSet<String>>,
    /// Windows that cancelled their connect, while it waits.
    cancelled: Mutex<HashSet<String>>,
}

fn now() -> Instant {
    Instant::now()
}

/// Numbers connections and downloads apart.
static UNIQUE: AtomicU64 = AtomicU64::new(1);

/// Clears `busy` when establish() returns, however it returns.
struct Busy<'a>(&'a Conn);

impl Drop for Busy<'_> {
    fn drop(&mut self) {
        self.0.lock().busy = false;
    }
}

impl Servers {
    pub fn new(sink: Arc<dyn Sink>) -> Arc<Self> {
        Self::tagged(sink, "")
    }

    /// `tag` keeps the ssh sockets of two instances apart (tests).
    fn tagged(sink: Arc<dyn Sink>, tag: &str) -> Arc<Self> {
        Arc::new(Servers {
            conns: Mutex::new(HashMap::new()),
            sink,
            tag: tag.to_string(),
            closing: Mutex::new(Vec::new()),
            gone: Mutex::new(HashSet::new()),
            cancelled: Mutex::new(HashSet::new()),
        })
    }

    pub fn conn(&self, host: &str) -> Option<Arc<Conn>> {
        self.conns.lock().unwrap().get(host).cloned()
    }

    /// Connect `window` to `host`, logging in and installing the helper if
    /// needed. Blocks until connected or failed (minutes, for a login that
    /// waits on the browser).
    pub fn connect(&self, host: &str, window: &str) -> Result<ConnectInfo, String> {
        valid_host(host)?;
        if cfg!(windows) {
            return Err("Remote servers need macOS or Linux on this computer for now.".into());
        }
        self.cancelled.lock().unwrap().remove(window);
        let deadline = now() + LOGIN_TIMEOUT + REPLY_TIMEOUT * 2;
        loop {
            if self.gone.lock().unwrap().contains(window) {
                return Err("The window closed.".into());
            }
            if self.cancelled.lock().unwrap().contains(window) {
                return Err("Cancelled.".into());
            }
            // A connection closed meanwhile is replaced, never reused.
            let conn = {
                let mut map = self.conns.lock().unwrap();
                let c = map
                    .entry(host.to_string())
                    .or_insert_with(|| Conn::new(host, &self.tag, self.sink.clone()));
                if c.lock().phase == Phase::Closed {
                    *c = Conn::new(host, &self.tag, self.sink.clone());
                }
                c.clone()
            };
            let mut st = conn.lock();
            match st.phase {
                Phase::Up | Phase::Down => {
                    if !self.join(&mut st, window) {
                        return Err("The window closed.".into());
                    }
                    drop(st);
                    return conn.connect_info();
                }
                // Another window is connecting: wait for it.
                Phase::Connecting if now() < deadline => {
                    drop(st);
                    thread::sleep(Duration::from_millis(200));
                }
                Phase::Connecting => return Err("Still connecting in another window.".into()),
                Phase::Closed => {}
                Phase::Idle => {
                    st.phase = Phase::Connecting;
                    st.cancel = false;
                    st.connector = Some(window.to_string());
                    drop(st);
                    let r = conn.establish();
                    let mut st = conn.lock();
                    st.connector = None;
                    let joined = r.is_ok() && self.join(&mut st, window);
                    if !joined && st.phase == Phase::Connecting {
                        st.phase = Phase::Idle;
                    }
                    drop(st);
                    if !joined {
                        self.forget_if_unused(&conn);
                        return Err(r.err().unwrap_or_else(|| "The window closed.".into()));
                    }
                    return conn.connect_info();
                }
            }
        }
    }

    /// Count `window` among the connection's users, unless it closed
    /// meanwhile. With the connection locked: release_window marks a window
    /// gone before it releases it, so one of the two always sees the other.
    fn join(&self, st: &mut Inner, window: &str) -> bool {
        if self.gone.lock().unwrap().contains(window) {
            return false;
        }
        st.windows.insert(window.to_string());
        true
    }

    /// Stop this window's connect: its own login, or its wait on another
    /// window's.
    pub fn cancel(&self, host: &str, window: &str) {
        self.cancelled.lock().unwrap().insert(window.to_string());
        if let Some(c) = self.conn(host) {
            let mut st = c.lock();
            if st.phase == Phase::Connecting && st.connector.as_deref() == Some(window) {
                st.cancel = true;
            }
        }
    }

    /// The window is done with this server: close its sessions there, and
    /// the connection when no window uses it any more.
    pub fn disconnect(&self, host: &str, window: &str) {
        if let Some(c) = self.conn(host) {
            c.release(window);
            self.forget_if_unused(&c);
        }
    }

    /// A window closed: as `disconnect` for every server it used, and its
    /// connect in progress gives up.
    pub fn release_window(&self, window: &str) {
        self.gone.lock().unwrap().insert(window.to_string());
        let all: Vec<Arc<Conn>> = self.conns.lock().unwrap().values().cloned().collect();
        for c in all {
            c.release(window);
            self.forget_if_unused(&c);
        }
    }

    /// App exit: close the sessions this app started, then the links, and
    /// stop any login or download in progress.
    pub fn shutdown_all(&self) {
        let all: Vec<Arc<Conn>> = self.conns.lock().unwrap().drain().map(|(_, c)| c).collect();
        let mut threads: Vec<_> = all
            .into_iter()
            .map(|c| thread::spawn(move || c.finish()))
            .collect();
        // Windows closed on the way out started theirs already.
        threads.append(&mut self.closing.lock().unwrap());
        for t in threads {
            let _ = t.join();
        }
    }

    fn forget_if_unused(&self, c: &Arc<Conn>) {
        {
            // Under the map's lock, and Closed at once: a connect that finds
            // this connection in the map either joined it before (so it's in
            // use) or sees it Closed and makes a new one.
            let mut map = self.conns.lock().unwrap();
            let mut st = c.lock();
            let unused = st.windows.is_empty()
                && st.connector.is_none()
                && !matches!(st.phase, Phase::Connecting | Phase::Closed);
            if !unused {
                return;
            }
            st.phase = Phase::Closed;
            drop(st);
            if map.get(&c.host).is_some_and(|x| Arc::ptr_eq(x, c)) {
                map.remove(&c.host);
            }
        }
        let c = c.clone();
        let mut closing = self.closing.lock().unwrap();
        closing.retain(|t| !t.is_finished());
        closing.push(thread::spawn(move || c.finish()));
    }
}

impl Conn {
    fn new(host: &str, tag: &str, sink: Arc<dyn Sink>) -> Arc<Self> {
        let n = UNIQUE.fetch_add(1, Ordering::Relaxed);
        Arc::new(Conn {
            host: host.to_string(),
            key: format!("{tag}{host}#{n}"),
            sink,
            inner: Mutex::new(Inner {
                phase: Phase::Idle,
                info: None,
                windows: HashSet::new(),
                sessions: HashMap::new(),
                link: None,
                gen: 0,
                waiters: HashMap::new(),
                next_req: 1,
                last_rx: now(),
                connector: None,
                cancel: false,
                busy: false,
                hanging_up: HashSet::new(),
                watchdog: false,
            }),
            on_close: Mutex::new(None),
        })
    }

    /// See `on_close`. One hook per connection; a later one replaces it.
    pub(crate) fn set_on_close(&self, f: CloseHook) {
        *self.on_close.lock().unwrap_or_else(|e| e.into_inner()) = Some(f);
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// A connect in progress should give up: cancelled, or closed meanwhile.
    fn stopped(&self) -> bool {
        let st = self.lock();
        st.cancel || st.phase == Phase::Closed
    }

    fn state(&self, state: &'static str, detail: Option<String>, url: Option<String>) {
        self.sink.state(&StateEvent {
            host: self.host.clone(),
            state,
            detail,
            url,
        });
    }

    // ---- sessions --------------------------------------------------------

    /// Start a shell on the server for session `id`.
    pub fn open(
        &self,
        id: &str,
        window: &str,
        cwd: &str,
        cols: u16,
        rows: u16,
    ) -> Result<(), String> {
        self.lock().sessions.insert(
            id.to_string(),
            Sess {
                window: window.to_string(),
                cols,
                rows,
                ready: true,
                adopted: false,
            },
        );
        let r = self.request(json!({
            "op": "open", "id": id, "cwd": cwd, "cols": cols, "rows": rows,
        }));
        match r {
            Ok(v) if v["ev"] == "opened" => Ok(()),
            Ok(v) => {
                self.lock().sessions.remove(id); // refused: nothing started
                Err(reply_error(Ok(v)))
            }
            Err(e) => {
                // No answer: it may have started anyway. Don't leave it
                // running unseen.
                self.close(id);
                Err(e)
            }
        }
    }

    /// Take over a session that already runs on the server. Its recent
    /// output arrives as a replay event, ahead of any newer output.
    pub fn attach(&self, id: &str, window: &str, cols: u16, rows: u16) -> Result<(), String> {
        self.lock().sessions.insert(
            id.to_string(),
            Sess {
                window: window.to_string(),
                cols,
                rows,
                ready: false,
                adopted: true,
            },
        );
        match self.request(json!({ "op": "attach", "id": id })) {
            Ok(v) if v["ev"] == "scrollback" => {
                self.resize(id, cols, rows);
                Ok(())
            }
            other => {
                self.lock().sessions.remove(id);
                Err(reply_error(other))
            }
        }
    }

    pub fn input(&self, id: &str, data: &[u8]) {
        let b64 = base64::engine::general_purpose::STANDARD.encode(data);
        self.send(&json!({ "op": "input", "id": id, "data": b64 }));
    }

    pub fn resize(&self, id: &str, cols: u16, rows: u16) {
        let (cols, rows) = (cols.max(1), rows.max(1));
        if let Some(s) = self.lock().sessions.get_mut(id) {
            s.cols = cols;
            s.rows = rows;
        }
        self.send(&json!({ "op": "resize", "id": id, "cols": cols, "rows": rows }));
    }

    /// Hang up the session on the server (its tab closed). While the link
    /// is down, that happens after the reconnect.
    pub fn close(&self, id: &str) {
        let mut st = self.lock();
        if st.sessions.remove(id).is_some() {
            st.hanging_up.insert(id.to_string());
            if let Some(l) = &st.link {
                let _ =
                    l.tx.send(format!("{}\n", json!({ "op": "close", "id": id })));
            }
        }
    }

    /// The window let go of this server: hang up the sessions it started,
    /// leave the ones it adopted running, and stop its connect in progress.
    fn release(&self, window: &str) {
        let ids: Vec<(String, bool)> = {
            let mut st = self.lock();
            st.windows.remove(window);
            if st.phase == Phase::Connecting && st.connector.as_deref() == Some(window) {
                st.cancel = true;
            }
            st.sessions
                .iter()
                .filter(|(_, s)| s.window == window)
                .map(|(id, s)| (id.clone(), s.adopted))
                .collect()
        };
        for (id, adopted) in ids {
            if adopted {
                self.lock().sessions.remove(&id);
            } else {
                self.close(&id);
            }
        }
    }

    fn connect_info(&self) -> Result<ConnectInfo, String> {
        let mut info = self
            .lock()
            .info
            .clone()
            .ok_or_else(|| "Not connected.".to_string())?;
        if let Ok(v) = self.request(json!({ "op": "sessions" })) {
            let st = self.lock();
            let offer = |s: &&Value| {
                let id = s["id"].as_str().unwrap_or("");
                // Shown in a window already, or ending. And the id must be
                // usable in a Tauri event name (no dots).
                !st.sessions.contains_key(id)
                    && !st.hanging_up.contains(id)
                    && !id.is_empty()
                    && id
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || "-_:".contains(c))
            };
            info.sessions = v["sessions"]
                .as_array()
                .map(|a| a.iter().filter(offer).cloned().collect())
                .unwrap_or_default();
        }
        Ok(info)
    }

    // ---- the wire --------------------------------------------------------

    #[cfg(test)]
    pub(crate) fn master_pid(&self) -> Option<u32> {
        self.lock().link.as_ref().map(|l| l.master.id())
    }

    /// Another channel over this connection's login, running the helper
    /// with `sub` (`fs`, `recv`): stdin, stdout and stderr piped. It ends
    /// with the link (the master takes its channels with it).
    pub(crate) fn helper_channel(&self, sub: &str) -> Result<Child, String> {
        {
            let st = self.lock();
            if st.phase != Phase::Up || st.link.is_none() {
                return Err(if st.phase == Phase::Down {
                    format!("Reconnecting to {}...", self.host)
                } else {
                    format!("Not connected to {}.", self.host)
                });
            }
        }
        let cm = control_path(&self.key)?;
        ssh(&cm, false)
            .arg(&self.host)
            .arg(sh_c(&helper_script(sub)))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("Couldn't run ssh: {e}"))
    }

    fn send(&self, v: &Value) {
        let st = self.lock();
        if let Some(l) = &st.link {
            let _ = l.tx.send(format!("{v}\n"));
        }
    }

    /// Send a request and wait for the reply that echoes its `req`.
    fn request(&self, mut v: Value) -> Result<Value, String> {
        let (tx, rx) = mpsc::channel();
        let req = {
            let mut st = self.lock();
            let Some(link) = &st.link else {
                return Err("Not connected.".into());
            };
            let req = st.next_req;
            v["req"] = json!(req);
            let _ = link.tx.send(format!("{v}\n"));
            st.next_req += 1;
            st.waiters.insert(req, tx);
            req
        };
        let r = rx.recv_timeout(REPLY_TIMEOUT);
        self.lock().waiters.remove(&req);
        r.map_err(|e| match e {
            mpsc::RecvTimeoutError::Timeout => "The server didn't answer.".to_string(),
            mpsc::RecvTimeoutError::Disconnected => "The connection dropped.".to_string(),
        })
    }

    fn on_line(&self, gen: u64, line: &[u8]) {
        let Ok(v) = serde_json::from_slice::<Value>(line) else {
            return; // a login script's chatter, say
        };
        let id = v["id"].as_str().unwrap_or("").to_string();
        let ev = v["ev"].as_str().unwrap_or("");
        let (waiter, pass_on) = {
            let mut st = self.lock();
            if st.gen != gen {
                return;
            }
            st.last_rx = now();
            let waiter = v["req"].as_u64().and_then(|r| st.waiters.remove(&r));
            let pass_on = match ev {
                "output" => st.sessions.get(&id).is_some_and(|s| s.ready),
                "scrollback" => st.sessions.get_mut(&id).map(|s| s.ready = true).is_some(),
                "exit" => {
                    st.hanging_up.remove(&id);
                    st.sessions.remove(&id).is_some()
                }
                _ => false,
            };
            (waiter, pass_on)
        };
        // Events first, from this one thread, so the windows see a replay
        // before the output that follows it.
        if pass_on {
            match ev {
                "output" => self.sink.output(&id, v["data"].as_str().unwrap_or("")),
                "scrollback" => self.sink.replay(&id, v["data"].as_str().unwrap_or("")),
                "exit" => self.sink.exit(&id),
                _ => {}
            }
        }
        if let Some(w) = waiter {
            let _ = w.send(v);
        }
    }

    // ---- link lifecycle --------------------------------------------------

    /// Log in, install the helper if it's missing or another version, and
    /// open the protocol channel. Phase must be Connecting (first time) or
    /// Down (reconnect); on success it is Up.
    fn establish(self: &Arc<Self>) -> Result<(), String> {
        let (gen, first) = {
            let mut st = self.lock();
            st.gen += 1;
            st.busy = true;
            (st.gen, st.phase == Phase::Connecting)
        };
        let _busy = Busy(self);
        let cm = control_path(&self.key)?;
        let _ = std::fs::remove_file(&cm); // a stale one from a crash
        if first {
            self.state("connecting", None, None);
        }

        let mut master = ssh(&cm, true)
            .arg(&self.host)
            .arg(sh_c(&probe_script()))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("Couldn't run ssh: {e}"))?;
        let master_in = master.stdin.take();

        // stderr: login prompts (Tailscale SSH's check URL) and errors.
        let tail = Arc::new(Mutex::new(Vec::<String>::new()));
        if let Some(err) = master.stderr.take() {
            let (me, tail) = (self.clone(), tail.clone());
            thread::spawn(move || {
                for line in BufReader::new(err).lines().map_while(Result::ok) {
                    if let Some((url, trusted)) = login_prompt(&line) {
                        // `url` (a button) only for Tailscale's own site; a
                        // self-hosted login server's address is shown as text.
                        me.state("login", Some(url.clone()), trusted.then_some(url));
                    }
                    let mut t = tail.lock().unwrap();
                    t.push(line);
                    if t.len() > 20 {
                        t.remove(0);
                    }
                }
            });
        }
        // stdout: the probe, then nothing until the master ends.
        let (ltx, lrx) = mpsc::channel::<Option<String>>();
        if let Some(out) = master.stdout.take() {
            let me = self.clone();
            thread::spawn(move || {
                for line in BufReader::new(out).lines().map_while(Result::ok) {
                    let _ = ltx.send(Some(line));
                }
                let _ = ltx.send(None);
                me.link_lost(gen);
            });
        }

        let fail = |mut master: Child, msg: String| -> Result<(), String> {
            stop_child(&mut master);
            Err(msg)
        };

        let mut probe = Probe::default();
        let deadline = now() + LOGIN_TIMEOUT;
        loop {
            if self.stopped() {
                return fail(master, "Cancelled.".into());
            }
            if now() > deadline {
                return fail(master, "Timed out waiting for the login.".into());
            }
            match lrx.recv_timeout(Duration::from_millis(250)) {
                Ok(Some(line)) => {
                    if probe.feed(&line) {
                        break;
                    }
                }
                Ok(None) | Err(mpsc::RecvTimeoutError::Disconnected) => {
                    let status = master.wait().ok();
                    thread::sleep(Duration::from_millis(100)); // let stderr land
                    let lines = tail.lock().unwrap().clone();
                    return Err(explain(&self.host, &lines, status));
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
            }
        }

        if probe.os != "Linux" {
            return fail(
                master,
                format!(
                    "{} runs {}. Remote servers are Linux only for now.",
                    self.host,
                    if probe.os.is_empty() {
                        "an unknown system"
                    } else {
                        &probe.os
                    }
                ),
            );
        }
        let Some(arch) = linux_arch(&probe.arch) else {
            return fail(
                master,
                format!("No server helper for {} processors yet.", probe.arch),
            );
        };
        if probe.helper.as_deref() != Some(VERSION) {
            let stop = || self.stopped();
            let installed =
                helper_binary(arch, &|s| self.state(s, None, None), &stop).and_then(|bin| {
                    self.state("installing", None, None);
                    install(&cm, &self.host, &bin, &stop)
                });
            if let Err(e) = installed {
                let msg = if self.stopped() {
                    "Cancelled.".into()
                } else {
                    e
                };
                return fail(master, msg);
            }
        }
        if self.stopped() {
            return fail(master, "Cancelled.".into());
        }

        let mut chan = match ssh(&cm, false)
            .arg(&self.host)
            .arg(sh_c(&connect_script()))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
        {
            Ok(c) => c,
            Err(e) => return fail(master, format!("Couldn't run ssh: {e}")),
        };
        let (tx, rx) = mpsc::channel::<String>();
        if let Some(mut w) = chan.stdin.take() {
            thread::spawn(move || {
                for line in rx {
                    if w.write_all(line.as_bytes())
                        .and_then(|_| w.flush())
                        .is_err()
                    {
                        break;
                    }
                }
            });
        }
        if let Some(out) = chan.stdout.take() {
            let me = self.clone();
            thread::spawn(move || {
                let mut r = BufReader::with_capacity(64 * 1024, out);
                let mut buf = Vec::new();
                loop {
                    buf.clear();
                    match (&mut r).take(LINE_MAX).read_until(b'\n', &mut buf) {
                        Ok(n) if n > 0 && buf.ends_with(b"\n") => me.on_line(gen, &buf),
                        // The end, or a line too long to be the helper's.
                        _ => break,
                    }
                }
                me.link_lost(gen);
            });
        }
        let chan_err = Arc::new(Mutex::new(String::new()));
        if let Some(err) = chan.stderr.take() {
            let last = chan_err.clone();
            thread::spawn(move || {
                for line in BufReader::new(err).lines().map_while(Result::ok) {
                    if !line.trim().is_empty() {
                        *last.lock().unwrap() = line;
                    }
                }
            });
        }
        {
            let mut st = self.lock();
            if st.phase == Phase::Closed || st.cancel {
                drop(st);
                for mut c in [chan, master] {
                    stop_child(&mut c);
                }
                return Err("Cancelled.".into());
            }
            st.link = Some(Link {
                master,
                master_in,
                chan,
                tx,
            });
        }

        let hello = self.request(json!({
            "op": "hello", "v": PROTOCOL, "name": "playdown", "version": VERSION,
        }));
        let hello = match hello {
            Ok(v) if v["ev"] == "hello" => v,
            other => {
                self.kill_link();
                thread::sleep(Duration::from_millis(100)); // let stderr land
                let err = chan_err.lock().unwrap().clone();
                let msg = if err.is_empty() {
                    reply_error(other)
                } else {
                    err
                };
                return Err(format!("The server helper didn't start: {msg}"));
            }
        };
        if hello["v"].as_u64() != Some(PROTOCOL) {
            self.kill_link();
            return Err(format!(
                "The helper on {} speaks protocol {}, this Playdown speaks {PROTOCOL}. Close its sessions (playdown-server stop) to let the new one take over.",
                self.host, hello["v"]
            ));
        }
        let shell = hello["shell"].as_str().unwrap_or("sh");
        let info = ConnectInfo {
            host: self.host.clone(),
            os: str_of(&hello["os"]),
            arch: str_of(&hello["arch"]),
            shell: shell.rsplit('/').next().unwrap_or("sh").to_string(),
            home: str_of(&hello["home"]),
            version: str_of(&hello["version"]),
            sessions: Vec::new(),
        };
        let start_watchdog = {
            let mut st = self.lock();
            if st.phase == Phase::Closed || st.cancel {
                drop(st);
                self.kill_link();
                return Err("Cancelled.".into());
            }
            st.info = Some(info);
            st.phase = Phase::Up;
            st.cancel = false;
            st.last_rx = now();
            !std::mem::replace(&mut st.watchdog, true)
        };
        if start_watchdog {
            let me = self.clone();
            thread::spawn(move || me.watchdog());
        }
        self.state("connected", None, None);
        Ok(())
    }

    /// The link of generation `gen` ended. If it was the live one, rebuild it.
    fn link_lost(self: &Arc<Self>, gen: u64) {
        {
            let mut st = self.lock();
            if st.gen != gen {
                return;
            }
            if st.phase != Phase::Up {
                st.waiters.clear(); // a hello in flight fails now, not in 15 s
                return;
            }
        }
        self.kill_link();
        {
            let mut st = self.lock();
            if st.phase != Phase::Up {
                return;
            }
            st.phase = Phase::Down;
        }
        self.state("reconnecting", None, None);
        let me = self.clone();
        thread::spawn(move || me.reconnect());
    }

    fn reconnect(self: Arc<Self>) {
        let mut delay = Duration::from_secs(1);
        loop {
            let until = now() + delay;
            while now() < until {
                if self.lock().phase != Phase::Down {
                    return;
                }
                thread::sleep(Duration::from_millis(200));
            }
            match self.establish() {
                Ok(()) => {
                    self.resync();
                    return;
                }
                Err(e) => {
                    if self.lock().phase != Phase::Down {
                        return;
                    }
                    self.state("reconnecting", Some(e), None);
                    delay = (delay * 2).min(RETRY_MAX);
                }
            }
        }
    }

    /// After a reconnect: replay every session still running, report the
    /// ones that ended while we were away.
    fn resync(&self) {
        // Before asking: a session opened after this isn't ours to check.
        let mine: Vec<(String, u16, u16)> = self
            .lock()
            .sessions
            .iter()
            .map(|(id, s)| (id.clone(), s.cols, s.rows))
            .collect();
        let alive: HashSet<String> = match self.request(json!({ "op": "sessions" })) {
            Ok(v) => v["sessions"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|s| s["id"].as_str().map(String::from))
                        .collect()
                })
                .unwrap_or_default(),
            Err(_) => return, // the link died again; the next reconnect retries
        };
        // Hang-ups the old link may have lost on the way.
        let unfinished: Vec<String> = {
            let mut st = self.lock();
            st.hanging_up.retain(|id| alive.contains(id));
            st.hanging_up.iter().cloned().collect()
        };
        for id in unfinished {
            self.send(&json!({ "op": "close", "id": id }));
        }
        for (id, cols, rows) in mine {
            if !alive.contains(&id) {
                if self.lock().sessions.remove(&id).is_some() {
                    self.sink.exit(&id);
                }
                continue;
            }
            match self.lock().sessions.get_mut(&id) {
                Some(s) => s.ready = false,
                None => continue, // closed meanwhile
            }
            self.send(&json!({ "op": "attach", "id": id }));
            // A size change makes full-screen programs redraw, which fixes
            // anything the replay couldn't (it starts mid-history).
            if rows > 2 {
                self.send(&json!({ "op": "resize", "id": id, "cols": cols, "rows": rows - 1 }));
            }
            self.send(&json!({ "op": "resize", "id": id, "cols": cols, "rows": rows }));
        }
    }

    /// Ping while up; take a silent link for dead. A jump in the wall clock
    /// means the computer slept: check the link right away.
    fn watchdog(self: Arc<Self>) {
        let mut last_ping = now();
        let mut wall = SystemTime::now();
        loop {
            thread::sleep(Duration::from_secs(1));
            let woke = SystemTime::now()
                .duration_since(wall)
                .map(|d| d > Duration::from_secs(10))
                .unwrap_or(false);
            wall = SystemTime::now();
            let (dead, gen) = {
                let mut st = self.lock();
                match st.phase {
                    Phase::Closed => return,
                    Phase::Up => {}
                    _ => continue,
                }
                if woke {
                    // Instant doesn't count sleep on macOS: demand an
                    // answer within a few seconds instead.
                    st.last_rx = now()
                        .checked_sub(DEAD_AFTER - Duration::from_secs(4))
                        .unwrap_or(st.last_rx);
                }
                (st.last_rx.elapsed() > DEAD_AFTER, st.gen)
            };
            if dead {
                self.link_lost(gen);
            } else if woke || last_ping.elapsed() >= PING_EVERY {
                last_ping = now();
                self.send(&json!({ "op": "ping" }));
            }
        }
    }

    /// Kill the ssh processes of the current link, if any.
    fn kill_link(&self) {
        let link = {
            let mut st = self.lock();
            st.waiters.clear(); // requests on it fail now
            st.link.take()
        };
        if let Some(mut l) = link {
            drop(l.tx);
            stop_child(&mut l.chan);
            stop_child(&mut l.master);
        }
    }

    /// Close for good: hang up the sessions this app started (adopted ones
    /// keep running, as they were found), then let both ssh processes exit
    /// on end-of-input.
    fn close_link(&self) {
        let link = {
            let mut st = self.lock();
            st.phase = Phase::Closed;
            if let Some(l) = &st.link {
                for (id, s) in &st.sessions {
                    if !s.adopted {
                        let _ =
                            l.tx.send(format!("{}\n", json!({ "op": "close", "id": id })));
                    }
                }
            }
            st.sessions.clear();
            st.windows.clear();
            st.waiters.clear();
            st.link.take()
        };
        // Closed now (no new channels), the link still up.
        let hook = self
            .on_close
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take();
        if let Some(f) = hook {
            f();
        }
        let Some(mut l) = link else { return };
        drop(l.tx); // the writer sends what's queued, then closes stdin
        wait_or_stop(&mut l.chan, Duration::from_millis(1500));
        drop(l.master_in.take());
        wait_or_stop(&mut l.master, Duration::from_millis(1000));
        self.state("closed", None, None);
    }

    /// close_link, then give a login or download in progress a moment to
    /// notice and stop its own processes (it checks every 250 ms).
    fn finish(&self) {
        self.close_link();
        let until = now() + Duration::from_secs(2);
        while self.lock().busy && now() < until {
            thread::sleep(Duration::from_millis(25));
        }
    }
}

fn wait_or_stop(c: &mut Child, grace: Duration) {
    let until = now() + grace;
    while now() < until {
        if let Ok(Some(_)) = c.try_wait() {
            return;
        }
        thread::sleep(Duration::from_millis(25));
    }
    stop_child(c);
}

/// End a child process and reap it. SIGTERM first, so ssh can clean up
/// (its control socket, a ProxyCommand it started); SIGKILL if it's still
/// there 300 ms later.
pub(crate) fn stop_child(c: &mut Child) {
    if let Ok(Some(_)) = c.try_wait() {
        return;
    }
    #[cfg(unix)]
    {
        // Not reaped yet, so the pid is still this child's.
        unsafe {
            libc::kill(c.id() as libc::pid_t, libc::SIGTERM);
        }
        let until = now() + Duration::from_millis(300);
        while now() < until {
            if let Ok(Some(_)) = c.try_wait() {
                return;
            }
            thread::sleep(Duration::from_millis(10));
        }
    }
    let _ = c.kill();
    let _ = c.wait();
}

fn str_of(v: &Value) -> String {
    v.as_str().unwrap_or("").to_string()
}

fn reply_error(r: Result<Value, String>) -> String {
    match r {
        Ok(v) => v["msg"]
            .as_str()
            .map(String::from)
            .unwrap_or_else(|| format!("unexpected reply: {v}")),
        Err(e) => e,
    }
}

// ---- ssh plumbing ----------------------------------------------------------

/// `user@host`, a name from ~/.ssh/config, or an address. Nothing ssh would
/// read as an option (`-oProxyCommand=...`), and nothing a shell would act
/// on, since a ProxyCommand line in ~/.ssh/config may paste the host in.
fn valid_host(host: &str) -> Result<(), String> {
    let ok = !host.is_empty()
        && host.len() <= 255
        && !host.starts_with('-')
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "._@:%+-".contains(c));
    if ok {
        Ok(())
    } else {
        Err(format!(
            "Not a host name: {host:?}. Use user@host or a name from ~/.ssh/config."
        ))
    }
}

/// `~/.playdown/cm/<hash>`: short, since a socket path is capped at ~104
/// bytes.
fn control_path(host: &str) -> Result<PathBuf, String> {
    let home = std::env::var("HOME").map_err(|_| "HOME is not set".to_string())?;
    let dir = Path::new(&home).join(".playdown").join("cm");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700));
    }
    let mut h: u64 = 0xcbf29ce484222325; // FNV-1a
    for b in host.bytes() {
        h = (h ^ b as u64).wrapping_mul(0x100000001b3);
    }
    Ok(dir.join(format!("{h:016x}")))
}

/// `ssh` with the options every call shares. `master`: this one logs in and
/// carries the others.
fn ssh(cm: &Path, master: bool) -> Command {
    let mut c = Command::new("ssh");
    c.arg("-T").arg("-S").arg(cm);
    if master {
        c.args(["-M", "-o", "ControlPersist=no"]);
    } else {
        // Only ever through the master: if its socket is gone, fail rather
        // than log in again on the side (a connection nothing would close).
        c.args(["-o", "ControlMaster=no", "-o", "ProxyCommand=false"]);
    }
    c.args([
        "-o",
        "BatchMode=yes",
        "-o",
        "StrictHostKeyChecking=accept-new",
        "-o",
        "ConnectTimeout=20",
        "-o",
        "ServerAliveInterval=15",
        "-o",
        "ServerAliveCountMax=3",
        "--",
    ]);
    c
}

/// Quote for a POSIX shell (also right for fish: no backslashes inside).
fn sh_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', r"'\''"))
}

/// Run `script` with /bin/sh whatever the login shell is.
fn sh_c(script: &str) -> String {
    format!("sh -c {}", sh_quote(script))
}

/// Playdown's folder on the server. `PLAYDOWN_REMOTE_HOME` (development and
/// tests) moves it, e.g. to a scratch folder in /tmp.
fn remote_home() -> String {
    match std::env::var("PLAYDOWN_REMOTE_HOME") {
        Ok(d)
            if !d.is_empty()
                && d.starts_with('/')
                && d.chars()
                    .all(|c| c.is_ascii_alphanumeric() || "/._-".contains(c)) =>
        {
            d
        }
        _ => "$HOME/.playdown".into(),
    }
}

fn probe_script() -> String {
    let b = format!("{}/bin/playdown-server", remote_home());
    format!(
        "echo \"PLAYDOWN-PROBE $(uname -s) $(uname -m)\"; b=\"{b}\"; \
         if [ -x \"$b\" ]; then echo \"PLAYDOWN-HELPER $(\"$b\" --version 2>/dev/null)\"; \
         else echo PLAYDOWN-HELPER none; fi; echo PLAYDOWN-READY; exec cat >/dev/null"
    )
}

/// Receive the helper on stdin; replace the installed one only once the new
/// one runs (a cut-off upload must not break the next connect).
fn install_script() -> String {
    format!(
        "set -e; d=\"{}/bin\"; mkdir -p \"$d\"; t=\"$d/.playdown-server.$$\"; \
         clean() {{ rm -f \"$t\"; }}; trap clean EXIT; cat > \"$t\"; chmod 755 \"$t\"; \
         \"$t\" --version >/dev/null; mv -f \"$t\" \"$d/playdown-server\"; trap - EXIT; \
         \"$d/playdown-server\" --version",
        remote_home()
    )
}

fn connect_script() -> String {
    let home = remote_home();
    if home.starts_with('$') {
        format!("exec \"{home}/bin/playdown-server\" connect")
    } else {
        format!("PLAYDOWN_SERVER_DIR=\"{home}/state\" exec \"{home}/bin/playdown-server\" connect")
    }
}

/// The helper's file channel (`fs`) or upload (`recv`); deleted files go
/// to `trash` next to its `bin`.
fn helper_script(sub: &str) -> String {
    let home = remote_home();
    format!("PLAYDOWN_TRASH=\"{home}/trash\" exec \"{home}/bin/playdown-server\" {sub}")
}

#[derive(Default)]
struct Probe {
    os: String,
    arch: String,
    /// Installed helper version; None when missing or broken.
    helper: Option<String>,
}

impl Probe {
    /// Take one line of the probe's output; true once it's complete.
    fn feed(&mut self, line: &str) -> bool {
        let mut f = line.split_whitespace();
        match f.next() {
            Some("PLAYDOWN-PROBE") => {
                self.os = f.next().unwrap_or("").to_string();
                self.arch = f.next().unwrap_or("").to_string();
            }
            // "PLAYDOWN-HELPER playdown-server 0.18.1 (protocol 1)"
            Some("PLAYDOWN-HELPER") => {
                self.helper = match (f.next(), f.next()) {
                    (Some("playdown-server"), Some(v)) => Some(v.to_string()),
                    _ => None,
                }
            }
            Some("PLAYDOWN-READY") => return true,
            _ => {}
        }
        false
    }
}

fn linux_arch(uname_m: &str) -> Option<&'static str> {
    match uname_m {
        "x86_64" | "amd64" => Some("x64"),
        "aarch64" | "arm64" => Some("arm64"),
        _ => None,
    }
}

fn find_url(line: &str) -> Option<String> {
    let at = line.find("https://")?;
    let url: String = line[at..]
        .chars()
        .take_while(|c| !c.is_whitespace() && !"\"'<>".contains(*c))
        .collect();
    (url.len() > 8).then_some(url)
}

/// Tailscale SSH's check, on ssh's stderr:
/// `# To authenticate, visit: https://login.tailscale.com/a/...`.
/// The URL, and whether it is Tailscale's own site (safe to open with a
/// click; a server could print anything there).
fn login_prompt(line: &str) -> Option<(String, bool)> {
    if !line.contains("To authenticate, visit") {
        return None;
    }
    let url = find_url(line)?;
    let host = url["https://".len()..]
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("");
    let trusted = host
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
        && (host == "login.tailscale.com" || host.ends_with(".tailscale.com"));
    Some((url, trusted))
}

/// Turn ssh's stderr into something to act on.
fn explain(host: &str, lines: &[String], status: Option<std::process::ExitStatus>) -> String {
    let all = lines.join("\n");
    let last = lines
        .iter()
        .rev()
        .find(|l| !l.trim().is_empty())
        .map(|l| l.trim().to_string());
    let hint = if all.contains("Permission denied") {
        Some("The server refused the login. Set up an SSH key for it, or turn on Tailscale SSH there (tailscale set --ssh). Password logins aren't supported.".to_string())
    } else if all.contains("Could not resolve hostname") {
        Some(format!("Unknown host: {host}."))
    } else if all.contains("timed out")
        || all.contains("No route to host")
        || all.contains("Connection refused")
    {
        Some(format!("Can't reach {host}. Is it online, with SSH on?"))
    } else if all.contains("Host key verification failed")
        || all.contains("IDENTIFICATION HAS CHANGED")
    {
        Some(format!("The server's host key changed. If you expected that, remove the old key with: ssh-keygen -R {host}"))
    } else {
        None
    };
    match (hint, last) {
        (Some(h), Some(l)) => format!("{h}\n\nssh: {l}"),
        (Some(h), None) => h,
        (None, Some(l)) => format!("ssh: {l}"),
        (None, None) => format!(
            "ssh exited{}.",
            status.map(|s| format!(" ({s})")).unwrap_or_default()
        ),
    }
}

/// Run a command to completion with a time limit (always reaped). `stop`
/// ends it early (the connect was cancelled, the app is quitting).
fn run(
    mut cmd: Command,
    input: Option<Vec<u8>>,
    limit: Duration,
    stop: &dyn Fn() -> bool,
) -> Result<Output, String> {
    cmd.stdin(if input.is_some() {
        Stdio::piped()
    } else {
        Stdio::null()
    })
    .stdout(Stdio::piped())
    .stderr(Stdio::piped());
    let mut child = cmd.spawn().map_err(|e| e.to_string())?;
    let feed = match (input, child.stdin.take()) {
        (Some(data), Some(mut w)) => Some(thread::spawn(move || {
            let _ = w.write_all(&data);
        })),
        _ => None,
    };
    let collect = |r: Option<Box<dyn Read + Send>>| {
        r.map(|mut r| {
            thread::spawn(move || {
                let mut v = Vec::new();
                let _ = r.read_to_end(&mut v);
                v
            })
        })
    };
    let out = collect(
        child
            .stdout
            .take()
            .map(|r| Box::new(r) as Box<dyn Read + Send>),
    );
    let err = collect(
        child
            .stderr
            .take()
            .map(|r| Box::new(r) as Box<dyn Read + Send>),
    );
    let until = now() + limit;
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break Some(s),
            Ok(None) if now() < until && !stop() => thread::sleep(Duration::from_millis(25)),
            _ => {
                stop_child(&mut child);
                break None;
            }
        }
    };
    if let Some(f) = feed {
        let _ = f.join();
    }
    let stdout = out.and_then(|t| t.join().ok()).unwrap_or_default();
    let stderr = err.and_then(|t| t.join().ok()).unwrap_or_default();
    match status {
        Some(status) => Ok(Output {
            status,
            stdout,
            stderr,
        }),
        None if stop() => Err("cancelled".into()),
        None => Err("timed out".into()),
    }
}

fn never() -> bool {
    false
}

fn last_line(b: &[u8]) -> String {
    String::from_utf8_lossy(b)
        .lines()
        .rev()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("")
        .trim()
        .to_string()
}

/// Copy the helper to the server over the master's login.
fn install(cm: &Path, host: &str, bin: &Path, stop: &dyn Fn() -> bool) -> Result<(), String> {
    let data = std::fs::read(bin).map_err(|e| format!("Can't read {}: {e}", bin.display()))?;
    let mut cmd = ssh(cm, false);
    cmd.arg(host).arg(sh_c(&install_script()));
    let out = run(cmd, Some(data), Duration::from_secs(180), stop)
        .map_err(|e| format!("Installing the server helper failed: {e}"))?;
    let got = last_line(&out.stdout);
    if out.status.success() && got.split_whitespace().nth(1) == Some(VERSION) {
        Ok(())
    } else {
        Err(format!(
            "Installing the server helper failed: {}",
            if got.is_empty() {
                last_line(&out.stderr)
            } else {
                got
            }
        ))
    }
}

/// The Linux helper for `arch` on this computer: from
/// `PLAYDOWN_SERVER_BINARY_DIR` (development builds), else the cache,
/// else downloaded from this version's GitHub release.
fn helper_binary(
    arch: &str,
    progress: &dyn Fn(&'static str),
    stop: &dyn Fn() -> bool,
) -> Result<PathBuf, String> {
    let name = format!("playdown-server-linux-{arch}");
    if let Some(dir) = std::env::var_os("PLAYDOWN_SERVER_BINARY_DIR").filter(|d| !d.is_empty()) {
        let p = Path::new(&dir).join(&name);
        return if p.is_file() {
            Ok(p)
        } else {
            Err(format!("PLAYDOWN_SERVER_BINARY_DIR has no {name}"))
        };
    }
    let home = std::env::var("HOME").map_err(|_| "HOME is not set".to_string())?;
    let root = Path::new(&home).join(".playdown").join("server-bin");
    let dir = root.join(VERSION);
    let bin = dir.join(&name);
    if bin.is_file() {
        return Ok(bin);
    }
    progress("downloading");
    // Two windows may download at once: each in its own folder.
    let n = UNIQUE.fetch_add(1, Ordering::Relaxed);
    let tmp = dir.join(format!(".download-{}-{n}", std::process::id()));
    let r = download(&tmp, arch, stop).and_then(|got| {
        std::fs::rename(&got, &bin).map_err(|e| format!("Can't save the server helper: {e}"))
    });
    let _ = std::fs::remove_dir_all(&tmp);
    r?;
    // Keep only this version's helpers.
    if let Ok(rd) = std::fs::read_dir(&root) {
        for e in rd.flatten() {
            if e.file_name() != VERSION {
                let _ = std::fs::remove_dir_all(e.path());
            }
        }
    }
    Ok(bin)
}

fn download(tmp: &Path, arch: &str, stop: &dyn Fn() -> bool) -> Result<PathBuf, String> {
    std::fs::create_dir_all(tmp).map_err(|e| e.to_string())?;
    let tag = format!("v{VERSION}");
    let asset = format!("playdown-server-{tag}-linux-{arch}.tar.gz");
    let fetch = |file: &str| -> Result<PathBuf, String> {
        let dest = tmp.join(file);
        let mut c = Command::new("curl");
        c.args([
            "-fsSL",
            "--retry",
            "2",
            "--connect-timeout",
            "15",
            "--max-time",
            "300",
            "-o",
        ])
        .arg(&dest)
        .arg(format!("{RELEASES}/{tag}/{file}"));
        let out = run(c, None, Duration::from_secs(320), stop)
            .map_err(|e| format!("Downloading the server helper failed: {e}"))?;
        if !out.status.success() {
            return Err(format!(
                "Couldn't download the server helper for {tag}: {}. Release builds have one; for a development build set PLAYDOWN_SERVER_BINARY_DIR.",
                last_line(&out.stderr)
            ));
        }
        Ok(dest)
    };
    let archive = fetch(&asset)?;
    let sums = fetch(&format!("{asset}.sha256"))?;
    let want = std::fs::read_to_string(&sums)
        .ok()
        .and_then(|s| s.split_whitespace().next().map(str::to_lowercase))
        .unwrap_or_default();
    let got = sha256(&archive)?;
    if want.len() != 64 || got != want {
        return Err("The downloaded server helper is damaged (checksum mismatch).".into());
    }
    let mut c = Command::new("tar");
    c.arg("-xzf").arg(&archive).arg("-C").arg(tmp);
    let out = run(c, None, Duration::from_secs(60), stop)?;
    let bin = tmp.join("playdown-server");
    if !out.status.success() || !bin.is_file() {
        return Err("Couldn't unpack the server helper.".into());
    }
    Ok(bin)
}

fn sha256(file: &Path) -> Result<String, String> {
    for (tool, args) in [("shasum", &["-a", "256"][..]), ("sha256sum", &[][..])] {
        let mut c = Command::new(tool);
        c.args(args).arg(file);
        if let Ok(out) = run(c, None, Duration::from_secs(60), &never) {
            if out.status.success() {
                if let Some(h) = String::from_utf8_lossy(&out.stdout)
                    .split_whitespace()
                    .next()
                {
                    return Ok(h.to_lowercase());
                }
            }
        }
    }
    Err("No checksum tool (shasum or sha256sum) to check the download.".into())
}

// ---- Tailscale -------------------------------------------------------------

#[derive(Serialize)]
pub struct Peer {
    /// Machine name, for display.
    pub name: String,
    /// What to connect to (MagicDNS name).
    pub host: String,
    pub os: String,
    pub online: bool,
    /// Runs Tailscale SSH.
    pub ssh: bool,
}

fn tailscale_cli() -> Option<PathBuf> {
    let mut c: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|p| {
            std::env::split_paths(&p)
                .map(|d| d.join("tailscale"))
                .collect()
        })
        .unwrap_or_default();
    for p in [
        "/Applications/Tailscale.app/Contents/MacOS/Tailscale",
        "/opt/homebrew/bin/tailscale",
        "/usr/local/bin/tailscale",
        "/usr/bin/tailscale",
    ] {
        c.push(PathBuf::from(p));
    }
    c.into_iter().find(|p| p.is_file())
}

/// Machines on this tailnet, online and Linux first.
pub fn tailscale_peers() -> Result<Vec<Peer>, String> {
    let cli = tailscale_cli().ok_or("Tailscale isn't installed on this computer.")?;
    let mut c = Command::new(cli);
    c.args(["status", "--json"]);
    let out =
        run(c, None, Duration::from_secs(5), &never).map_err(|e| format!("tailscale: {e}"))?;
    let v: Value = serde_json::from_slice(&out.stdout)
        .map_err(|_| format!("tailscale: {}", last_line(&out.stderr)))?;
    if v["BackendState"] != "Running" {
        return Err("Tailscale isn't connected on this computer.".into());
    }
    let mut peers: Vec<Peer> = v["Peer"]
        .as_object()
        .map(|m| m.values().filter_map(peer).collect())
        .unwrap_or_default();
    peers.sort_by_key(|p| (!p.online, p.os != "linux", p.name.to_lowercase()));
    Ok(peers)
}

fn peer(p: &Value) -> Option<Peer> {
    let host = p["DNSName"].as_str()?.trim_end_matches('.').to_string();
    if host.is_empty() {
        return None;
    }
    let first = host.split('.').next().unwrap_or(&host).to_string();
    let name = match p["HostName"].as_str() {
        Some(n) if !n.is_empty() && n != "localhost" => n.to_string(),
        _ => first,
    };
    Some(Peer {
        name,
        host,
        os: p["OS"].as_str().unwrap_or("").to_string(),
        online: p["Online"].as_bool().unwrap_or(false),
        ssh: p["sshHostKeys"].as_array().is_some_and(|a| !a.is_empty()),
    })
}

// ---- Tauri glue ------------------------------------------------------------

/// Events to the windows: the same `term://` / `term-exit://` events local
/// terminals use, so the views don't care where a shell runs.
pub struct TauriSink {
    pub app: tauri::AppHandle,
    pub hub: crate::bridge::Hub,
}

impl Sink for TauriSink {
    fn output(&self, id: &str, b64: &str) {
        use tauri::Emitter;
        let _ = self.app.emit(&format!("term://{id}"), b64);
        // Tee to the phone bridge, like local output.
        if let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(b64) {
            crate::bridge::push_output(&self.hub, id, &bytes);
        }
    }
    fn replay(&self, id: &str, b64: &str) {
        use tauri::Emitter;
        let _ = self.app.emit(&format!("term-replay://{id}"), b64);
        // The phone redraws too: a reset, then the replay, which also
        // becomes the bridge's history of this session.
        if let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(b64) {
            crate::bridge::drop_session(&self.hub, id);
            let mut all = b"\x1bc".to_vec();
            all.extend_from_slice(&bytes);
            crate::bridge::push_output(&self.hub, id, &all);
        }
    }
    fn exit(&self, id: &str) {
        use tauri::Emitter;
        let _ = self.app.emit(&format!("term-exit://{id}"), ());
    }
    fn state(&self, ev: &StateEvent) {
        use tauri::Emitter;
        let _ = self.app.emit("server-state", ev);
    }
}

#[tauri::command]
pub async fn server_connect(
    window: tauri::Window,
    servers: tauri::State<'_, Arc<Servers>>,
    host: String,
) -> Result<ConnectInfo, String> {
    let s = servers.inner().clone();
    let label = window.label().to_string();
    tauri::async_runtime::spawn_blocking(move || s.connect(host.trim(), &label))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn server_cancel(window: tauri::Window, servers: tauri::State<'_, Arc<Servers>>, host: String) {
    servers.cancel(host.trim(), window.label());
}

#[tauri::command]
pub async fn server_disconnect(
    window: tauri::Window,
    servers: tauri::State<'_, Arc<Servers>>,
    host: String,
) -> Result<(), String> {
    let s = servers.inner().clone();
    let label = window.label().to_string();
    tauri::async_runtime::spawn_blocking(move || s.disconnect(host.trim(), &label))
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn server_tailscale_peers() -> Result<Vec<Peer>, String> {
    tauri::async_runtime::spawn_blocking(tailscale_peers)
        .await
        .map_err(|e| e.to_string())?
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    #[test]
    fn hosts_that_look_like_options_are_refused() {
        assert!(valid_host("me@box.tail1234.ts.net").is_ok());
        assert!(valid_host("my-alias").is_ok());
        assert!(valid_host("-oProxyCommand=touch /tmp/x").is_err());
        assert!(valid_host("a b").is_err());
        assert!(valid_host("").is_err());
        assert!(valid_host("fe80::1%en0").is_ok());
        for bad in ["box;touch x", "$(id)@box", "box`id`", "a|b", "a'b", "a\"b"] {
            assert!(valid_host(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn scripts_survive_any_login_shell() {
        assert_eq!(sh_quote("a'b"), r"'a'\''b'");
        for s in [
            probe_script(),
            install_script(),
            connect_script(),
            helper_script("fs"),
            helper_script("recv"),
        ] {
            // fish reads backslashes inside single quotes; nushell and
            // elvish can't do the '\'' trick. With neither inside, the
            // quoted script is the same in all of them.
            assert!(!s.contains('\\') && !s.contains('\''), "{s}");
        }
        let i = install_script();
        assert!(
            i.find("\"$t\" --version").unwrap() < i.find("mv -f").unwrap(),
            "the new helper must run before it replaces the old one"
        );
    }

    #[test]
    fn probe_lines_are_read() {
        let mut p = Probe::default();
        assert!(!p.feed("Welcome to the box")); // a login script's chatter
        assert!(!p.feed("PLAYDOWN-PROBE Linux aarch64"));
        assert!(!p.feed("PLAYDOWN-HELPER playdown-server 0.18.1 (protocol 1)"));
        assert!(p.feed("PLAYDOWN-READY"));
        assert_eq!((p.os.as_str(), p.arch.as_str()), ("Linux", "aarch64"));
        assert_eq!(p.helper.as_deref(), Some("0.18.1"));
        let mut q = Probe::default();
        q.feed("PLAYDOWN-HELPER none");
        assert_eq!(q.helper, None);
        q.feed("PLAYDOWN-HELPER ");
        assert_eq!(q.helper, None);
        assert_eq!(linux_arch("x86_64"), Some("x64"));
        assert_eq!(linux_arch("armv7l"), None);
    }

    #[test]
    fn login_urls_and_errors_are_explained() {
        assert_eq!(
            find_url("# To authenticate, visit: https://login.tailscale.com/a/abc123"),
            Some("https://login.tailscale.com/a/abc123".into())
        );
        assert_eq!(find_url("nothing here"), None);
        let tailscale = "# To authenticate, visit: https://login.tailscale.com/a/abc123def456";
        assert_eq!(
            login_prompt(tailscale),
            Some(("https://login.tailscale.com/a/abc123def456".into(), true))
        );
        // A banner with a link isn't a login; a look-alike isn't clickable.
        assert_eq!(login_prompt("Docs: https://example.com/help"), None);
        for fake in [
            "https://login.tailscale.com.evil.io/a/x",
            "https://evil.io\\@login.tailscale.com/a/x",
            "https://login.tailscale.com@evil.io/a/x",
        ] {
            let line = format!("# To authenticate, visit: {fake}");
            assert_eq!(login_prompt(&line).map(|p| p.1), Some(false), "{fake}");
        }
        let headscale = "# To authenticate, visit: https://hs.example.com/a/x";
        assert_eq!(login_prompt(headscale).map(|p| p.1), Some(false));
        let e = explain(
            "box",
            &["me@box: Permission denied (publickey).".into()],
            None,
        );
        assert!(e.starts_with("The server refused the login"), "{e}");
        let e = explain(
            "nope",
            &["ssh: Could not resolve hostname nope: nodename nor servname provided".into()],
            None,
        );
        assert!(e.starts_with("Unknown host: nope."), "{e}");
    }

    #[test]
    fn control_paths_are_short_and_stable() {
        let a = control_path("me@box.tail1234.ts.net").unwrap();
        assert_eq!(a, control_path("me@box.tail1234.ts.net").unwrap());
        assert_ne!(a, control_path("other").unwrap());
        assert!(a.as_os_str().len() < 100, "{}", a.display());
    }

    #[test]
    fn tailscale_peers_are_read() {
        let p = peer(&json!({
            "HostName": "localhost", "DNSName": "phone.tail1234.ts.net.",
            "OS": "iOS", "Online": false,
        }))
        .unwrap();
        assert_eq!(
            (p.name.as_str(), p.host.as_str(), p.ssh),
            ("phone", "phone.tail1234.ts.net", false)
        );
    }

    /// Records what a `Servers` reports, for the live test.
    #[derive(Default)]
    struct Rec(Mutex<Vec<(&'static str, String, String)>>);

    impl Sink for Rec {
        fn output(&self, id: &str, b64: &str) {
            self.push("output", id, b64);
        }
        fn replay(&self, id: &str, b64: &str) {
            self.push("replay", id, b64);
        }
        fn exit(&self, id: &str) {
            self.0
                .lock()
                .unwrap()
                .push(("exit", id.into(), String::new()));
        }
        fn state(&self, ev: &StateEvent) {
            eprintln!("  [{}] {} {:?} {:?}", ev.host, ev.state, ev.detail, ev.url);
            self.0
                .lock()
                .unwrap()
                .push(("state", ev.host.clone(), ev.state.into()));
        }
    }

    impl Rec {
        fn push(&self, kind: &'static str, id: &str, b64: &str) {
            let b = base64::engine::general_purpose::STANDARD
                .decode(b64)
                .unwrap();
            let text = String::from_utf8_lossy(&b).into_owned();
            self.0.lock().unwrap().push((kind, id.into(), text));
        }
        /// How often `has` shows up in `kind` events for `id`; with `has`
        /// empty, how many such events there were.
        fn count(&self, kind: &str, id: &str, has: &str) -> usize {
            let all = self.0.lock().unwrap();
            let mine = all.iter().filter(|(k, i, _)| *k == kind && i == id);
            if has.is_empty() {
                return mine.count();
            }
            let joined: String = mine
                .map(|(_, _, t)| t.as_str())
                .collect::<Vec<_>>()
                .join(if kind == "output" { "" } else { "\n" });
            joined.matches(has).count()
        }
        fn wait(&self, kind: &str, id: &str, has: &str, n: usize, secs: u64) {
            let until = now() + Duration::from_secs(secs);
            while self.count(kind, id, has) < n {
                assert!(
                    now() < until,
                    "no {kind} {has:?} (x{n}) for {id} in {secs}s"
                );
                thread::sleep(Duration::from_millis(50));
            }
        }
    }

    fn tagged(rec: &Arc<Rec>, tag: &str) -> Arc<Servers> {
        Servers::tagged(rec.clone(), tag)
    }

    /// Any ssh this test started still running (a Playdown that is open
    /// meanwhile has its own, which don't count).
    pub(crate) fn ssh_left() -> bool {
        Command::new("pgrep")
            .args(["-P", &std::process::id().to_string(), "-x", "ssh"])
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    }

    fn alive_on_server(c: &Conn) -> Vec<String> {
        let v = c.request(json!({ "op": "sessions" })).unwrap();
        v["sessions"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| s["id"].as_str().unwrap().to_string())
            .collect()
    }

    /// Against a real server; everything on it stays in a scratch folder.
    ///   PLAYDOWN_TEST_HOST=user@host
    ///   PLAYDOWN_REMOTE_HOME=/tmp/<scratch>
    ///   PLAYDOWN_SERVER_BINARY_DIR=<folder with playdown-server-linux-<arch>>
    ///   cargo test --lib servers::tests::live -- --ignored --nocapture
    #[test]
    #[ignore]
    fn live() {
        let host = std::env::var("PLAYDOWN_TEST_HOST").expect("PLAYDOWN_TEST_HOST");
        let base = std::env::var("PLAYDOWN_REMOTE_HOME").expect("PLAYDOWN_REMOTE_HOME");
        assert!(
            base.starts_with("/tmp/") && remote_home() == base,
            "use a /tmp scratch folder"
        );
        assert!(!ssh_left(), "an ssh from an earlier run is still there");
        // Runs at the end, and on a failed assert too.
        let _cleanup = OnDrop(|| {
            let script = format!(
                "PLAYDOWN_SERVER_DIR={base}/state {base}/bin/playdown-server stop; rm -rf {base}; ls -d {base} 2>&1"
            );
            let out = Command::new("ssh")
                .args(["-o", "BatchMode=yes", "--", &host, &sh_c(&script)])
                .output()
                .unwrap();
            eprintln!("cleanup: {}", String::from_utf8_lossy(&out.stdout).trim());
        });

        let ra = Arc::new(Rec::default());
        let a = tagged(&ra, "a:");
        let t = now();
        let info = a
            .connect(&host, "w1")
            .unwrap_or_else(|e| panic!("connect: {e}"));
        eprintln!(
            "connected in {:?}: {} {} {}",
            t.elapsed(),
            info.os,
            info.arch,
            info.shell
        );
        assert_eq!(info.os, "linux");
        assert!(
            ra.count("state", &host, "installing") == 1,
            "first connect installs"
        );
        let c = a.conn(&host).unwrap();
        c.open("t1", "w1", "~", 100, 30).unwrap();
        c.open("t2", "w1", "~", 100, 30).unwrap();
        c.input("t1", b"echo hi-$((6*7))\r");
        ra.wait("output", "t1", "hi-42", 1, 10);

        // The link dies the way a dropped network kills it. t2's tab closes
        // while it's down: the hang-up must still reach the server.
        let pid = c.lock().link.as_ref().unwrap().master.id();
        Command::new("kill")
            .args(["-9", &pid.to_string()])
            .status()
            .unwrap();
        ra.wait("state", &host, "reconnecting", 1, 10);
        assert!(c.lock().link.is_none());
        c.close("t2");
        ra.wait("state", &host, "connected", 2, 60);
        ra.wait("replay", "t1", "hi-42", 1, 10);
        c.input("t1", b"echo again-$((7*7))\r");
        ra.wait("output", "t1", "again-49", 1, 10);
        assert_eq!(
            ra.count("state", &host, "installing"),
            1,
            "no reinstall on reconnect"
        );
        let until = now() + Duration::from_secs(5);
        while alive_on_server(&c).contains(&"t2".to_string()) {
            assert!(now() < until, "t2 still runs after its tab closed");
            thread::sleep(Duration::from_millis(200));
        }

        // Another app (or this one after a crash) finds the session and takes it.
        let rb = Arc::new(Rec::default());
        let b = tagged(&rb, "b:");
        let other = b.connect(&host, "w9").unwrap();
        let ids: Vec<&str> = other
            .sessions
            .iter()
            .filter_map(|s| s["id"].as_str())
            .collect();
        assert_eq!(ids, ["t1"]);
        let mine = c.connect_info().unwrap();
        assert!(
            mine.sessions.is_empty(),
            "a's own session isn't offered back to a"
        );
        b.conn(&host).unwrap().attach("t1", "w9", 100, 30).unwrap();
        rb.wait("replay", "t1", "again-49", 1, 5);
        // Output reaches b only after its replay: nothing before it twice.
        b.conn(&host).unwrap().input("t1", b"echo b-$((8*8))\r");
        rb.wait("output", "t1", "b-64", 1, 10);
        assert_eq!(rb.count("output", "t1", "again-49"), 0);

        // b lets go (window closed): an adopted session keeps running.
        b.release_window("w9");
        c.input("t1", b"echo still-$((9*9))\r");
        ra.wait("output", "t1", "still-81", 1, 10);
        assert_eq!(ra.count("exit", "t1", ""), 0, "b's quit ended a's shell");

        // b again, in a new window, and this time closes the tab: that ends it.
        let again = b.connect(&host, "w10").unwrap();
        assert!(again.sessions.iter().any(|s| s["id"] == "t1"));
        let cb = b.conn(&host).unwrap();
        cb.attach("t1", "w10", 100, 30).unwrap();
        cb.close("t1");
        ra.wait("exit", "t1", "", 1, 10);
        b.disconnect(&host, "w10");

        // A window that closes while it connects keeps nothing open.
        let rc = Arc::new(Rec::default());
        let x = tagged(&rc, "c:");
        let (x2, h2) = (x.clone(), host.clone());
        let pending = thread::spawn(move || x2.connect(&h2, "w5"));
        thread::sleep(Duration::from_millis(150));
        x.release_window("w5");
        let r = pending.join().unwrap();
        // Usually Err (cancelled mid-login); Ok only if it beat the close.
        eprintln!("connect from a window that closed: {:?}", r.as_ref().err());
        assert!(x.conn(&host).is_none(), "kept for a closed window");

        a.disconnect(&host, "w1");
        let until = now() + Duration::from_secs(5);
        while ssh_left() {
            assert!(now() < until, "ssh processes left behind");
            thread::sleep(Duration::from_millis(100));
        }
        eprintln!("no ssh process left");
    }

    pub(crate) struct OnDrop<F: Fn()>(pub F);

    impl<F: Fn()> Drop for OnDrop<F> {
        fn drop(&mut self) {
            (self.0)();
        }
    }
}
