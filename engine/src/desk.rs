//! What is open on this computer: the workspaces and the sessions in them, with
//! or without a window that shows them. It answers what clients ask of these,
//! as Playdown did through its bridge before 2.0 (`remote/bridge.rs`).

use crate::remote::bridge::{self, Hub};
use crate::settings::Settings;
use crate::term::Shell;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::{mpsc, Notify};
use tokio::task::JoinHandle;
use tokio::time::Instant;

/// Changes this close together are one new list.
const TOGETHER: Duration = Duration::from_millis(50);

const VIEW_ONLY: &str = "this device is view-only";
const BAD: &str = "bad arguments";
const NO_WORKSPACE: &str = "no such workspace";
const NO_FOLDER: &str = "no such folder";
const NO_SESSION: &str = "no such session";

struct Workspace {
    ws: String,
    /// Empty: no folder, for terminals that were opened without one.
    root: String,
}

struct Session {
    id: String,
    ws: String,
    label: String,
    /// The name a person gave it.
    custom: Option<String>,
    /// It was opened to run the agent.
    agent: bool,
    /// That its shell has ended was said.
    ended: bool,
}

#[derive(Default)]
struct Open {
    workspaces: Vec<Workspace>,
    sessions: Vec<Session>,
    /// The number of the next workspace.
    next: u32,
}

impl Open {
    /// The workspace of a folder, a new one if it is not open. True: it was.
    fn workspace(&mut self, root: &str) -> (String, bool) {
        if let Some(there) = self.workspaces.iter().find(|w| w.root == root) {
            return (there.ws.clone(), true);
        }
        // The names of windows, which is what they were before 2.0.
        let ws = if self.workspaces.iter().any(|w| w.ws == "main") {
            self.next += 1;
            format!("win-{}", self.next)
        } else {
            "main".into()
        };
        self.workspaces.push(Workspace {
            ws: ws.clone(),
            root: root.to_string(),
        });
        (ws, false)
    }

    fn root(&self, ws: &str) -> Option<&str> {
        let there = self.workspaces.iter().find(|w| w.ws == ws)?;
        Some(&there.root)
    }

    /// Take a session out of the list. One without a folder goes with its last
    /// session: there is nothing else in it.
    fn remove(&mut self, id: &str) -> bool {
        let Some(at) = self.sessions.iter().position(|s| s.id == id) else {
            return false;
        };
        let ws = self.sessions.remove(at).ws;
        if !self.sessions.iter().any(|s| s.ws == ws) {
            self.workspaces.retain(|w| w.ws != ws || !w.root.is_empty());
        }
        true
    }

    /// In the order of the workspaces, and in each of them in its own.
    fn ordered(&self) -> impl Iterator<Item = &Session> {
        self.workspaces
            .iter()
            .flat_map(|w| self.sessions.iter().filter(|s| s.ws == w.ws))
    }
}

pub struct Desk {
    hub: Arc<Hub>,
    settings: Arc<Settings>,
    /// For the startup file of the shell.
    reports: PathBuf,
    /// The home folder of the person.
    person: PathBuf,
    open: Mutex<Open>,
    changed: Notify,
}

/// The desk, and the task that serves it.
pub struct Running {
    pub desk: Arc<Desk>,
    serving: JoinHandle<()>,
}

impl Running {
    /// Close everything, and wait until it has ended.
    pub async fn end(self) {
        self.serving.abort();
        self.desk.hub.terminals.end().await;
    }
}

impl Desk {
    pub fn start(settings: Arc<Settings>, reports: PathBuf, person: PathBuf) -> Running {
        let (hub, asked) = bridge::of_the_engine();
        let desk = Arc::new(Desk {
            hub,
            settings,
            reports,
            person,
            open: Mutex::default(),
            changed: Notify::new(),
        });
        desk.announce();
        desk.hub.set_up(true);
        let serving = tokio::spawn(desk.clone().serve(asked));
        Running { desk, serving }
    }

    pub fn hub(&self) -> &Arc<Hub> {
        &self.hub
    }

    async fn serve(self: Arc<Self>, mut asked: mpsc::Receiver<String>) {
        let terminals = self.hub.terminals.clone();
        let mut second = tokio::time::interval(Duration::from_secs(1));
        second.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let mut due: Option<Instant> = None;
        loop {
            let tell = async {
                match due {
                    Some(at) => tokio::time::sleep_until(at).await,
                    None => std::future::pending().await,
                }
            };
            tokio::select! {
                line = asked.recv() => match line {
                    Some(line) => self.take(&line),
                    None => return,
                },
                _ = second.tick(), if !terminals.is_empty() => terminals.second(),
                _ = self.changed.notified() => {
                    due.get_or_insert_with(|| Instant::now() + TOGETHER);
                }
                _ = terminals.changed() => {
                    due.get_or_insert_with(|| Instant::now() + TOGETHER);
                }
                _ = tell => {
                    due = None;
                    self.announce();
                }
            }
        }
    }

