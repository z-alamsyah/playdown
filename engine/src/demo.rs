//! `start --demo`: projects, terminals and chats that are made up, so Playdown
//! Desktop can be built before the engine has sessions of its own.
//!
//! The content comes from `tests/fake_bridge.py`, the fake Playdown that
//! `playdown-remote` and the phone apps are tested with. It is the same file for
//! all of them, so what Desktop is built on is what the others were checked
//! against. It needs `python3`, and runs as a child of the engine for as long as
//! the engine does.
//!
//! Nothing of the person is read or changed: file commands stop at the edge of
//! `<engine folder>/demo`, no `claude` runs, and no port is opened.

use crate::home::private_dir;
use crate::log;
use crate::remote::bridge::{self, Hub};
use crate::scenario::Scenario;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;
use tokio::process::{Child, ChildStdin, Command};
use tokio::sync::oneshot;
use tokio::task::JoinHandle;

/// What there is with a scenario: everything, but for the engine that can hardly
/// do more than run.
pub fn groups(scenario: Option<Scenario>) -> &'static [&'static str] {
    match scenario {
        Some(Scenario::FewCaps) => &["engine", "hold", "settings"],
        _ => GROUPS,
    }
}

/// What the demo has of CONTRACT.md K6.
const GROUPS: &[&str] = &[
    "agents", "awake", "chat", "detail", "engine", "files", "group", "hold", "limits", "lost",
    "nodes", "preview", "quota", "remote", "row", "settings", "setup", "telegram", "terminal",
    "update", "usage", "voice",
];

const FAKE: &str = include_str!("../tests/fake_bridge.py");
/// What only Playdown Desktop asks it for. The fake reads it from beside itself.
const FAKE_DESKTOP: (&str, &str) = ("fake_desktop.py", include_str!("../tests/fake_desktop.py"));

/// The fake writes down what it was asked, for the tests to read.
const FAKE_LOG_MOST: u64 = 4 << 20;

pub struct Demo {
    pub hub: Arc<Hub>,
    /// The made-up home folder, with the projects in it.
    pub dir: PathBuf,
    /// There only while it runs: its socket and its process number.
    while_running: [PathBuf; 2],
    stop: oneshot::Sender<()>,
    minder: JoinHandle<()>,
}

/// Where the content is, and what is particular about it.
pub struct Content {
    pub dir: PathBuf,
    pub sock: PathBuf,
    pub script: PathBuf,
    /// More of the fake's own switches (`FAKE_...`).
    pub env: &'static [(&'static str, &'static str)],
}

impl Demo {
    pub async fn start(content: Content) -> Result<Demo, String> {
        let fake = Fake::set_up(content)?;
        let (dir, while_running) = (fake.dir.clone(), [fake.sock.clone(), fake.pid()]);
        let mut running = fake.spawn()?;
        if let Err(why) = fake.wait_until_it_listens(&mut running.child).await {
            running.end().await;
            return Err(why);
        }
        let hub = bridge::start(fake.sock.display().to_string(), false);
        let (stop, stopped) = oneshot::channel();
        let minder = tokio::spawn(fake.mind(running, stopped));
        // The first client should find the lists there already.
        for _ in 0..100 {
            if hub.last_workspaces.lock().unwrap().is_some() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        Ok(Demo {
            hub,
            dir,
            while_running,
            stop,
            minder,
        })
    }

    pub async fn stop(self, tidy: bool) {
        let _ = self.stop.send(());
        let _ = self.minder.await;
        if tidy {
            for file in self.while_running {
                let _ = std::fs::remove_file(file);
            }
        }
    }
}

struct Fake(Content);

impl std::ops::Deref for Fake {
    type Target = Content;
    fn deref(&self) -> &Content {
        &self.0
    }
}

impl Fake {
    fn set_up(content: Content) -> Result<Fake, String> {
        let fake = Fake(content);
        let no = |path: &Path, e: std::io::Error| format!("cannot write {}: {e}", path.display());
        private_dir(&fake.dir).map_err(|e| no(&fake.dir, e))?;
        let beside = fake.script.with_file_name(FAKE_DESKTOP.0);
        std::fs::write(&fake.script, FAKE).map_err(|e| no(&fake.script, e))?;
        std::fs::write(&beside, FAKE_DESKTOP.1).map_err(|e| no(&beside, e))?;
        std::fs::write(fake.log(), "").map_err(|e| no(&fake.log(), e))?;
        // Left by a demo that was killed.
        let _ = std::fs::remove_file(&fake.sock);
        Ok(fake)
    }

