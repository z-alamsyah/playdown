//! The terminals of the engine: a shell each, that goes on whether or not
//! someone shows it.

mod pty;
mod ring;
mod shell;
mod signs;
mod view;

pub use pty::Size;
pub use shell::{Shell, NOT_PASSED_ON};
pub use signs::Status;
pub use view::{Took, Views};

use crate::proc;
use pty::Pty;
use ring::Ring;
use signs::Signs;
use std::collections::HashMap;
use std::io;
use std::os::unix::process::ExitStatusExt;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;
use tokio::io::unix::{AsyncFd, AsyncFdReadyGuard};
use tokio::process::Child;
use tokio::sync::{mpsc, Notify};
use tokio::task::JoinSet;
use tokio::time::Instant;

/// Typed, and not read yet by the program. A paste into one that is busy waits
/// here; past this it is refused.
const TYPED_MOST: usize = 4 << 20;
/// At most one redraw of a terminal in this time, for everyone together: a
/// client that connects again and again must not keep a program repainting.
const REDRAW_EVERY: Duration = Duration::from_secs(1);
/// Below the shell's last words, as in the window before 2.0.
const ENDED: &[u8] = b"\r\n\x1b[90m[process exited]\x1b[0m\r\n";

/// Milliseconds since the epoch.
pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |t| t.as_millis() as u64)
}

pub struct Terminal {
    pub id: String,
    /// The shell. Its number is also that of everything it starts.
    pub leader: libc::pid_t,
    inner: Mutex<Inner>,
    typed: mpsc::UnboundedSender<Vec<u8>>,
    waiting: AtomicUsize,
    stop: Notify,
    closed: AtomicBool,
    /// Something about it that the list of sessions shows is different now.
    changed: Weak<Notify>,
}

struct Inner {
    /// `None`: the shell and everything in it has let go of the terminal.
    pty: Option<Arc<Pty>>,
    size: Size,
    ring: Ring,
    signs: Signs,
    /// Since when it has the status it has.
    since: u64,
    /// The connections that show it.
    watch: HashMap<u64, Arc<Notify>>,
    /// The connection of the device whose size it has, and that device's name.
    holder: Option<(u64, String)>,
    redrawn: Option<Instant>,
    /// How the shell ended.
    ended: Option<i32>,
}

/// What the list of sessions says of a terminal.
#[derive(Debug, Clone, PartialEq)]
pub struct Shown {
    pub title: Option<String>,
    pub status: Status,
    pub since: u64,
    pub ended: Option<i32>,
}

impl Terminal {
    pub fn is_closed(&self) -> bool {
        self.closed.load(Ordering::Acquire)
    }

    pub fn shown(&self) -> Shown {
        let inner = self.inner.lock().unwrap();
        Shown {
            title: inner.signs.title.clone(),
            status: inner.signs.status,
            since: inner.since,
            ended: inner.ended,
        }
    }

    /// As if typed at the keyboard.
    pub fn type_in(&self, data: Vec<u8>) -> Result<(), ()> {
        let len = data.len();
        if self.inner.lock().unwrap().ended.is_some()
            || self.waiting.load(Ordering::Relaxed) + len > TYPED_MOST
        {
            return Err(());
        }
        self.signs(|signs, _| signs.typed(&data, now_ms()));
        self.waiting.fetch_add(len, Ordering::Relaxed);
        self.typed.send(data).map_err(|_| ())
    }

    pub fn resize(&self, size: Size) {
        let mut inner = self.inner.lock().unwrap();
        if inner.size == size {
            return;
        }
        inner.size = size;
        if let Some(pty) = &inner.pty {
            let _ = pty.resize(size);
        }
    }

    /// Ask the program in it to draw its screen again, as after a change of
    /// size. False: there is none to ask, or it was asked just now.
    fn redraw(&self) -> bool {
        let mut inner = self.inner.lock().unwrap();
        if inner.redrawn.is_some_and(|at| at.elapsed() < REDRAW_EVERY) {
            return false;
        }
        let Some(group) = inner.pty.as_ref().and_then(|pty| pty.in_front()) else {
            return false;
        };
        inner.redrawn = Some(Instant::now());
        // SAFETY: a harmless signal to the programs in front in this terminal.
        unsafe { libc::killpg(group, libc::SIGWINCH) == 0 }
    }

    /// Take away the hold of a connection. True: it had it.
    fn let_go(&self, conn: u64) -> bool {
        let mut inner = self.inner.lock().unwrap();
        let had = inner.holder.as_ref().is_some_and(|(by, _)| *by == conn);
        if had {
            inner.holder = None;
        }
        had
    }

    /// True: someone else holds it now than before.
    fn held_by(&self, holder: Option<(u64, String)>) -> bool {
        let mut inner = self.inner.lock().unwrap();
        let before = std::mem::replace(&mut inner.holder, holder);
        let name = |holder: Option<(u64, String)>| holder.map(|(_, name)| name);
        name(before) != name(inner.holder.clone())
    }