    /// Tell every client what is open now, if that is new.
    fn announce(&self) {
        let (sessions, workspaces) = {
            let open = self.open.lock().unwrap();
            let sessions = self.sessions(&open);
            let workspaces = workspaces(&open, &sessions);
            (sessions, workspaces)
        };
        self.hub.lists(
            json!({ "ev": "sessions", "sessions": sessions }).to_string(),
            json!({ "ev": "workspaces", "workspaces": workspaces }).to_string(),
        );
        for session in &mut self.open.lock().unwrap().sessions {
            let terminal = self.hub.terminals.get(&session.id);
            let code = terminal.and_then(|terminal| terminal.shown().ended);
            if let (Some(code), false) = (code, session.ended) {
                session.ended = true;
                self.hub
                    .stand(json!({ "ev": "term_end", "id": session.id, "code": code }));
            }
        }
    }

    fn sessions(&self, open: &Open) -> Vec<Value> {
        let row = |s: &Session| {
            let mut row = json!({ "id": s.id, "ws": s.ws, "label": s.label });
            if let Some(terminal) = self.hub.terminals.get(&s.id) {
                let shown = terminal.shown();
                row["status"] = json!(shown.status.name());
                row["since"] = json!(shown.since);
                if let Some(title) = shown.title {
                    row["title"] = json!(title);
                }
            }
            if let Some(custom) = &s.custom {
                row["custom"] = json!(custom);
            }
            if s.agent {
                row["agent"] = json!(true);
            }
            row
        };
        open.ordered().map(row).collect()
    }

    fn take(self: &Arc<Self>, line: &str) {
        let Ok(req) = serde_json::from_str::<Value>(line) else {
            return;
        };
        let id = req["id"].as_str().unwrap_or_default();
        match req["op"].as_str().unwrap_or_default() {
            "rpc" => {
                let desk = self.clone();
                tokio::spawn(async move {
                    let answer = desk.rpc(&req).await;
                    let Some(cid) = req["cid"].as_u64() else {
                        return;
                    };
                    let mut line = match answer {
                        Ok(result) => json!({ "ok": true, "result": result }),
                        Err(why) => json!({ "ok": false, "error": why }),
                    };
                    line["ev"] = json!("rpc_result");
                    line["rid"] = req["rid"].clone();
                    line["cid"] = req["cid"].clone();
                    desk.hub.answer(cid, line.to_string());
                });
            }
            "sessions" => self.hub.say_sessions_again(),
            "open" => {
                let ws = req["ws"].as_str().filter(|ws| ws.len() <= 32);
                if let Err(why) = self.open_for_device(ws, req["agent"] == true) {
                    crate::log::line(&format!("[terminal] {why}"));
                }
            }
            "close" => self.close(id),
            "rename" => {
                if let Some(name) = req["name"].as_str().and_then(tab_name) {
                    self.rename(id, name);
                }
            }
            _ => {}
        }
    }

    async fn rpc(&self, req: &Value) -> Result<Value, String> {
        let args = &req["args"];
        let look_only = req["ro"].as_bool().unwrap_or(true);
        let cmd = req["cmd"].as_str().unwrap_or_default();
        if cmd == "default_shell" {
            return Ok(json!(Shell::of_person(None).name()));
        }
        if look_only {
            return Err(VIEW_ONLY.into());
        }
        match cmd {
            "workspace_open" => {
                let path = args["path"]
                    .as_str()
                    .filter(|path| !path.is_empty() && path.len() <= 4096)
                    .ok_or("missing argument: path")?;
                let path = PathBuf::from(path);
                // Reading it is what makes macOS ask the person, who is at the
                // computer now. That takes as long as they take to answer.
                let root = off_the_loop(move || folder(&path)).await??;
                let (ws, existing) = self.open.lock().unwrap().workspace(&root);
                self.changed.notify_one();
                Ok(json!({ "ws": ws, "existing": existing }))
            }
            "term_open" => {
                let ws = text(args, "ws")?;
                let cwd = text(args, "cwd")?;
                let agent = match args.get("agent") {
                    None => false,
                    Some(agent) => agent.as_bool().ok_or(BAD)?,
                };
                let (ws, root) = {
                    let open = self.open.lock().unwrap();
                    let ws = ws.or_else(|| open.workspaces.first().map(|w| w.ws.clone()));
                    let ws = ws.ok_or(NO_WORKSPACE)?;
                    let root = open.root(&ws).ok_or(NO_WORKSPACE)?.to_string();
                    (ws, root)
                };
                let cwd = match cwd {
                    Some(cwd) => {
                        let cwd = PathBuf::from(cwd);
                        let good = cwd.is_absolute() && {
                            let cwd = cwd.clone();
                            off_the_loop(move || cwd.is_dir()).await?
                        };
                        good.then_some(cwd).ok_or(NO_FOLDER)?
                    }
                    None => self.start_in(&root),
                };
                let id = self.open_terminal(&ws, &cwd, agent)?;
                Ok(json!({ "id": id }))
            }
            "session_move" => {
                let id = args["id"].as_str().ok_or(BAD)?;
                let to = args["position"].as_u64().ok_or(BAD)?;
                self.move_to(id, usize::try_from(to).unwrap_or(usize::MAX))?;
                Ok(Value::Null)
            }
            "workspace_close" => {
                self.close_workspace(args["ws"].as_str().unwrap_or_default())?;
                Ok(Value::Null)
            }
            _ => Err(format!("not in this engine yet: {cmd}")),
        }
    }

