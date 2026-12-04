//! The explorer's side of a remote workspace. Per server, one more channel
//! over the same login runs `playdown-server fs` (file requests, folder
//! watching); each drag-and-drop upload gets its own `playdown-server recv`
//! channel. Both are separate from the terminal channel, so a big listing
//! or upload never delays keystrokes. See SERVER_PROTOCOL.md, "File channel".
//!
//! Paths here are the server's own (`/home/me/x`); the windows see them as
//! `ssh://<host>/home/me/x`.

use crate::servers::{stop_child, Conn, Servers};
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::Child;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex, Weak};
use std::thread;
use std::time::{Duration, Instant};

/// A request's longest wait. A dead link fails sooner: the watchdog drops
/// it within ~15 s, which ends the channel and every request on it.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(120);
/// Longest line taken from the helper (a 10 MB file, base64).
const LINE_MAX: u64 = 16 << 20;
const PROGRESS_EVERY: Duration = Duration::from_millis(150);
/// The helper leaves after 90 s without input (an app that vanished);
/// this keeps a quiet channel open.
const PING_EVERY: Duration = Duration::from_secs(30);
/// On disconnect, how long the helper gets to finish a save in flight.
const CLOSE_GRACE: Duration = Duration::from_millis(1500);

pub fn uri(host: &str, path: &str) -> String {
    format!("ssh://{host}{path}")
}

/// Where the explorer's events go (the Tauri glue, or a test).
pub trait FsSink: Send + Sync + 'static {
    /// Files changed under a watched folder (as `ssh://` paths). `tree`:
    /// something was added, removed or moved, not only edited.
    fn changed(&self, paths: Vec<String>, tree: bool);
    /// An upload moved on, for the window that started it.
    fn upload(&self, window: &str, ev: &UploadEvent);
}

#[derive(Clone, Serialize, Debug)]
pub struct UploadEvent {
    pub id: u64,
    pub host: String,
    /// The server folder it goes into.
    pub dir: String,
    /// What is being sent: one name, or "3 items".
    pub label: String,
    pub sent: u64,
    pub total: u64,
    /// running | done | failed | cancelled
    pub state: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// When done: the top-level paths it created (`ssh://`).
    pub top: Vec<String>,
}

/// The `fs` channel to one server.
struct Chan {
    conn: Weak<Conn>,
    child: Mutex<Option<Child>>,
    /// To the writer thread; None once closing (the helper sees its input
    /// end, answers what it has, and exits).
    tx: Mutex<Option<mpsc::Sender<String>>>,
    waiters: Mutex<HashMap<u64, mpsc::Sender<Value>>>,
    next: AtomicU64,
    dead: AtomicBool,
    /// The helper's last complaint on stderr, for errors.
    err: Mutex<String>,
}

impl Chan {
    fn send(&self, v: &Value) -> bool {
        !self.dead.load(Ordering::SeqCst)
            && lock(&self.tx)
                .as_ref()
                .is_some_and(|tx| tx.send(format!("{v}\n")).is_ok())
    }
}

struct Upload {
    host: String,
    window: String,
    child: Mutex<Option<Child>>,
    cancelled: AtomicBool,
}