    fn watch(&self, conn: u64, news: Arc<Notify>) {
        self.inner.lock().unwrap().watch.insert(conn, news);
    }

    fn unwatch(&self, conn: u64) {
        self.inner.lock().unwrap().watch.remove(&conn);
    }

    fn end(&self) -> u64 {
        self.inner.lock().unwrap().ring.end()
    }

    fn after(&self, at: u64, most: usize) -> Option<Vec<u8>> {
        self.inner.lock().unwrap().ring.after(at, most)
    }

    /// The last output, up to where that is, and whether a full-screen program
    /// has the screen.
    fn replay<T>(&self, most: usize, take: impl FnOnce([&[u8]; 3]) -> T) -> (T, u64, bool) {
        let inner = self.inner.lock().unwrap();
        let ring = &inner.ring;
        let taken = take(ring.replay(most).parts());
        (taken, ring.end(), ring.on_alternate_screen())
    }

    fn output(&self, data: &[u8]) {
        {
            let mut inner = self.inner.lock().unwrap();
            inner.ring.push(data);
            for news in inner.watch.values() {
                news.notify_one();
            }
        }
        self.signs(|signs, seen| signs.output(data, now_ms(), seen));
    }

    /// What happened, for its status and title.
    fn signs(&self, happened: impl FnOnce(&mut Signs, bool)) {
        let mut inner = self.inner.lock().unwrap();
        let seen = !inner.watch.is_empty();
        let signs = &mut inner.signs;
        let (status, title) = (signs.status, signs.title.clone());
        happened(signs, seen);
        let other_status = signs.status != status;
        if other_status || signs.title != title {
            if other_status {
                inner.since = now_ms();
            }
            if let Some(changed) = self.changed.upgrade() {
                changed.notify_one();
            }
        }
    }

    pub fn close(&self) {
        self.stop.notify_one();
    }

    /// Between the system's terminal and everyone who shows it, for as long as
    /// it is there.
    async fn run(
        self: Arc<Self>,
        pty: Arc<Pty>,
        mut child: Child,
        mut typed: mpsc::UnboundedReceiver<Vec<u8>>,
    ) {
        if let Ok(terminal) = AsyncFd::new(pty) {
            self.serve(&terminal, &mut child, &mut typed).await;
        }
        // Nobody can type or see anything any more, and the system tells the
        // programs so once the last of these is gone.
        self.inner.lock().unwrap().pty = None;
        self.closed.store(true, Ordering::Release);
        for news in self.inner.lock().unwrap().watch.values() {
            news.notify_one();
        }
        proc::end_session(self.leader).await;
        let _ = child.wait().await;
    }

    async fn serve(
        &self,
        terminal: &AsyncFd<Arc<Pty>>,
        child: &mut Child,
        typed: &mut mpsc::UnboundedReceiver<Vec<u8>>,
    ) {
        let mut buf = vec![0; 8 * 1024];
        let (mut open, mut ended) = (true, false);
        // Not taken yet by the program, and up to where it has.
        let (mut line, mut at) = (Vec::new(), 0);
        loop {
            tokio::select! {
                _ = self.stop.notified() => return,
                how = child.wait(), if !ended => {
                    ended = true;
                    // Its last words first.
                    for _ in 0..64 {
                        match terminal.get_ref().read(&mut buf) {
                            Ok(n) if n > 0 => self.output(&buf[..n]),
                            _ => break,
                        }
                    }
                    self.inner.lock().unwrap().ended = Some(code(how));
                    self.output(ENDED);
                    if let Some(changed) = self.changed.upgrade() {
                        changed.notify_one();
                    }
                }
                ready = terminal.readable(), if open => {
                    open = ready.is_ok_and(|ready| self.read(ready, &mut buf));
                }
                ready = terminal.writable(), if open && at < line.len() => {
                    let Ok(mut ready) = ready else { continue };
                    match ready.try_io(|pty| pty.get_ref().write(&line[at..])) {
                        Ok(Ok(n)) => {
                            at += n;
                            self.waiting.fetch_sub(n, Ordering::Relaxed);
                        }
                        // It takes nothing any more: what is left is lost.
                        Ok(Err(e)) if e.kind() != io::ErrorKind::Interrupted => {
                            self.waiting.fetch_sub(line.len() - at, Ordering::Relaxed);
                            at = line.len();
                        }
                        _ => {}
                    }
                }
                more = typed.recv(), if at == line.len() => {
                    (line, at) = (more.unwrap_or_default(), 0);
                    if !open {
                        self.waiting.fetch_sub(line.len(), Ordering::Relaxed);
                        at = line.len();
                    }
                }
            }
        }
    }

