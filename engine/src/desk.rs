//! What is open on this computer: the workspaces and the sessions in them, with
//! or without a window that shows them. It answers what clients ask of these,
//! as Playdown did through its bridge before 2.0 (`remote/bridge.rs`).

mod chats;

use crate::api::For;
use crate::awake::Awake;
use crate::chat::{self, Agent, Chats, Opening};
use crate::env::Env;
use crate::files::Files;
use crate::history::{self, History, Measured};
use crate::home::Home;
use crate::meters::Meters;
use crate::outbox::Answer;
use crate::remote::bridge::{self, Hub, Request};
use crate::settings::Settings;
use crate::setup::Setup;
use crate::store::{self, Found, Kept, Kind, Store, Workspace};
use crate::term::{now_ms, Shell};
use crate::update::Updates;
use crate::voice::Voice;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::{oneshot, Notify};
use tokio::task::JoinHandle;
use tokio::time::Instant;

/// Changes this close together are one new list.
const TOGETHER: Duration = Duration::from_millis(50);
/// How long until something that did not work is tried again.
const AGAIN: Duration = Duration::from_secs(10);
/// The most sessions that are offered after a restart: with nobody there to
/// answer they would become more each time.
const OFFERED_MOST: usize = 100;

pub const VIEW_ONLY: &str = "this device is view-only";
const BAD: &str = "bad arguments";
const NO_WORKSPACE: &str = "no such workspace";
const NO_FOLDER: &str = "no such folder";
const NO_SESSION: &str = "no such session";

struct Session {
    /// What is kept of it for after a restart.
    kept: store::Session,
    label: String,
    /// That its shell has ended was said.
    ended: bool,
    /// The last `session_info`, without its ID.
    told: Value,
}

impl std::ops::Deref for Session {
    type Target = store::Session;
    fn deref(&self) -> &store::Session {
        &self.kept
    }
}

#[derive(Default)]
struct Open {
    workspaces: Vec<Workspace>,
    sessions: Vec<Session>,
    /// Those of before the engine started, until someone says which of them are
    /// wanted (CONTRACT.md, K6.6, `lost`).
    offered: Vec<store::Session>,
    /// The engine before this one crashed, and that was not looked at yet.
    crashed: bool,
}

impl Open {
    /// The workspace of a folder, a new one if it is not open. True: it was.
    fn workspace(&mut self, root: &str) -> (String, bool) {
        if let Some(there) = self.workspaces.iter().find(|w| w.root == root) {
            return (there.ws.clone(), true);
        }
        // The names of windows, which is what they were before 2.0.
        let taken = |ws: &str| {
            let ids = self.workspaces.iter().map(|w| &w.ws);
            ids.chain(self.offered.iter().map(|s| &s.ws))
                .any(|id| id == ws)
        };
        let ws = std::iter::once("main".to_string())
            .chain((1..).map(|n| format!("win-{n}")))
            .find(|ws| !taken(ws))
            .unwrap_or_default();
        self.workspaces.push(Workspace {
            ws: ws.clone(),
            root: root.to_string(),
        });
        (ws, false)
    }

    /// The one that is meant when none is named: a new one if there is none.
    fn usual(&mut self) -> String {
        match self.workspaces.first() {
            _ if self.root("main").is_some() => "main".into(),
            Some(first) => first.ws.clone(),
            None => self.workspace("").0,
        }
    }

    fn root(&self, ws: &str) -> Option<&str> {
        let there = self.workspaces.iter().find(|w| w.ws == ws)?;
        Some(&there.root)
    }

    /// Take a session out of the list.
    fn remove(&mut self, id: &str) -> bool {
        let Some(at) = self.sessions.iter().position(|s| s.id == id) else {
            return false;
        };
        self.sessions.remove(at);
        self.sweep();
        true
    }