pub struct ServerFs {
    servers: Arc<Servers>,
    sink: Arc<dyn FsSink>,
    chans: Mutex<HashMap<String, Arc<Chan>>>,
    /// host -> window -> the folder its explorer shows there.
    watches: Mutex<HashMap<String, HashMap<String, String>>>,
    uploads: Mutex<HashMap<u64, Arc<Upload>>>,
    next_upload: AtomicU64,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl ServerFs {
    pub fn new(servers: Arc<Servers>, sink: Arc<dyn FsSink>) -> Arc<Self> {
        Arc::new(ServerFs {
            servers,
            sink,
            chans: Mutex::new(HashMap::new()),
            watches: Mutex::new(HashMap::new()),
            uploads: Mutex::new(HashMap::new()),
            next_upload: AtomicU64::new(1),
        })
    }

    /// The live `fs` channel to `host`, opened if needed (and after a
    /// reconnect, when the old one died with the link).
    fn chan(self: &Arc<Self>, host: &str) -> Result<Arc<Chan>, String> {
        let conn = self
            .servers
            .conn(host)
            .ok_or_else(|| format!("Not connected to {host}."))?;
        let mut chans = lock(&self.chans);
        if let Some(c) = chans.get(host) {
            if !c.dead.load(Ordering::SeqCst) && Weak::ptr_eq(&c.conn, &Arc::downgrade(&conn)) {
                return Ok(c.clone());
            }
            // Of a connection that is gone: its ssh ends with it; reap it.
            if let Some(mut old) = lock(&c.child).take() {
                stop_child(&mut old);
            }
        }
        let mut child = conn.helper_channel("fs")?;
        let (tx, rx) = mpsc::channel::<String>();
        let chan = Arc::new(Chan {
            conn: Arc::downgrade(&conn),
            child: Mutex::new(None),
            tx: Mutex::new(Some(tx)),
            waiters: Mutex::new(HashMap::new()),
            next: AtomicU64::new(1),
            dead: AtomicBool::new(false),
            err: Mutex::new(String::new()),
        });
        if let Some(mut w) = child.stdin.take() {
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
        if let Some(err) = child.stderr.take() {
            let c = chan.clone();
            thread::spawn(move || {
                for line in BufReader::new(err).lines().map_while(Result::ok) {
                    if !line.trim().is_empty() {
                        *lock(&c.err) = line;
                    }
                }
            });
        }
        if let Some(out) = child.stdout.take() {
            let (me, c, host) = (self.clone(), chan.clone(), host.to_string());
            thread::spawn(move || me.read_loop(&host, &c, out));
        }
        *lock(&chan.child) = Some(child);
        chans.insert(host.to_string(), chan.clone());
        drop(chans);
        // Disconnect: this channel and the uploads end before the link does.
        let (me, h) = (Arc::downgrade(self), host.to_string());
        conn.set_on_close(Box::new(move || {
            if let Some(me) = me.upgrade() {
                me.close_host(&h);
            }
        }));
        let c = Arc::downgrade(&chan);
        thread::spawn(move || loop {
            thread::sleep(PING_EVERY);
            match c.upgrade() {
                Some(c) if c.send(&json!({ "op": "ping", "req": 0 })) => {}
                _ => break,
            }
        });
        // A new channel: watch what the windows show there again.
        self.send_watch(host, &chan);
        Ok(chan)
    }

    fn read_loop(&self, host: &str, c: &Arc<Chan>, out: impl Read) {
        let mut r = BufReader::with_capacity(64 * 1024, out);
        let mut buf = Vec::new();
        loop {
            buf.clear();
            match (&mut r).take(LINE_MAX).read_until(b'\n', &mut buf) {
                Ok(n) if n > 0 && buf.ends_with(b"\n") => {}
                _ => break,
            }
            let Ok(v) = serde_json::from_slice::<Value>(&buf) else {
                continue;
            };
            if v["ev"] == "fs" {
                let tree = v["tree"] != false;
                let paths = v["paths"]
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .filter_map(|p| Some(uri(host, p.as_str()?)))
                            .collect::<Vec<_>>()
                    })
                    .unwrap_or_default();
                if !paths.is_empty() {
                    self.sink.changed(paths, tree);
                }
                continue;
            }
            let waiter = v["req"]
                .as_u64()
                .and_then(|id| lock(&c.waiters).remove(&id));
            if let Some(w) = waiter {
                let _ = w.send(v);
            }
        }
        // The end (link lost, disconnect): requests in flight fail now.
        c.dead.store(true, Ordering::SeqCst);
        lock(&c.waiters).clear();
        lock(&c.tx).take();
        if let Some(mut ch) = lock(&c.child).take() {
            stop_child(&mut ch);
        }
        let mut chans = lock(&self.chans);
        if chans.get(host).is_some_and(|x| Arc::ptr_eq(x, c)) {
            chans.remove(host);
        }
    }