    /// Take what there is, but not for ever: others want to be served too.
    /// False: there will be no more.
    fn read(&self, mut ready: AsyncFdReadyGuard<'_, Arc<Pty>>, buf: &mut [u8]) -> bool {
        // The system hands out little at a time. Together it is one piece of
        // output, for the signs in it and for those who show it.
        for _ in 0..8 {
            let mut full = 0;
            let more = loop {
                match ready.try_io(|pty| pty.get_ref().read(&mut buf[full..])) {
                    Ok(Ok(0)) => break Some(false),
                    Ok(Ok(n)) => {
                        full += n;
                        if full == buf.len() {
                            break Some(true);
                        }
                    }
                    Ok(Err(e)) if e.kind() == io::ErrorKind::Interrupted => {}
                    Ok(Err(_)) => break Some(false),
                    Err(_) => break None,
                }
            };
            if full > 0 {
                self.output(&buf[..full]);
            }
            match more {
                Some(true) => {}
                Some(false) => return false,
                None => return true,
            }
        }
        true
    }
}

/// As a shell would say it: that of a program which a signal ended is 128 and
/// the number of the signal.
fn code(how: io::Result<std::process::ExitStatus>) -> i32 {
    let code = |how: std::process::ExitStatus| how.code().or(how.signal().map(|n| 128 + n));
    how.ok().and_then(code).unwrap_or(-1)
}

/// All of them.
pub struct Terminals {
    all: Mutex<HashMap<String, Arc<Terminal>>>,
    /// Those that are open, and those that are just ending.
    running: Mutex<JoinSet<()>>,
    /// There are no others, as there are in the demo.
    are_all: bool,
    changed: Arc<Notify>,
}

impl Terminals {
    pub fn new(are_all: bool) -> Terminals {
        Terminals {
            all: Mutex::new(HashMap::new()),
            running: Mutex::new(JoinSet::new()),
            are_all,
            changed: Arc::new(Notify::new()),
        }
    }

    fn are_all(&self) -> bool {
        self.are_all
    }

    pub fn is_empty(&self) -> bool {
        self.all.lock().unwrap().is_empty()
    }

    /// Resolves when a title or status is another one than before, or a shell
    /// has ended.
    pub async fn changed(&self) {
        self.changed.notified().await;
    }

    pub fn get(&self, id: &str) -> Option<Arc<Terminal>> {
        self.all.lock().unwrap().get(id).cloned()
    }

    fn all(&self) -> Vec<Arc<Terminal>> {
        self.all.lock().unwrap().values().cloned().collect()
    }

    /// Open one in `folder`. `first`: a command it begins with.
    pub fn open(
        &self,
        id: &str,
        shell: &Shell,
        folder: &Path,
        first: Option<&str>,
    ) -> Result<(), String> {
        let size = Size { cols: 80, rows: 24 };
        let (pty, child) = Pty::start(shell.command(id, folder), size)
            .map_err(|e| format!("cannot open a terminal: {e}"))?;
        let leader = child.id().unwrap_or_default() as libc::pid_t;
        let pty = Arc::new(pty);
        let (typed, to_type) = mpsc::unbounded_channel();
        let terminal = Arc::new(Terminal {
            id: id.to_string(),
            leader,
            inner: Mutex::new(Inner {
                pty: Some(pty.clone()),
                size,
                ring: Ring::default(),
                signs: Signs::default(),
                since: now_ms(),
                watch: HashMap::new(),
                holder: None,
                redrawn: None,
                ended: None,
            }),
            typed,
            waiting: AtomicUsize::new(0),
            stop: Notify::new(),
            closed: AtomicBool::new(false),
            changed: Arc::downgrade(&self.changed),
        });
        if let Some(first) = first {
            // The system keeps it until the shell reads.
            let line = format!("{first}\r").into_bytes();
            terminal.waiting.fetch_add(line.len(), Ordering::Relaxed);
            let _ = terminal.typed.send(line);
        }
        self.all
            .lock()
            .unwrap()
            .insert(id.to_string(), terminal.clone());
        let mut running = self.running.lock().unwrap();
        while running.try_join_next().is_some() {}
        running.spawn(terminal.run(pty, child, to_type));
        Ok(())
    }

    /// Close one, and end everything in it. True: a device held it.
    pub fn close(&self, id: &str) -> bool {
        let Some(terminal) = self.all.lock().unwrap().remove(id) else {
            return false;
        };
        terminal.close();
        terminal.held_by(None)
    }

    /// Once a second, for their status.
    pub fn second(&self) {
        for terminal in self.all() {
            terminal.signs(|signs, seen| signs.second(seen));
        }
    }

    /// Close all of them, and wait until everything in them has ended.
    pub async fn end(&self) {
        for (_, terminal) in self.all.lock().unwrap().drain() {
            terminal.close();
        }
        let mut running = std::mem::take(&mut *self.running.lock().unwrap());
        while running.join_next().await.is_some() {}
    }
}