    /// A phone asks for a terminal, and may not say where. It has no answer but
    /// the next list.
    fn open_for_device(&self, ws: Option<&str>, agent: bool) -> Result<(), String> {
        let (ws, root) = {
            let mut open = self.open.lock().unwrap();
            let ws = match ws {
                Some(ws) => ws.to_string(),
                None if open.root("main").is_some() => "main".into(),
                None => match open.workspaces.first() {
                    Some(first) => first.ws.clone(),
                    None => open.workspace("").0,
                },
            };
            let root = open.root(&ws).ok_or(NO_WORKSPACE)?.to_string();
            (ws, root)
        };
        self.open_terminal(&ws, &self.start_in(&root), agent)?;
        Ok(())
    }

    /// Where a terminal of a workspace begins: in its folder, as long as that is
    /// there.
    fn start_in(&self, root: &str) -> PathBuf {
        let root = Path::new(root);
        if root.is_absolute() && root.is_dir() {
            root.into()
        } else {
            self.person.clone()
        }
    }

    fn open_terminal(&self, ws: &str, cwd: &Path, agent: bool) -> Result<String, String> {
        let reports = self.settings.is_on("shellIntegration");
        let shell = Shell::of_person(reports.then(|| self.reports.clone()));
        let command = self.settings.get("agentCommand");
        let first = command.as_str().filter(|_| agent);
        let id = new_id();
        self.hub.terminals.open(&id, &shell, cwd, first)?;
        let mut open = self.open.lock().unwrap();
        // Closed in the meantime.
        if open.root(ws).is_none() {
            drop(open);
            self.hub.close_terminal(&id);
            return Err(NO_WORKSPACE.into());
        }
        open.sessions.push(Session {
            id: id.clone(),
            ws: ws.to_string(),
            label: shell.name(),
            custom: None,
            agent,
            ended: false,
        });
        self.changed.notify_one();
        Ok(id)
    }

    fn close(&self, id: &str) {
        if self.open.lock().unwrap().remove(id) {
            self.hub.close_terminal(id);
            self.changed.notify_one();
        }
    }

    fn rename(&self, id: &str, name: String) {
        let mut open = self.open.lock().unwrap();
        if let Some(session) = open.sessions.iter_mut().find(|s| s.id == id) {
            session.custom = (!name.is_empty()).then_some(name);
            self.changed.notify_one();
        }
    }

    fn move_to(&self, id: &str, to: usize) -> Result<(), String> {
        let mut open = self.open.lock().unwrap();
        let at = open.sessions.iter().position(|s| s.id == id);
        let session = open.sessions.remove(at.ok_or(NO_SESSION)?);
        // Its new place among those of its own workspace, in the whole list.
        let beside: Vec<usize> = (0..open.sessions.len())
            .filter(|at| open.sessions[*at].ws == session.ws)
            .collect();
        let end = beside.last().map_or(open.sessions.len(), |last| last + 1);
        let at = beside.get(to).copied().unwrap_or(end);
        open.sessions.insert(at, session);
        self.changed.notify_one();
        Ok(())
    }