    fn log(&self) -> PathBuf {
        self.dir.join("fake.log")
    }
    fn pid(&self) -> PathBuf {
        self.dir.join("fake.pid")
    }

    fn spawn(&self) -> Result<Running, String> {
        let log = || {
            log::open(&self.log())
                .map(Stdio::from)
                .map_err(|e| format!("cannot write {}: {e}", self.log().display()))
        };
        let mut child = Command::new("python3")
            // Nothing from the person's own Python setup, and no cache files.
            .args(["-I", "-B"])
            .arg(&self.script)
            .arg(&self.sock)
            .env("FAKE_DIR", &self.dir)
            .env("FAKE_ONLY_OWN", "1")
            .env("FAKE_DESKTOP", "1")
            // Its stdin closes when the engine ends, however that happens.
            .env("FAKE_STOP_WITH_STDIN", "1")
            .envs(self.env.iter().copied())
            .current_dir(&self.dir)
            .stdin(Stdio::piped())
            .stdout(log()?)
            .stderr(log()?)
            .kill_on_drop(true)
            .spawn()
            .map_err(|e| format!("the demo needs python3, which did not start: {e}"))?;
        let _ = std::fs::write(self.pid(), format!("{}\n", child.id().unwrap_or_default()));
        let stdin = child.stdin.take();
        Ok(Running { child, stdin })
    }

    async fn wait_until_it_listens(&self, child: &mut Child) -> Result<(), String> {
        for _ in 0..500 {
            if self.sock.exists() {
                return Ok(());
            }
            if let Ok(Some(status)) = child.try_wait() {
                return Err(format!(
                    "the demo's content did not start ({status}): see {}",
                    self.log().display()
                ));
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        Err(format!(
            "the demo's content was not ready within 10 seconds: see {}",
            self.log().display()
        ))
    }

    /// Keep it running until told to stop. The hub connects again by itself.
    async fn mind(self, mut running: Running, mut stopped: oneshot::Receiver<()>) {
        let mut look = tokio::time::interval(log::LOOK_EVERY);
        loop {
            tokio::select! {
                _ = &mut stopped => {
                    running.end().await;
                    break;
                }
                _ = look.tick() => {
                    let _ = log::trim(&self.log(), FAKE_LOG_MOST);
                }
                ended = running.child.wait() => {
                    let how = ended.map_or_else(|e| e.to_string(), |status| status.to_string());
                    log::line(&format!("[demo] the made-up Playdown ended ({how}), starting it again"));
                    if tokio::time::timeout(Duration::from_secs(1), &mut stopped).await.is_ok() {
                        break;
                    }
                    match self.spawn() {
                        Ok(again) => running = again,
                        Err(why) => {
                            log::line(&format!("[demo] {why}"));
                            break;
                        }
                    }
                }
            }
        }
    }
}

struct Running {
    child: Child,
    /// Held here for as long as it should run: it stops when this closes, and
    /// `Child::wait` would close it if it were still in there.
    stdin: Option<ChildStdin>,
}

impl Running {
    /// Ask it to go, and make sure that it went.
    async fn end(mut self) {
        drop(self.stdin.take());
        if tokio::time::timeout(Duration::from_secs(2), self.child.wait())
            .await
            .is_err()
        {
            let _ = self.child.kill().await; // waits for it as well
        }
    }
}