    /// A workspace without a folder goes with its last session: there is
    /// nothing else in it.
    fn sweep(&mut self) {
        let used: Vec<&str> = (self.sessions.iter().map(|s| &s.ws))
            .chain(self.offered.iter().map(|s| &s.ws))
            .map(String::as_str)
            .collect();
        self.workspaces
            .retain(|w| !w.root.is_empty() || used.contains(&w.ws.as_str()));
    }

    /// Have what was open before the engine started: the workspaces are open
    /// again, the sessions are offered.
    fn take_in(&mut self, found: Found) {
        for before in found.kept.workspaces {
            let there = |w: &Workspace| w.ws == before.ws || w.root == before.root;
            if !self.workspaces.iter().any(there) {
                self.workspaces.push(before);
            }
        }
        let sessions = found.kept.sessions.into_iter();
        self.offered
            .extend(sessions.filter(|s| self.workspaces.iter().any(|w| w.ws == s.ws)));
        let many = self.offered.len().saturating_sub(OFFERED_MOST);
        if many > 0 {
            // The oldest go first.
            let mut ages: Vec<u64> = self.offered.iter().map(|s| s.opened).collect();
            ages.sort_unstable();
            self.offered.retain(|s| s.opened >= ages[many]);
        }
        self.crashed |= found.crashed;
        self.sweep();
    }

    /// What there would be to offer if the engine ended now.
    fn kept(&self) -> Kept {
        let offered = self.offered.iter().cloned();
        Kept {
            workspaces: self.workspaces.clone(),
            // A chat without a conversation has nothing to go on with.
            sessions: offered
                .chain(self.ordered().map(|s| s.kept.clone()))
                .filter(|s| s.kind == Kind::Terminal || s.talk.is_some())
                .collect(),
        }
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
    /// A chat takes a while to open. One at a time, so that no conversation is open
    /// twice.
    opening: tokio::sync::Mutex<()>,
    changed: Notify,
    store: Arc<Store>,
    /// There may be something new to keep.
    unsaved: Notify,
    files: Files,
    meters: Meters,
    voice: Voice,
    setup: Setup,
    updates: Updates,
    history: History,
    awake: Awake,
}

/// The desk, and the tasks that serve it.
pub struct Running {
    pub desk: Arc<Desk>,
    serving: JoinHandle<()>,
    looking: JoinHandle<()>,
    keeping: JoinHandle<()>,
    recording: JoinHandle<()>,
    waking: JoinHandle<()>,
    stop: oneshot::Sender<()>,
}

impl Running {
    /// Close everything, and wait until it has ended.
    pub async fn end(self) {
        self.serving.abort();
        self.looking.abort();
        self.recording.abort();
        self.waking.abort();
        // While what is open is still written there.
        let desk = self.desk.clone();
        let _ = off_the_loop(move || desk.history.pause()).await;
        let _ = self.stop.send(());
        let _ = self.keeping.await;
        let hub = &self.desk.hub;
        tokio::join!(
            self.desk.meters.end(),
            self.desk.voice.end(),
            self.desk.setup.end(),
            self.desk.updates.end(),
            hub.terminals.end(),
            hub.chats.end()
        );
    }
}

impl Desk {
    pub fn start(settings: Arc<Settings>, home: &Home, person: PathBuf) -> Result<Running, String> {
        let env = Arc::<Env>::default();
        let chats = Chats::new(person.clone(), home.uploads(), env.clone());
        let (hub, asked) = bridge::of_the_engine(chats);
        let (store, mut found) = Store::open(home.state(), hub.clone())?;
        hub.chats.names.take_in(std::mem::take(&mut found.names));
        let store = Arc::new(store);
        let mut open = Open::default();
        open.take_in(found);
        let desk = Arc::new(Desk {
            files: Files::new(person.clone(), hub.clone()),
            voice: Voice::new(home.dir(), &person, env.clone()),
            setup: Setup::new(home.dir(), &person, env.clone()),
            updates: Updates::new(),
            meters: Meters::new(home, &person, settings.clone(), env),
            history: History::new(store.clone(), hub.clone()),
            awake: Awake::new(settings.clone()),
            hub,
            settings,
            reports: home.shell(),
            person,
            open: Mutex::new(open),
            opening: Default::default(),
            changed: Notify::new(),
            store,
            unsaved: Notify::new(),
        });
        desk.announce();
        desk.hub.set_up(true);
        let (stop, stopped) = oneshot::channel();
        Ok(Running {
            serving: tokio::spawn(desk.clone().serve(asked)),
            looking: tokio::spawn(desk.clone().look()),
            keeping: tokio::spawn(desk.clone().keep(stopped)),
            recording: tokio::spawn(desk.clone().record()),
            waking: tokio::spawn(desk.clone().stay_awake()),
            stop,
            desk,
        })
    }