    /// Ask the helper; a reply with `error` comes back as Err, except a
    /// save's `conflict`, which the caller handles.
    pub fn request(self: &Arc<Self>, host: &str, mut req: Value) -> Result<Value, String> {
        let chan = self.chan(host)?;
        let id = chan.next.fetch_add(1, Ordering::SeqCst);
        req["req"] = json!(id);
        let (tx, rx) = mpsc::channel();
        lock(&chan.waiters).insert(id, tx);
        let sent = chan.send(&req);
        let r = if sent {
            rx.recv_timeout(REQUEST_TIMEOUT)
        } else {
            Err(mpsc::RecvTimeoutError::Disconnected)
        };
        lock(&chan.waiters).remove(&id);
        match r {
            Ok(v) => match v["error"].as_str() {
                Some(e) if v["conflict"] != true => Err(e.to_string()),
                _ => Ok(v),
            },
            Err(mpsc::RecvTimeoutError::Timeout) => Err(format!("{host} didn't answer.")),
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                thread::sleep(Duration::from_millis(50)); // let stderr land
                let err = lock(&chan.err).clone();
                Err(if err.is_empty() {
                    "The connection dropped.".into()
                } else if err.contains("unknown command") {
                    // A helper from before file access (same version number
                    // in a development build).
                    format!("{host} has an older Playdown helper without file access. Update Playdown, then connect again.")
                } else {
                    format!("The server helper failed: {err}")
                })
            }
        }
    }

    /// The folder `window`'s explorer shows on `host` (None: none there).
    pub fn watch(self: &Arc<Self>, window: &str, target: Option<(String, String)>) {
        let want = target.as_ref().map(|(h, _)| h.clone());
        let changed: Vec<String> = {
            let mut w = lock(&self.watches);
            let mut hosts: Vec<String> = w
                .iter_mut()
                .filter_map(|(h, m)| m.remove(window).map(|_| h.clone()))
                .collect();
            if let Some((host, path)) = target {
                w.entry(host.clone())
                    .or_default()
                    .insert(window.into(), path);
                hosts.push(host);
            }
            hosts.sort();
            hosts.dedup();
            hosts
        };
        for host in changed {
            if want.as_deref() == Some(host.as_str()) {
                // Not up: it is watched once the channel opens.
                if let Ok(c) = self.chan(&host) {
                    self.send_watch(&host, &c);
                }
            } else if let Some(c) = self.live_chan(&host) {
                // Fewer folders there now; no channel is opened just for that.
                self.send_watch(&host, &c);
            }
        }
    }

    fn live_chan(&self, host: &str) -> Option<Arc<Chan>> {
        lock(&self.chans)
            .get(host)
            .filter(|c| !c.dead.load(Ordering::SeqCst))
            .cloned()
    }

    fn send_watch(&self, host: &str, c: &Chan) {
        let mut roots: Vec<String> = lock(&self.watches)
            .get(host)
            .map(|m| m.values().cloned().collect())
            .unwrap_or_default();
        roots.sort();
        roots.dedup();
        // Fire and forget (req 0): nothing waits for this reply.
        c.send(&json!({ "op": "watch", "paths": roots, "req": 0 }));
    }

    /// The connection to `host` closes: its channel ends (a save in flight
    /// still lands) and its uploads stop.
    fn close_host(&self, host: &str) {
        let chan = lock(&self.chans).remove(host);
        if let Some(c) = chan {
            lock(&c.tx).take();
            let until = Instant::now() + CLOSE_GRACE;
            while !c.dead.load(Ordering::SeqCst) && Instant::now() < until {
                thread::sleep(Duration::from_millis(20));
            }
            if let Some(mut ch) = lock(&c.child).take() {
                stop_child(&mut ch);
            }
        }
        let theirs: Vec<u64> = lock(&self.uploads)
            .iter()
            .filter(|(_, u)| u.host == host)
            .map(|(id, _)| *id)
            .collect();
        for id in theirs {
            self.cancel_upload(id);
        }
    }

    /// A closed window: its watch goes and its uploads stop (no one is
    /// left to see them finish).
    pub fn release_window(self: &Arc<Self>, window: &str) {
        self.watch(window, None);
        let mine: Vec<u64> = lock(&self.uploads)
            .iter()
            .filter(|(_, u)| u.window == window)
            .map(|(id, _)| *id)
            .collect();
        for id in mine {
            self.cancel_upload(id);
        }
    }

    // ---- uploads -------------------------------------------------------

    /// Send local files and folders into `dir` on `host`; progress arrives
    /// as `upload` events. Returns the upload's id (for cancel).
    pub fn upload(
        self: &Arc<Self>,
        window: &str,
        host: &str,
        dir: &str,
        paths: Vec<String>,
    ) -> Result<u64, String> {
        let conn = self
            .servers
            .conn(host)
            .ok_or_else(|| format!("Not connected to {host}."))?;
        let entries = gather(&paths)?;
        let total: u64 = entries.iter().map(|e| e.size).sum();
        let label = match paths.as_slice() {
            [one] => Path::new(one)
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| one.clone()),
            many => format!("{} items", many.len()),
        };
        let mut child = conn.helper_channel("recv")?;
        let id = self.next_upload.fetch_add(1, Ordering::SeqCst);
        let (stdin, stdout, stderr) =
            (child.stdin.take(), child.stdout.take(), child.stderr.take());
        let up = Arc::new(Upload {
            host: host.into(),
            window: window.into(),
            child: Mutex::new(Some(child)),
            cancelled: AtomicBool::new(false),
        });
        lock(&self.uploads).insert(id, up.clone());
        let mut ev = UploadEvent {
            id,
            host: host.into(),
            dir: dir.into(),
            label,
            sent: 0,
            total,
            state: "running",
            error: None,
            top: Vec::new(),
        };
        self.sink.upload(window, &ev);

        let err_line = Arc::new(Mutex::new(String::new()));
        if let Some(err) = stderr {
            let last = err_line.clone();
            thread::spawn(move || {
                for line in BufReader::new(err).lines().map_while(Result::ok) {
                    if !line.trim().is_empty() {
                        *lock(&last) = line;
                    }
                }
            });
        }
        // Writer: the header, then each entry and its bytes.
        let write_err = Arc::new(Mutex::new(None::<String>));
        if let Some(mut w) = stdin {
            let (dir, werr) = (dir.to_string(), write_err.clone());
            thread::spawn(move || {
                // A broken pipe is the helper's failure: it says why.
                if let Err(Fail::Local(e)) = send_entries(&mut w, &dir, &entries) {
                    *lock(&werr) = Some(e);
                }
            });
        }
        // Reader: progress, then the outcome.
        let (me, window) = (self.clone(), window.to_string());
        thread::spawn(move || {
            let mut last = Instant::now();
            let mut result: Option<Value> = None;
            if let Some(out) = stdout {
                let mut r = BufReader::new(out);
                let mut buf = Vec::new();
                loop {
                    buf.clear();
                    match (&mut r).take(1 << 20).read_until(b'\n', &mut buf) {
                        Ok(n) if n > 0 && buf.ends_with(b"\n") => {}
                        _ => break,
                    }
                    let Ok(v) = serde_json::from_slice::<Value>(&buf) else {
                        continue;
                    };
                    if let Some(got) = v["got"].as_u64() {
                        ev.sent = got;
                    }
                    if v["done"] == true || v["error"].is_string() {
                        result = Some(v);
                        break;
                    }
                    if last.elapsed() >= PROGRESS_EVERY {
                        last = Instant::now();
                        me.sink.upload(&window, &ev);
                    }
                }
            }
            if let Some(mut c) = lock(&up.child).take() {
                stop_child(&mut c);
            }
            lock(&me.uploads).remove(&id);
            match result {
                Some(v) if v["done"] == true => {
                    ev.state = "done";
                    ev.sent = ev.total;
                    ev.top = v["top"]
                        .as_array()
                        .map(|a| {
                            a.iter()
                                .filter_map(|p| Some(uri(&ev.host, p.as_str()?)))
                                .collect()
                        })
                        .unwrap_or_default();
                }
                _ if up.cancelled.load(Ordering::SeqCst) => ev.state = "cancelled",
                other => {
                    ev.state = "failed";
                    let helper = other.and_then(|v| v["error"].as_str().map(String::from));
                    let local = lock(&write_err).clone();
                    let stderr = Some(lock(&err_line).clone()).filter(|s| !s.is_empty());
                    // A local file that couldn't be read cuts the upload
                    // off: that is the cause, not the helper's "cut off".
                    ev.error = Some(
                        local
                            .or(helper)
                            .or(stderr)
                            .unwrap_or_else(|| "The connection dropped.".into()),
                    );
                }
            }
            me.sink.upload(&window, &ev);
        });
        Ok(id)
    }

    /// Stop an upload: its channel ends, the helper removes the file it
    /// was writing (files already complete stay).
    pub fn cancel_upload(&self, id: u64) {
        let up = lock(&self.uploads).get(&id).cloned();
        if let Some(up) = up {
            up.cancelled.store(true, Ordering::SeqCst);
            if let Some(mut c) = lock(&up.child).take() {
                stop_child(&mut c);
            }
        }
    }

    /// App exit: end every channel and upload (they would end with the
    /// masters anyway; this reaps them).
    pub fn shutdown(&self) {
        for up in lock(&self.uploads).drain().map(|(_, u)| u) {
            up.cancelled.store(true, Ordering::SeqCst);
            if let Some(mut c) = lock(&up.child).take() {
                stop_child(&mut c);
            }
        }
        for c in lock(&self.chans).drain().map(|(_, c)| c) {
            if let Some(mut ch) = lock(&c.child).take() {
                stop_child(&mut ch);
            }
        }
    }
}