    fn close_workspace(&self, ws: &str) -> Result<(), String> {
        let mut open = self.open.lock().unwrap();
        open.root(ws).ok_or(NO_WORKSPACE)?;
        open.workspaces.retain(|w| w.ws != ws);
        let (gone, stay) = std::mem::take(&mut open.sessions)
            .into_iter()
            .partition(|s| s.ws == ws);
        open.sessions = stay;
        let gone: Vec<Session> = gone;
        drop(open);
        for session in gone {
            self.hub.close_terminal(&session.id);
        }
        self.changed.notify_one();
        Ok(())
    }
}

fn workspaces(open: &Open, sessions: &[Value]) -> Vec<Value> {
    let row = |w: &Workspace| {
        let own = || sessions.iter().filter(|s| s["ws"] == *w.ws);
        let name = w.root.rsplit('/').find(|part| !part.is_empty());
        let mut row = json!({
            "ws": w.ws,
            "root": w.root,
            "name": name.unwrap_or_default(),
            "open": true,
            "sessions": own().count(),
            "blocked": own().filter(|s| s["status"] == "blocked").count(),
        });
        if let Some(branch) = branch(Path::new(&w.root)) {
            row["branch"] = json!(branch);
        }
        row
    };
    open.workspaces.iter().map(row).collect()
}

/// For what may wait for a disk, or for a person.
async fn off_the_loop<T: Send + 'static>(
    what: impl FnOnce() -> T + Send + 'static,
) -> Result<T, String> {
    tokio::task::spawn_blocking(what)
        .await
        .map_err(|e| e.to_string())
}

/// The folder to open as a workspace, as the computer spells it: so one that is
/// open already is known, however it is written.
fn folder(path: &Path) -> Result<String, String> {
    if !path.is_absolute() {
        return Err("the folder must be a full path".into());
    }
    let real = std::fs::canonicalize(path).map_err(|e| no_folder(path, &e))?;
    if !real.is_dir() {
        return Err("not a folder".into());
    }
    std::fs::read_dir(&real).map_err(|e| no_folder(&real, &e))?;
    let real = real.into_os_string().into_string();
    real.map_err(|_| "unsupported folder name".into())
}

fn no_folder(path: &Path, e: &std::io::Error) -> String {
    if e.kind() != std::io::ErrorKind::PermissionDenied {
        return NO_FOLDER.into();
    }
    let mut why = format!("Playdown may not open {}", path.display());
    if cfg!(target_os = "macos") {
        why += ". Allow it in System Settings, Privacy & Security, Files and Folders";
    }
    why
}

/// A text among the arguments, if there is one.
fn text(args: &Value, name: &str) -> Result<Option<String>, String> {
    match args.get(name) {
        None => Ok(None),
        Some(value) => Ok(Some(value.as_str().ok_or(BAD)?.to_string())),
    }
}

/// A tab name from a client: one line of at most 80 characters. Empty: back to
/// the one it has by itself.
fn tab_name(raw: &str) -> Option<String> {
    let name = raw.trim().chars().filter(|c| !c.is_control());
    (raw.len() <= 1024).then(|| name.take(80).collect())
}

/// As the window before 2.0 made them (a UUID, version 4).
fn new_id() -> String {
    let n: u128 = rand::random();
    let n = n & !(0xf << 76) & !(0b11 << 62) | (4 << 76) | (0b10 << 62);
    let hex = format!("{n:032x}");
    let part = |from: usize, to: usize| &hex[from..to];
    format!(
        "{}-{}-{}-{}-{}",
        part(0, 8),
        part(8, 12),
        part(12, 16),
        part(16, 20),
        part(20, 32)
    )
}

/// The branch checked out in `dir`, or its short commit ID. Read from the files
/// of git, without running it.
fn branch(dir: &Path) -> Option<String> {
    let mut at = dir.is_absolute().then_some(dir);
    while let Some(dir) = at {
        let dot = dir.join(".git");
        let git = if dot.is_dir() {
            Some(dot)
        } else if dot.is_file() {
            // A worktree, which has a HEAD of its own.
            let text = std::fs::read_to_string(&dot).ok()?;
            let to = text.lines().find_map(|line| line.strip_prefix("gitdir:"))?;
            Some(dir.join(to.trim()))
        } else {
            None
        };
        if let Some(git) = git {
            let head = std::fs::read_to_string(git.join("HEAD")).ok()?;
            let head = head.trim();
            if let Some(name) = head.strip_prefix("ref:") {
                let name = name.trim();
                let name = name.strip_prefix("refs/heads/").unwrap_or(name);
                return (!name.is_empty()).then(|| name.to_string());
            }
            let id = head.get(..7)?;
            return id
                .bytes()
                .all(|b| b.is_ascii_hexdigit())
                .then(|| id.to_string());
        }
        at = dir.parent();
    }
    None
}