    /// Write down what is open whenever that changes, and once more at the end.
    async fn keep(self: Arc<Self>, mut stopped: oneshot::Receiver<()>) {
        let mut saved = None;
        let mut again = false;
        loop {
            let end = tokio::select! {
                _ = self.unsaved.notified() => false,
                _ = tokio::time::sleep(AGAIN), if again => false,
                _ = &mut stopped => true,
            };
            let desk = self.clone();
            let before = saved.take();
            let kept = tokio::task::spawn_blocking(move || {
                let names = &desk.hub.chats.names;
                if let Some(mut found) = desk.store.found_late() {
                    names.take_in(std::mem::take(&mut found.names));
                    desk.open.lock().unwrap().take_in(found);
                    desk.changed.notify_one();
                }
                let now = desk.open.lock().unwrap().kept();
                let done = before.as_ref() == Some(&now) || desk.store.keep(&now);
                let named = names.unsaved();
                let named_too = named.is_empty() || desk.store.name(&named);
                if named_too {
                    names.saved(&named);
                }
                if end {
                    desk.store.close();
                }
                (done && named_too).then_some(now)
            });
            saved = kept.await.unwrap_or_default();
            again = saved.is_none();
            if end {
                return;
            }
        }
    }

    /// Say which of the folders that are open again the system does not let the
    /// engine into, until it does.
    async fn look(self: Arc<Self>) {
        let mut barred: Vec<String> = Vec::new();
        let all = |open: &Open| -> Vec<String> {
            let roots = open.workspaces.iter().map(|w| w.root.clone());
            roots.filter(|root| !root.is_empty()).collect()
        };
        let mut look_at = all(&self.open.lock().unwrap());
        while !look_at.is_empty() {
            for root in look_at {
                let folder = root.clone();
                // Whoever has to be asked first may take a while to answer.
                let read = off_the_loop(move || std::fs::read_dir(folder).map(drop)).await;
                let open = all(&self.open.lock().unwrap()).contains(&root);
                let no = |e: std::io::Error| e.kind() == std::io::ErrorKind::PermissionDenied;
                let now = open && read.is_ok_and(|read| read.is_err_and(no));
                let before = barred.contains(&root);
                if now && !before {
                    self.hub
                        .stand(json!({ "ev": "trouble", "kind": "no_access", "path": root }));
                    barred.push(root);
                } else if before && !now {
                    self.hub.stand(
                        json!({ "ev": "trouble", "kind": "no_access", "path": root, "over": true }),
                    );
                    barred.retain(|known| *known != root);
                }
            }
            tokio::time::sleep(AGAIN).await;
            look_at = barred.clone();
        }
    }

    /// Every five seconds what each session takes, as long as there is one, or
    /// someone who looks at the computer.
    async fn record(self: Arc<Self>) {
        let watched = &self.hub.watched;
        loop {
            let mut paused = false;
            loop {
                let begun = watched.begun.notified();
                if watched.is(&None) || !self.open.lock().unwrap().sessions.is_empty() {
                    break;
                }
                if !paused {
                    paused = true;
                    let desk = self.clone();
                    let _ = off_the_loop(move || desk.history.pause()).await;
                    continue;
                }
                begun.await;
            }
            tokio::time::sleep(history::next()).await;
            let desk = self.clone();
            let look = move || {
                desk.history.look(&desk.measured());
                desk.tell_of_terminals();
            };
            let _ = off_the_loop(look).await;
        }
    }