/// One thing to upload: a folder, or a file and its size.
struct Entry {
    rel: String,
    local: Option<PathBuf>,
    size: u64,
    mode: u32,
}

/// What the dropped paths amount to. Symlinks inside folders are skipped
/// (no loops); a dropped symlink itself is followed.
fn gather(paths: &[String]) -> Result<Vec<Entry>, String> {
    let mut out = Vec::new();
    for p in paths {
        let path = Path::new(p);
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .ok_or_else(|| format!("Can't upload {p}"))?;
        let m = std::fs::metadata(path).map_err(|e| format!("{name}: {e}"))?;
        add(&mut out, path, &name, &m)?;
    }
    Ok(out)
}

fn mode_of(m: &std::fs::Metadata) -> u32 {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        m.permissions().mode() & 0o777
    }
    #[cfg(not(unix))]
    {
        let _ = m;
        0o644
    }
}

fn add(out: &mut Vec<Entry>, path: &Path, rel: &str, m: &std::fs::Metadata) -> Result<(), String> {
    if m.is_dir() {
        out.push(Entry {
            rel: rel.into(),
            local: None,
            size: 0,
            mode: 0,
        });
        let mut kids: Vec<_> = std::fs::read_dir(path)
            .map_err(|e| format!("{rel}: {e}"))?
            .flatten()
            .collect();
        kids.sort_by_key(|e| e.file_name());
        for k in kids {
            let Ok(km) = std::fs::symlink_metadata(k.path()) else {
                continue;
            };
            if km.file_type().is_symlink() {
                continue;
            }
            let name = k.file_name().to_string_lossy().into_owned();
            add(out, &k.path(), &format!("{rel}/{name}"), &km)?;
        }
    } else if m.is_file() {
        out.push(Entry {
            rel: rel.into(),
            local: Some(path.to_path_buf()),
            size: m.len(),
            mode: mode_of(m),
        });
    }
    Ok(())
}

/// Why sending stopped: a local file (the reason to show), or the channel.
#[derive(Debug)]
enum Fail {
    Local(String),
    Pipe,
}

fn send_entries(w: &mut impl Write, dir: &str, entries: &[Entry]) -> Result<(), Fail> {
    let io = |_: std::io::Error| Fail::Pipe;
    writeln!(w, "{}", json!({ "to": dir })).map_err(io)?;
    let mut buf = vec![0u8; 256 * 1024];
    for e in entries {
        let Some(local) = &e.local else {
            writeln!(w, "{}", json!({ "path": e.rel, "dir": true })).map_err(io)?;
            continue;
        };
        let f = std::fs::File::open(local).map_err(|x| Fail::Local(format!("{}: {x}", e.rel)))?;
        writeln!(
            w,
            "{}",
            json!({ "path": e.rel, "size": e.size, "mode": e.mode })
        )
        .map_err(io)?;
        // Exactly the size announced, even if the file changes meanwhile.
        let mut r = f.take(e.size);
        let mut left = e.size;
        while left > 0 {
            let n = r
                .read(&mut buf)
                .map_err(|x| Fail::Local(format!("{}: {x}", e.rel)))?;
            if n == 0 {
                return Err(Fail::Local(format!(
                    "{} got shorter while uploading.",
                    e.rel
                )));
            }
            w.write_all(&buf[..n]).map_err(io)?;
            left -= n as u64;
        }
    }
    writeln!(w, "{}", json!({ "end": true })).map_err(io)?;
    w.flush().map_err(io)
}

// ---- Tauri glue ------------------------------------------------------------

pub struct TauriFsSink {
    pub app: tauri::AppHandle,
}

impl FsSink for TauriFsSink {
    fn changed(&self, paths: Vec<String>, tree: bool) {
        use tauri::Emitter;
        // fs-change is what local folders send: open files reload, trees
        // refresh. fs-modified: only open files reload.
        let ev = if tree { "fs-change" } else { "fs-modified" };
        let _ = self.app.emit(ev, paths);
    }
    fn upload(&self, window: &str, ev: &UploadEvent) {
        use tauri::Emitter;
        let _ = self.app.emit_to(window, "upload-progress", ev);
    }
}

async fn blocking<T: Send + 'static>(
    f: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| e.to_string())?
}

/// A file request (tree, realpath, stat, mkdir, create, rename, trash,
/// search), passed through.
#[tauri::command]
pub async fn server_fs(
    fs: tauri::State<'_, Arc<ServerFs>>,
    host: String,
    req: Value,
) -> Result<Value, String> {
    let fs = fs.inner().clone();
    blocking(move || fs.request(&host, req)).await
}

#[derive(Serialize)]
pub struct TextFile {
    text: String,
    stamp: String,
}

#[tauri::command]
pub async fn server_read_text(
    fs: tauri::State<'_, Arc<ServerFs>>,
    host: String,
    path: String,
) -> Result<TextFile, String> {
    let fs = fs.inner().clone();
    blocking(move || {
        let v = fs.request(&host, json!({ "op": "read", "path": path }))?;
        let bytes = B64
            .decode(v["data"].as_str().unwrap_or(""))
            .map_err(|e| e.to_string())?;
        let text = String::from_utf8(bytes).map_err(|_| "Not a text file.".to_string())?;
        Ok(TextFile {
            text,
            stamp: v["stamp"].as_str().unwrap_or("").into(),
        })
    })
    .await
}

#[tauri::command]
pub async fn server_read_data_url(
    fs: tauri::State<'_, Arc<ServerFs>>,
    host: String,
    path: String,
) -> Result<String, String> {
    let fs = fs.inner().clone();
    blocking(move || {
        let v = fs.request(&host, json!({ "op": "read", "path": path }))?;
        let mime = crate::image_mime(Path::new(&path));
        Ok(format!(
            "data:{mime};base64,{}",
            v["data"].as_str().unwrap_or("")
        ))
    })
    .await
}

#[derive(Serialize)]
pub struct Saved {
    #[serde(skip_serializing_if = "Option::is_none")]
    stamp: Option<String>,
    /// Set instead when the file changed on the server since `expect`.
    #[serde(skip_serializing_if = "Option::is_none")]
    conflict: Option<String>,
}