    /// As long as someone wants it, or an agent works.
    async fn stay_awake(self: Arc<Self>) {
        loop {
            let state = self.awake.news().await;
            let event = json!({ "ev": "awake", "state": state });
            self.hub.tell(For::Full, event);
        }
    }

    fn measured(&self) -> Vec<Measured> {
        let open = self.open.lock().unwrap();
        let sessions = open.sessions.iter();
        sessions.map(|session| self.measure(session)).collect()
    }

    fn measure(&self, session: &Session) -> Measured {
        let id = &session.id;
        let (key, leader) = match session.kind {
            Kind::Terminal => {
                let terminal = self.hub.terminals.get(id);
                let runs = terminal.filter(|terminal| terminal.shown().ended.is_none());
                (format!("term:{id}"), runs.map(|terminal| terminal.leader))
            }
            // It is the same graph when it is opened again.
            Kind::Chat => {
                let leader = self.hub.chats.get(id).and_then(|chat| chat.leader());
                let id = session.talk.as_ref().unwrap_or(id);
                (format!("chat:{id}"), leader)
            }
        };
        Measured {
            id: id.clone(),
            key,
            leader,
        }
    }

    pub fn hub(&self) -> &Arc<Hub> {
        &self.hub
    }

    async fn serve(self: Arc<Self>, (mut asked, mut rpc): bridge::Asked) {
        let (terminals, chats) = (self.hub.terminals.clone(), self.hub.chats.clone());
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
                biased;
                _ = second.tick(), if !terminals.is_empty() => terminals.second(),
                _ = self.changed.notified() => {
                    due.get_or_insert_with(|| Instant::now() + TOGETHER);
                }
                _ = terminals.changed() => {
                    due.get_or_insert_with(|| Instant::now() + TOGETHER);
                }
                _ = chats.changed() => {
                    due.get_or_insert_with(|| Instant::now() + TOGETHER);
                }
                _ = tell => {
                    due = None;
                    self.announce();
                }
                line = asked.recv() => match line {
                    Some(line) => self.take(&line),
                    None => return,
                },
                // After what the same client has said before.
                Some(request) = rpc.recv() => {
                    tokio::spawn(self.clone().answer(request));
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
        self.awake
            .works(sessions.iter().any(|row| row["status"] == "working"));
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
        self.tell_of_chats();
        self.hub.chats.make_room();
        self.unsaved.notify_one();
        self.hub.watched.begun.notify_one();
    }

    fn shown(&self, session: &Session) -> Option<Shown> {
        if session.kind == Kind::Chat {
            let (row, since) = self.hub.chats.get(&session.id)?.row();
            return Some(Shown {
                title: row.title,
                status: row.status,
                since,
                ask: row.ask,
                flow: row.flow.map(|flow| chat::with_clock(flow, now_ms())),
            });
        }
        let shown = self.hub.terminals.get(&session.id)?.shown();
        Some(Shown {
            title: shown.title,
            status: shown.status.name(),
            since: shown.since,
            ask: None,
            flow: None,
        })
    }

    fn sessions(&self, open: &Open) -> Vec<Value> {
        let row = |s: &Session| {
            let mut row = json!({ "id": s.id, "ws": s.ws, "label": s.label });
            // None: it is just being closed.
            let shown = self.shown(s)?;
            row["status"] = json!(shown.status);
            row["since"] = json!(shown.since);
            if let Some(title) = shown.title {
                row["title"] = json!(title);
            }
            if s.kind == Kind::Chat {
                row["kind"] = json!("claude-ui");
            }
            if let Some(ask) = shown.ask {
                row["pv"] = ask;
            }
            if let Some(flow) = shown.flow {
                row["wf"] = flow;
            }
            if let Some(custom) = &s.custom {
                row["custom"] = json!(custom);
            }
            if s.agent {
                row["agent"] = json!(true);
            }
            Some(row)
        };
        open.ordered().filter_map(row).collect()
    }

    fn take(self: &Arc<Self>, line: &str) {
        let Ok(req) = serde_json::from_str::<Value>(line) else {
            return;
        };
        let id = req["id"].as_str().unwrap_or_default();
        match req["op"].as_str().unwrap_or_default() {
            "client_gone" => {
                if let Some(cid) = req["cid"].as_u64() {
                    self.files.left(cid);
                }
            }
            "sessions" => self.hub.say_sessions_again(),
            "open" => {
                let ws = req["ws"].as_str().filter(|ws| ws.len() <= 32);
                if let Err(why) = self.open_for_device(ws, req["agent"] == true, None) {
                    crate::log::line(&format!("[terminal] {why}"));
                }
            }
            "ui_open" => {
                let desk = self.clone();
                tokio::spawn(async move {
                    if let Err(why) = desk.open_for_phone(&req).await {
                        crate::log::line(&format!("[chat] {why}"));
                    }
                });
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

    async fn answer(self: Arc<Self>, (mut req, room): Request) {
        let Some(cid) = req["cid"].as_u64() else {
            return;
        };
        let (rid, args) = (req["rid"].take(), req["args"].take());
        let look_only = req["ro"].as_bool().unwrap_or(true);
        let long = req["long"] == true;
        let cmd = req["cmd"].as_str().unwrap_or_default();
        let start = |ok: bool, what: &str| {
            format!(r#"{{"ev":"rpc_result","rid":{rid},"cid":{cid},"ok":{ok},"{what}":"#)
        };
        let good = start(true, "result");
        let answer = if Files::knows(cmd) {
            let open = look_only.then(|| self.roots());
            let cmd = cmd.to_string();
            self.files.answer(cid, cmd, args, open, good).await
        } else {
            let result = if Meters::knows(cmd) {
                let open = look_only.then(|| self.roots());
                self.meters.answer(cmd, &args, open).await
            } else if Voice::knows(cmd) && !look_only {
                self.voice.answer(cmd, args).await
            } else if Setup::knows(cmd) && !look_only {
                self.setup.answer(cmd, args).await
            } else if Updates::knows(cmd) && !look_only {
                self.updates.answer(cmd).await
            } else if matches!(cmd, "ui_row" | "ui_kids") {
                self.texts(cmd, &args, long).await
            } else {
                self.rpc(cmd, &args, look_only).await
            };
            result.map(|result| Answer::from(format!("{good}{result}}}")))
        };
        drop(room);
        let answer = answer.unwrap_or_else(|why| {
            let why = Value::from(why);
            format!("{}{why}}}", start(false, "error")).into()
        });
        self.hub.answer_when(cid, answer).await;
    }

    /// The folders that are open.
    fn roots(&self) -> Vec<String> {
        let open = self.open.lock().unwrap();
        open.workspaces.iter().map(|w| w.root.clone()).collect()
    }

    /// `session_detail`: all that is known of a session but its graph.
    async fn detail(self: &Arc<Self>, id: &str) -> Result<Value, String> {
        let (mut detail, measured) = {
            let open = self.open.lock().unwrap();
            let session = open.sessions.iter().find(|s| s.id == id);
            let session = session.ok_or(NO_SESSION)?;
            let shown = self.shown(session).ok_or(NO_SESSION)?;
            let name = session.custom.clone().or(shown.title);
            let detail = json!({
                "id": id,
                "kind": session.kind.name(),
                "name": name.unwrap_or_else(|| session.label.clone()),
                "ws": session.ws,
                "cwd": session.cwd,
                "opened": session.opened,
                "status": shown.status,
                "since": shown.since,
            });
            (detail, self.measure(session))
        };
        let desk = self.clone();
        let (used, top, claude) = off_the_loop(move || desk.history.now(&measured)).await?;
        if let Some(branch) = branch(Path::new(detail["cwd"].as_str().unwrap_or_default())) {
            detail["branch"] = json!(branch);
        }
        if let Some(chat) = self.hub.chats.get(id) {
            let (agent, about) = (chat.agent(), chat.about());
            if !agent.is_first() {
                let mut said = about.unwrap_or_else(|| json!({}));
                (said["id"], said["name"]) = (agent.id.into(), agent.label.into());
                detail["agent"] = said;
            } else if let Some(about) = about {
                detail["claude"] = about;
            }
        }
        // Its last words are still there after it has ended.
        if let Some(said) = self.meters.line_of(id).filter(|_| claude) {
            let known = [
                "session_id",
                "model",
                "context_used",
                "context_size",
                "cost_usd",
            ];
            let known = known.iter().filter(|key| !said[**key].is_null());
            detail["claude"] = known
                .map(|key| (key.to_string(), said[*key].clone()))
                .collect();
        }
        (detail["now"], detail["top"]) = (used, json!(top));
        Ok(detail)
    }

    async fn history(self: &Arc<Self>, args: &Value) -> Result<Value, String> {
        let range = args["range"].as_str().ok_or(BAD)?.to_string();
        let key = match text(args, "id")? {
            None => None,
            Some(id) => {
                let open = self.open.lock().unwrap();
                let session = open.sessions.iter().find(|s| s.id == id);
                Some(self.measure(session.ok_or(NO_SESSION)?).key)
            }
        };
        let desk = self.clone();
        off_the_loop(move || desk.history.history(key.as_deref(), &range)).await?
    }

    async fn rpc(
        self: &Arc<Self>,
        cmd: &str,
        args: &Value,
        look_only: bool,
    ) -> Result<Value, String> {
        match cmd {
            "default_shell" => return Ok(json!(Shell::of_person(None).name())),
            "session_detail" => return self.detail(args["id"].as_str().ok_or(BAD)?).await,
            "usage_history" => return self.history(args).await,
            _ => {}
        }
        if look_only {
            return Err(VIEW_ONLY.into());
        }
        if let Some(answer) = self.chat_rpc(cmd, args).await {
            return answer;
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
                let (ws, root) = self.workspace_or_first(ws)?;
                let cwd = self.folder_or(cwd, &root).await?;
                let id = self.open_terminal(&ws, &cwd, agent, None)?;
                Ok(json!({ "id": id }))
            }
            // The person logs in there.
            "agent_login" => {
                let provider = args["provider"].as_str();
                let provider = provider.ok_or("missing argument: provider")?;
                let command = self.meters.login_command(provider).await?;
                let ws = text(args, "ws")?.filter(|ws| !ws.is_empty());
                let ws = self.open_for_device(ws.as_deref(), false, Some(command))?;
                Ok(json!({ "cmd": command, "ws": ws }))
            }
            "keep_awake_get" => Ok(self.awake.says()),
            "keep_awake_set" => self.awake.set(args).ok_or(BAD)?,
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
            "sessions_lost" => {
                let open = self.open.lock().unwrap();
                let row = |s: &store::Session| {
                    let name = s.custom.clone().unwrap_or_else(|| label(s));
                    let mut row = json!({
                        "id": s.id, "kind": s.kind.name(), "name": name, "ws": s.ws, "cwd": s.cwd,
                    });
                    if let Some(talk) = &s.talk {
                        row["session_id"] = json!(talk);
                    }
                    row
                };
                let sessions: Vec<Value> = open.offered.iter().map(row).collect();
                Ok(json!({ "crashed": open.crashed, "sessions": sessions }))
            }
            "usage_clear" => {
                let desk = self.clone();
                off_the_loop(move || desk.history.clear()).await??;
                Ok(Value::Null)
            }
            "sessions_reopen" => {
                let ids: Vec<&str> = args["ids"]
                    .as_array()
                    .and_then(|ids| ids.iter().map(Value::as_str).collect())
                    .ok_or(BAD)?;
                self.reopen(&ids).await?;
                Ok(Value::Null)
            }
            _ => Err(format!("not in this engine yet: {cmd}")),
        }
    }

    /// `ui_row` and `ui_kids`
    async fn texts(&self, cmd: &str, args: &Value, long: bool) -> Result<Value, String> {
        let id = args["id"].as_str().ok_or(BAD)?;
        let chat = self.hub.chats.get(id).ok_or(NO_SESSION)?;
        match cmd {
            "ui_row" => self.hub.chats.row(&chat, args).await,
            _ => self.hub.chats.kids(&chat, args, long).await,
        }
    }

    /// The workspace that a client names, or the first one, and its folder.
    fn workspace_or_first(&self, ws: Option<String>) -> Result<(String, String), String> {
        let open = self.open.lock().unwrap();
        let ws = ws.or_else(|| open.workspaces.first().map(|w| w.ws.clone()));
        let ws = ws.ok_or(NO_WORKSPACE)?;
        let root = open.root(&ws).ok_or(NO_WORKSPACE)?.to_string();
        Ok((ws, root))
    }

    /// The folder that a client names, or that of the workspace.
    async fn folder_or(&self, cwd: Option<String>, root: &str) -> Result<PathBuf, String> {
        let Some(cwd) = cwd.map(PathBuf::from) else {
            return Ok(self.start_in(root));
        };
        let good = cwd.is_absolute() && {
            let cwd = cwd.clone();
            off_the_loop(move || cwd.is_dir()).await?
        };
        good.then_some(cwd).ok_or_else(|| NO_FOLDER.into())
    }

    /// A phone may not say where: the workspace that it is in now.
    fn workspace_for_device(&self, ws: Option<&str>) -> Result<(String, String), String> {
        let mut open = self.open.lock().unwrap();
        let ws = ws.map_or_else(|| open.usual(), str::to_string);
        let root = open.root(&ws).ok_or(NO_WORKSPACE)?.to_string();
        Ok((ws, root))
    }

    /// A phone asks for a terminal.
    fn open_for_device(
        &self,
        ws: Option<&str>,
        agent: bool,
        first: Option<&str>,
    ) -> Result<String, String> {
        let (ws, root) = self.workspace_for_device(ws)?;
        self.open_terminal(&ws, &self.start_in(&root), agent, first)?;
        Ok(ws)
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

    /// `first`: a command that it begins with.
    fn open_terminal(
        &self,
        ws: &str,
        cwd: &Path,
        agent: bool,
        first: Option<&str>,
    ) -> Result<String, String> {
        let kept = store::Session {
            agent,
            ..new_session(Kind::Terminal, ws, cwd.display().to_string(), None)
        };
        self.open_shell(kept, first, chats::Place::Last)
    }

    fn start_shell(
        &self,
        kept: store::Session,
        cwd: &Path,
        first: Option<&str>,
    ) -> Result<Session, String> {
        let reports = self.settings.is_on("shellIntegration");
        let shell = Shell::of_person(reports.then(|| self.reports.clone()))
            .with_meters(self.meters.of_terminals());
        let command = self.settings.get("agentCommand");
        let first = first.or(command.as_str().filter(|_| kept.agent));
        self.hub.terminals.open(&kept.id, &shell, cwd, first)?;
        Ok(Session {
            kept,
            label: shell.name(),
            ended: false,
            told: json!({}),
        })
    }

    /// Open those of the offered sessions again, and forget the others. What
    /// does not open stays offered.
    async fn reopen(&self, ids: &[&str]) -> Result<(), String> {
        let _one = self.opening.lock().await;
        let wanted = {
            let mut open = self.open.lock().unwrap();
            let offered = |id: &&str| open.offered.iter().any(|s| s.id == *id);
            if !ids.iter().all(offered) {
                return Err(NO_SESSION.into());
            }
            open.offered.retain(|s| ids.contains(&s.id.as_str()));
            open.offered.clone()
        };
        let (mut back, mut wrong) = (Vec::new(), None);
        for session in wanted {
            let started = match session.kind {
                Kind::Chat => self.start_chat(session, Opening::default()).await,
                Kind::Terminal => {
                    let cwd = Path::new(&session.cwd);
                    let cwd = if cwd.is_dir() {
                        cwd.into()
                    } else {
                        let open = self.open.lock().unwrap();
                        let root = open.root(&session.ws).unwrap_or_default().to_string();
                        drop(open);
                        self.start_in(&root)
                    };
                    self.start_shell(session, &cwd, None)
                }
            };
            match started {
                Ok(session) => back.push(session),
                Err(why) => wrong = Some(why),
            }
        }
        let closed = {
            let mut open = self.open.lock().unwrap();
            open.offered.retain(|s| back.iter().all(|b| b.id != s.id));
            let (mut back, closed): (Vec<_>, Vec<_>) =
                back.into_iter().partition(|s| open.root(&s.ws).is_some());
            // Where they were: before those that were opened since.
            back.append(&mut open.sessions);
            open.sessions = back;
            open.crashed &= wrong.is_some();
            open.sweep();
            closed
        };
        // With their workspace, in the meantime.
        for session in closed {
            self.shut(&session.id);
        }
        self.changed.notify_one();
        wrong.map_or(Ok(()), Err)
    }

    fn shut(&self, id: &str) {
        self.hub.close_session(id);
        self.meters.closed(id);
    }

    fn close(&self, id: &str) {
        if self.open.lock().unwrap().remove(id) {
            self.shut(id);
            self.changed.notify_one();
        }
    }

    /// It is the name of the conversation too, which a chat may not have yet
    /// (`tell_of_chats`), and which only the Claude in a terminal knows.
    fn rename(self: &Arc<Self>, id: &str, name: String) {
        let name = (!name.is_empty()).then_some(name);
        let names = &self.hub.chats.names;
        let mut open = self.open.lock().unwrap();
        let Some(session) = open.sessions.iter_mut().find(|s| s.id == id) else {
            return;
        };
        session.kept.custom = name.clone();
        self.changed.notify_one();
        if let Some(conversation) = &session.talk {
            names.set(conversation, name.as_deref(), now_ms());
        } else if session.kind == Kind::Terminal {
            let (desk, id) = (self.clone(), id.to_string());
            tokio::spawn(async move { desk.name_inside(&id, name).await });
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
        open.offered.retain(|s| s.ws != ws);
        let (gone, stay) = std::mem::take(&mut open.sessions)
            .into_iter()
            .partition(|s| s.ws == ws);
        open.sessions = stay;
        let gone: Vec<Session> = gone;
        drop(open);
        for session in gone {
            self.shut(&session.id);
        }
        self.changed.notify_one();
        Ok(())
    }
}

/// What the list says of a session that runs.
struct Shown {
    title: Option<String>,
    status: &'static str,
    since: u64,
    /// What a chat waits for, and the workflow that runs in it.
    ask: Option<Value>,
    flow: Option<Value>,
}

fn new_session(kind: Kind, ws: &str, cwd: String, talk: Option<String>) -> store::Session {
    store::Session {
        id: new_id(),
        kind,
        talk,
        speaks: Agent::first().id.into(),
        ws: ws.into(),
        cwd,
        custom: None,
        agent: false,
        opened: now_ms(),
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

/// What a session is called that nobody gave a name.
fn label(session: &store::Session) -> String {
    match session.kind {
        Kind::Terminal => Shell::of_person(None).name(),
        Kind::Chat => match Agent::with_id(&session.speaks) {
            Some(agent) => agent.label.into(),
            None => session.speaks.clone(),
        },
    }
}

/// For what may wait for a disk, or for a person.
pub async fn off_the_loop<T: Send + 'static>(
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
pub fn branch(dir: &Path) -> Option<String> {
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