#[tauri::command]
pub async fn server_write_text(
    fs: tauri::State<'_, Arc<ServerFs>>,
    host: String,
    path: String,
    text: String,
    expect: Option<String>,
) -> Result<Saved, String> {
    let fs = fs.inner().clone();
    blocking(move || {
        let mut req = json!({ "op": "write", "path": path, "data": B64.encode(text.as_bytes()) });
        if let Some(e) = expect {
            req["expect"] = json!(e);
        }
        let v = fs.request(&host, req)?;
        Ok(if v["conflict"] == true {
            Saved {
                stamp: None,
                conflict: Some(
                    v["error"]
                        .as_str()
                        .unwrap_or("Changed on the server.")
                        .into(),
                ),
            }
        } else {
            Saved {
                stamp: v["stamp"].as_str().map(String::from),
                conflict: None,
            }
        })
    })
    .await
}

/// The folder this window's explorer shows on a server; none clears it.
#[tauri::command]
pub async fn server_watch(
    window: tauri::Window,
    fs: tauri::State<'_, Arc<ServerFs>>,
    host: Option<String>,
    path: Option<String>,
) -> Result<(), String> {
    let fs = fs.inner().clone();
    let label = window.label().to_string();
    blocking(move || {
        fs.watch(&label, host.zip(path));
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn server_upload(
    window: tauri::Window,
    fs: tauri::State<'_, Arc<ServerFs>>,
    host: String,
    dir: String,
    paths: Vec<String>,
) -> Result<u64, String> {
    let fs = fs.inner().clone();
    let label = window.label().to_string();
    blocking(move || fs.upload(&label, &host, &dir, paths)).await
}

#[tauri::command]
pub async fn server_upload_cancel(
    fs: tauri::State<'_, Arc<ServerFs>>,
    id: u64,
) -> Result<(), String> {
    let fs = fs.inner().clone();
    blocking(move || {
        fs.cancel_upload(id);
        Ok(())
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::servers::tests::{ssh_left, OnDrop};
    use crate::servers::{Sink, StateEvent};
    use std::process::Command;

    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("pd-fs-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn drops_are_gathered_folders_first_without_symlinks() {
        let d = scratch("gather");
        std::fs::create_dir_all(d.join("proj/src")).unwrap();
        std::fs::write(d.join("proj/src/main.rs"), "fn main() {}").unwrap();
        std::fs::write(d.join("proj/README.md"), "# hi").unwrap();
        std::fs::write(d.join("photo.png"), [0u8; 10]).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(d.join("proj"), d.join("proj/loop")).unwrap();
        let s = |p: &str| d.join(p).to_string_lossy().into_owned();
        let e = gather(&[s("proj"), s("photo.png")]).unwrap();
        let got: Vec<(&str, u64, bool)> = e
            .iter()
            .map(|x| (x.rel.as_str(), x.size, x.local.is_some()))
            .collect();
        assert_eq!(
            got,
            [
                ("proj", 0, false),
                ("proj/README.md", 4, true),
                ("proj/src", 0, false),
                ("proj/src/main.rs", 12, true),
                ("photo.png", 10, true),
            ]
        );
        let mut out = Vec::new();
        send_entries(&mut out, "/srv/in", &e).unwrap();
        let text = String::from_utf8_lossy(&out);
        assert!(text.starts_with("{\"to\":\"/srv/in\"}\n"));
        assert!(text.contains("fn main() {}"));
        assert!(text.ends_with("{\"end\":true}\n"));
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Records what reaches the windows, for the live test.
    #[derive(Default)]
    struct Rec {
        states: Mutex<Vec<String>>,
        changed: Mutex<Vec<String>>,
        uploads: Mutex<Vec<UploadEvent>>,
    }

    impl Sink for Rec {
        fn output(&self, _: &str, _: &str) {}
        fn replay(&self, _: &str, _: &str) {}
        fn exit(&self, _: &str) {}
        fn state(&self, ev: &StateEvent) {
            eprintln!("  [{}] {} {:?}", ev.host, ev.state, ev.detail);
            lock(&self.states).push(ev.state.into());
        }
    }

    impl FsSink for Rec {
        fn changed(&self, paths: Vec<String>, _tree: bool) {
            lock(&self.changed).extend(paths);
        }
        fn upload(&self, _: &str, ev: &UploadEvent) {
            lock(&self.uploads).push(ev.clone());
        }
    }

    impl Rec {
        fn until(&self, what: &str, secs: u64, ok: impl Fn(&Rec) -> bool) {
            let end = Instant::now() + Duration::from_secs(secs);
            while !ok(self) {
                assert!(Instant::now() < end, "timed out: {what}");
                thread::sleep(Duration::from_millis(50));
            }
        }
        fn upload_end(&self, id: u64, secs: u64) -> UploadEvent {
            self.until("upload end", secs, |r| {
                lock(&r.uploads)
                    .iter()
                    .any(|u| u.id == id && u.state != "running")
            });
            lock(&self.uploads)
                .iter()
                .find(|u| u.id == id && u.state != "running")
                .cloned()
                .unwrap()
        }
    }

    fn names(fs: &Arc<ServerFs>, host: &str, dir: &str) -> Vec<String> {
        let t = fs
            .request(host, json!({ "op": "tree", "path": dir }))
            .unwrap();
        t["tree"]
            .as_array()
            .unwrap()
            .iter()
            .map(|n| n["n"].as_str().unwrap().to_string())
            .collect()
    }

    fn write(
        fs: &Arc<ServerFs>,
        host: &str,
        path: &str,
        text: &str,
        expect: Option<&str>,
    ) -> Value {
        let mut req = json!({ "op": "write", "path": path, "data": B64.encode(text) });
        if let Some(e) = expect {
            req["expect"] = json!(e);
        }
        fs.request(host, req).unwrap()
    }

    /// Against a real server, like servers::tests::live (same variables);
    /// everything stays in the scratch folder.
    ///   cargo test --lib server_fs::tests::live -- --ignored --nocapture
    #[test]
    #[ignore]
    fn live() {
        let host = std::env::var("PLAYDOWN_TEST_HOST").expect("PLAYDOWN_TEST_HOST");
        let base = std::env::var("PLAYDOWN_REMOTE_HOME").expect("PLAYDOWN_REMOTE_HOME");
        assert!(
            base.starts_with("/tmp/pd-"),
            "use a /tmp/pd-* scratch folder"
        );
        assert!(!ssh_left(), "an ssh from an earlier run is still there");
        let local = scratch("live");
        let _cleanup = OnDrop(|| {
            let script = format!(
                "PLAYDOWN_SERVER_DIR={base}/state {base}/bin/playdown-server stop; rm -rf {base}; ls -d {base} 2>&1"
            );
            let out = Command::new("ssh")
                .args(["-o", "BatchMode=yes", "--", &host, &script])
                .output()
                .unwrap();
            eprintln!("cleanup: {}", String::from_utf8_lossy(&out.stdout).trim());
            let _ = std::fs::remove_dir_all(&local);
        });

        let rec = Arc::new(Rec::default());
        let servers = Servers::new(rec.clone());
        servers
            .connect(&host, "w1")
            .unwrap_or_else(|e| panic!("connect: {e}"));
        let fs = ServerFs::new(servers.clone(), rec.clone());
        let h = host.as_str();

        // The folder, a new subfolder and file; names already taken refused.
        let t = Instant::now();
        let real = fs
            .request(h, json!({ "op": "realpath", "path": base }))
            .unwrap();
        eprintln!("first file request (opens the channel): {:?}", t.elapsed());
        assert_eq!(real["dir"], true);
        let work = format!("{base}/work");
        fs.request(h, json!({ "op": "mkdir", "path": format!("{work}/docs") }))
            .unwrap();
        let again = fs.request(h, json!({ "op": "mkdir", "path": format!("{work}/docs") }));
        assert!(again.unwrap_err().contains("already exists"));
        fs.request(
            h,
            json!({ "op": "create", "path": format!("{work}/docs/a.md") }),
        )
        .unwrap();

        // Watching the folder: a save shows up as a change.
        fs.watch("w1", Some((host.clone(), work.clone())));
        let t = Instant::now();
        let saved = write(&fs, h, &format!("{work}/docs/a.md"), "# A\nneedle\n", None);
        eprintln!("save: {:?}", t.elapsed());
        let a_uri = uri(h, &format!("{work}/docs/a.md"));
        rec.until("change event", 10, |r| lock(&r.changed).contains(&a_uri));

        // Read back; a stale save is refused, a current one goes through.
        let r = fs
            .request(
                h,
                json!({ "op": "read", "path": format!("{work}/docs/a.md") }),
            )
            .unwrap();
        assert_eq!(
            B64.decode(r["data"].as_str().unwrap()).unwrap(),
            b"# A\nneedle\n"
        );
        assert_eq!(r["stamp"], saved["stamp"]);
        let stamp = r["stamp"].as_str().unwrap().to_string();
        write(
            &fs,
            h,
            &format!("{work}/docs/a.md"),
            "# A\nneedle v2\n",
            Some(&stamp),
        );
        let c = write(
            &fs,
            h,
            &format!("{work}/docs/a.md"),
            "# stale\n",
            Some(&stamp),
        );
        assert_eq!(c["conflict"], true, "{c}");

        // Rename, search, trash.
        fs.request(
            h,
            json!({ "op": "rename", "from": format!("{work}/docs/a.md"), "to": format!("{work}/docs/b.md") }),
        )
        .unwrap();
        let s = fs
            .request(
                h,
                json!({ "op": "search", "path": work, "query": "NEEDLE" }),
            )
            .unwrap();
        assert_eq!(s["matches"][0]["path"], format!("{work}/docs/b.md"));
        let tr = fs
            .request(
                h,
                json!({ "op": "trash", "path": format!("{work}/docs/b.md") }),
            )
            .unwrap();
        assert!(
            tr["to"]
                .as_str()
                .unwrap()
                .starts_with(&format!("{base}/trash/")),
            "{tr}"
        );
        assert_eq!(names(&fs, h, &format!("{work}/docs")), Vec::<String>::new());

        // Upload a folder and a file; then the same file again, renamed.
        std::fs::create_dir_all(local.join("proj/sub")).unwrap();
        std::fs::write(local.join("proj/notes.md"), "notes").unwrap();
        let big: Vec<u8> = (0..20u32 << 20)
            .map(|i| (i.wrapping_mul(2654435761) >> 24) as u8)
            .collect();
        std::fs::write(local.join("proj/sub/big.bin"), &big).unwrap();
        std::fs::write(local.join("one.txt"), "one").unwrap();
        let p = |n: &str| local.join(n).to_string_lossy().into_owned();
        let t = Instant::now();
        let id = fs
            .upload("w1", h, &work, vec![p("proj"), p("one.txt")])
            .unwrap();
        let end = rec.upload_end(id, 120);
        let secs = t.elapsed().as_secs_f64();
        assert_eq!(end.state, "done", "{end:?}");
        eprintln!(
            "uploaded {} MB in {secs:.1}s ({:.1} MB/s)",
            end.total >> 20,
            end.total as f64 / secs / 1048576.0
        );
        assert_eq!(
            end.top,
            [
                uri(h, &format!("{work}/proj")),
                uri(h, &format!("{work}/one.txt"))
            ]
        );
        let progress = lock(&rec.uploads)
            .iter()
            .filter(|u| u.id == id && u.state == "running")
            .count();
        assert!(progress > 2, "progress events: {progress}");
        let st = fs
            .request(
                h,
                json!({ "op": "stat", "path": format!("{work}/proj/sub/big.bin") }),
            )
            .unwrap();
        assert_eq!(st["size"], big.len());
        let id = fs.upload("w1", h, &work, vec![p("one.txt")]).unwrap();
        assert_eq!(
            rec.upload_end(id, 30).top,
            [uri(h, &format!("{work}/one (1).txt"))]
        );

        // Cancelled midway: no half file stays.
        let id = fs
            .upload(
                "w1",
                h,
                &format!("{work}/docs"),
                vec![p("proj/sub/big.bin")],
            )
            .unwrap();
        rec.until("some progress", 30, |r| {
            lock(&r.uploads)
                .iter()
                .any(|u| u.id == id && u.sent > 1 << 20)
        });
        fs.cancel_upload(id);
        assert_eq!(rec.upload_end(id, 10).state, "cancelled");
        thread::sleep(Duration::from_millis(500));
        assert_eq!(
            names(&fs, h, &format!("{work}/docs")),
            Vec::<String>::new(),
            "half file left"
        );

        // The link drops: requests fail meanwhile, then work again on a new
        // channel, and the watch comes back with it.
        let pid = servers.conn(h).unwrap().master_pid().unwrap();
        Command::new("kill")
            .args(["-9", &pid.to_string()])
            .status()
            .unwrap();
        rec.until("reconnecting", 10, |r| {
            lock(&r.states).iter().any(|s| s == "reconnecting")
        });
        rec.until("reconnected", 60, |r| {
            lock(&r.states).iter().filter(|s| *s == "connected").count() >= 2
        });
        assert_eq!(names(&fs, h, &format!("{work}/docs")), Vec::<String>::new());
        lock(&rec.changed).clear();
        write(&fs, h, &format!("{work}/after.md"), "x", None);
        let after = uri(h, &format!("{work}/after.md"));
        rec.until("change event after reconnect", 10, |r| {
            lock(&r.changed).contains(&after)
        });

        // Disconnect: the file channel closes with the connection (no
        // shutdown call needed), and no ssh of ours stays.
        servers.disconnect(h, "w1");
        let end = Instant::now() + Duration::from_secs(5);
        while !lock(&fs.chans).is_empty() {
            assert!(Instant::now() < end, "file channel left open");
            thread::sleep(Duration::from_millis(50));
        }
        let end = Instant::now() + Duration::from_secs(5);
        while ssh_left() {
            assert!(Instant::now() < end, "ssh processes left behind");
            thread::sleep(Duration::from_millis(100));
        }
        eprintln!("no ssh process left");
    }
}
