//! What is new for a client that connects with `engine=1` (CONTRACT.md, K6):
//! the `engine` part of `hello`, the commands and events of each group, and who
//! may use them. Any other client never sees a trace of it (K1).
//!
//! Every connection, on the engine's socket or from a phone, runs through
//! `remote::web::client`. One that asked for more has a [`Guest`] there.

use crate::engine::Mode;
use crate::group::{self, Group, Through, Why};
use crate::home::Home;
use crate::launch;
use crate::life::{Life, Quit};
use crate::lock::{Lock, Running};
use crate::nodes::{self, Nodes};
use crate::outbox::{Answer, Outbox};
use crate::remote::bridge::Hub;
use crate::remote::control::{self, Control};
use crate::remote::devices::now;
use crate::remote::https::State;
use crate::settings::{self, By, Settings};
use crate::telegram;
use crate::version;
use crate::ws::Room;
use axum::extract::ws::Utf8Bytes;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::{broadcast, watch, Notify};

/// Goes up only for a change that is not compatible.
const VERSION: u32 = 1;

/// Who may use a command, or gets an event: each is a part of the one before.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub enum For {
    /// Every client, look-only too.
    All,
    /// Clients with full access.
    Full,
    /// Only a program on this computer, through the engine's own socket.
    Socket,
}

/// The commands, by group.
const COMMANDS: &[(&str, &str, For)] = &[
    ("agents", "agents_list", For::Full),
    ("agents", "chat_past", For::Full),
    ("awake", "keep_awake_get", For::Full),
    ("awake", "keep_awake_set", For::Full),
    ("chat", "chat_as_terminal", For::Full),
    ("chat", "chat_open", For::Full),
    ("chat", "chat_unqueue", For::Full),
    ("chat", "claude_status", For::Full),
    ("chat", "list_skills", For::Full),
    ("chat", "session_fork", For::Full),
    ("chat", "term_claude", For::Full),
    ("chat", "term_claude_take", For::Full),
    ("detail", "session_detail", For::All),
    ("engine", "engine_log", For::Socket),
    ("engine", "engine_mode", For::Socket),
    ("engine", "engine_status", For::Full),
    ("engine", "engine_stop", For::Socket),
    ("files", "copy_into", For::Socket),
    ("files", "path_info", For::Full),
    ("group", "group_access", For::Socket),
    ("group", "group_decide", For::Socket),
    ("group", "group_join", For::Socket),
    ("group", "group_join_cancel", For::Socket),
    ("group", "group_leave", For::Socket),
    ("group", "group_remove", For::Socket),
    ("group", "group_rename", For::Socket),
    ("group", "group_state", For::Socket),
    ("hold", "engine_hold", For::Socket),
    ("hold", "engine_quit", For::Socket),
    ("limits", "client_limits", For::All),
    ("lost", "sessions_lost", For::Full),
    ("lost", "sessions_reopen", For::Full),
    ("nodes", "nodes_watch", For::All),
    ("preview", "html_preview_file", For::Full),
    ("quota", "agent_folder_add", For::Full),
    ("quota", "agent_folders_found", For::Full),
    ("quota", "claude_meter_connect", For::Full),
    ("quota", "quota_allow_keychain", For::Full),
    ("quota", "quota_auth", For::Full),
    ("quota", "quota_install", For::Full),
    ("quota", "quota_install_node", For::Full),
    ("quota", "quota_read", For::Full),
    ("quota", "quota_setup_stop", For::Full),
    ("quota", "quota_status", For::Full),
    ("quota", "quota_uninstall", For::Full),
    ("remote", "remote_access", For::Socket),
    ("remote", "remote_decide", For::Socket),
    ("remote", "remote_pair", For::Socket),
    ("remote", "remote_rename", For::Socket),
    ("remote", "remote_revoke", For::Socket),
    ("remote", "remote_state", For::Socket),
    ("row", "ui_kids", For::All),
    ("row", "ui_row", For::All),
    ("settings", "settings_get", For::Full),
    ("settings", "settings_set", For::Full),
    ("setup", "agentcfg_apply", For::Full),
    ("setup", "agentcfg_backups", For::Full),
    ("setup", "agentcfg_plan", For::Full),
    ("setup", "agentcfg_repo_cancel", For::Full),
    ("setup", "agentcfg_repo_fetch", For::Full),
    ("setup", "agentcfg_repo_install", For::Full),
    ("setup", "agentcfg_restore", For::Full),
    ("setup", "agentcfg_rule_diff", For::Full),
    ("setup", "agentcfg_scan", For::Full),
    ("terminal", "session_move", For::Full),
    ("terminal", "term_open", For::Full),
    ("terminal", "workspace_close", For::Full),
    ("update", "app_update_check", For::Socket),
    ("update", "app_update_install", For::Socket),
    ("update", "app_update_restart", For::Socket),
    ("usage", "usage_clear", For::Socket),
    ("usage", "usage_history", For::All),
    ("usage", "usage_watch", For::All),
    ("voice", "voice_download_model", For::Socket),
    ("voice", "voice_download_progress", For::Socket),
    ("voice", "voice_install_cli", For::Socket),
    ("voice", "voice_remove", For::Socket),
    ("voice", "voice_setup_stop", For::Socket),
    ("voice", "voice_status", For::Socket),
    ("voice", "voice_transcribe", For::Socket),
];

const VIEW_ONLY: &str = "this device is view-only";
const SOCKET_ONLY: &str = "only on the computer itself";
/// Said where a person reads it: they typed the command there.
pub const SESSION: &str = "not from inside Playdown: use its Settings, or a terminal outside of it";
const BAD: &str = "bad arguments";
const NOT_ON: &str = "remote access is not on";

/// There are no commands for it: it has settings, and a line in `remote_state`.
const TELEGRAM: &str = "telegram";

/// The groups that have something for a connection with these rights.
pub fn caps(groups: &[&'static str], rights: For) -> Vec<&'static str> {
    let may = |group: &str| match group {
        TELEGRAM => rights >= For::Socket,
        _ => COMMANDS
            .iter()
            .any(|(of, _, needs)| *of == group && rights >= *needs),
    };
    groups.iter().copied().filter(|group| may(group)).collect()
}

/// The groups that another engine says it has, as far as they are known here.
pub fn known(said: &Value) -> Vec<&'static str> {
    let said: Vec<&str> = said
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    let mut known: Vec<&str> = COMMANDS
        .iter()
        .map(|(of, ..)| *of)
        .filter(|of| said.contains(of))
        .collect();
    known.dedup();
    known
}

/// Whose CPU and memory: a session's, or without one the whole computer's.
pub type Series = Option<String>;

/// An event of K6, as it is sent.
#[derive(Debug, Clone)]
pub struct News {
    pub to: For,
    /// Only for who watches this one (`usage_watch`).
    pub usage: Option<Series>,
    pub line: String,
}

/// What a command comes to.
#[derive(Debug, PartialEq)]
pub enum Reply {
    /// Not one of these, or its group is not there: answered as ever.
    Unknown,
    /// The sessions answer it.
    PassOn,
    Is(Result<Value, String>),
    /// This, and then the engine ends.
    Last(Value),
}

/// Whether a message was for another computer of the group (`node`).
#[derive(Debug, PartialEq)]
pub enum Passed {
    /// No: it names none.
    Here,
    /// No: it named this computer, and the name was taken out.
    Named,
    /// Yes, and it is on its way there.
    On,
    /// Yes, and it cannot get there. This is what the client is told.
    No(String),
}

pub struct Api {
    mode: Mode,
    /// The groups that are there.
    groups: &'static [&'static str],
    /// This computer's ID.
    node: String,
    home: Home,
    lock: Arc<Mutex<Lock>>,
    started: u64,
    hub: Arc<Hub>,
    pub control: Arc<Control>,
    pub settings: Arc<Settings>,
    pub life: Life,
    group: Option<Arc<Group>>,
    /// Whether phones and browsers can reach this computer.
    network: Mutex<State>,
    telegram: Mutex<telegram::State>,
    /// A setting of `By::Socket` changed: who may come in, and how.
    access: watch::Sender<()>,
    ended: Notify,
    /// Who wants Playdown to be opened again after this.
    reopens: Mutex<Option<libc::pid_t>>,
    guests: AtomicUsize,
    guest_left: Notify,
    next: AtomicU64,
}

/// What an [`Api`] is made of.
pub struct Parts {
    pub mode: Mode,
    pub groups: &'static [&'static str],
    pub node: String,
    pub home: Home,
    pub lock: Arc<Mutex<Lock>>,
    pub hub: Arc<Hub>,
    pub control: Arc<Control>,
    pub settings: Arc<Settings>,
    pub life: Life,
    /// There when `groups` has `group` and `nodes`.
    pub group: Option<Arc<Group>>,
}

impl Api {
    pub fn new(parts: Parts) -> Arc<Api> {
        let api = Arc::new(Api {
            mode: parts.mode,
            groups: parts.groups,
            node: parts.node,
            home: parts.home,
            lock: parts.lock,
            started: now(),
            hub: parts.hub,
            control: parts.control,
            settings: parts.settings,
            life: parts.life,
            group: parts.group,
            network: Mutex::new(State::Off),
            telegram: Mutex::default(),
            access: watch::Sender::new(()),
            ended: Notify::new(),
            reopens: Mutex::default(),
            guests: AtomicUsize::new(0),
            guest_left: Notify::new(),
            next: AtomicU64::new(1),
        });
        // Everything about pairing and devices goes to whoever is on the socket.
        let (hub, group) = (api.hub.clone(), api.group.clone());
        api.control.send_to(move |line| {
            let line = for_computers(line, group.as_deref());
            hub.tell(For::Socket, json!({ "ev": "remote", "line": line }));
        });
        api
    }

    /// A connection that asked for more.
    pub fn guest(self: &Arc<Self>, rights: For, through: Through) -> Guest {
        self.guests.fetch_add(1, Ordering::Relaxed);
        Guest {
            api: self.clone(),
            conn: self.next.fetch_add(1, Ordering::Relaxed),
            rights,
            session: false,
            process: None,
            news: self.hub.news.subscribe(),
            watched: HashSet::new(),
            nodes: self
                .group
                .as_ref()
                .map(|group| Nodes::new(group.clone(), rights, through)),
        }
    }

    /// Whether anyone is connected who asked for more.
    #[cfg(feature = "demo")]
    pub fn has_guests(&self) -> bool {
        self.guests.load(Ordering::Relaxed) > 0
    }

    #[cfg(feature = "demo")]
    pub fn listen(&self) -> broadcast::Receiver<News> {
        self.hub.news.subscribe()
    }

    /// The demo is in pictures and recordings: it does not show where this
    /// computer really is.
    pub fn made_up_address(&self) -> Option<&'static str> {
        #[cfg(feature = "demo")]
        if self.mode == Mode::Demo {
            return Some(crate::pretend::IP);
        }
        None
    }

    pub fn groups(&self) -> &'static [&'static str] {
        self.groups
    }

    pub fn mode(&self) -> Mode {
        match self.mode {
            Mode::Demo => Mode::Demo,
            _ if self.life.stays() => Mode::Engine,
            _ => Mode::Default,
        }
    }

    /// Say in the lock file who we are.
    pub fn sign(&self) -> std::io::Result<()> {
        self.lock.lock().unwrap().write(&Running {
            pid: std::process::id(),
            version: version::VERSION.into(),
            build: version::build().into(),
            mode: self.mode().name().into(),
        })
    }

    /// Resolves when a client had the engine end.
    pub async fn ended(&self) {
        self.ended.notified().await;
    }

    pub fn end(&self) {
        self.ended.notify_one();
    }

    /// Whether Playdown is to be opened again after this engine, and the program
    /// that asked for it.
    pub fn reopens(&self) -> Option<libc::pid_t> {
        let asker = self.reopens.lock().unwrap().take();
        asker.filter(|_| self.mode != Mode::Demo)
    }

    /// The engine ends on purpose. Without this a client would take the broken
    /// connection for a crash. Waits a moment for everyone to have heard.
    pub async fn say_goodbye(&self) {
        self.hub
            .tell(For::All, json!({ "ev": "engine", "stops": true }));
        let all = async {
            while self.guests.load(Ordering::Relaxed) > 0 {
                self.guest_left.notified().await;
            }
        };
        let _ = tokio::time::timeout(Duration::from_millis(500), all).await;
    }

    /// Remote access came up, at these addresses, went down, or cannot come up.
    pub fn set_network(&self, state: State, at: Vec<(String, &'static str)>) {
        let there = matches!(state, State::Ready { .. });
        *self.network.lock().unwrap() = state;
        self.control.is_at(at);
        // The codes are of no use without a way in.
        if !there && self.control.pairing.status(now()).is_some() {
            self.control.close_pairing();
        }
        for line in [self.network_line(), self.control.urls()] {
            self.hub
                .tell(For::Socket, json!({ "ev": "remote", "line": line }));
        }
    }

    /// How it is with the bot.
    pub fn set_telegram(&self, state: telegram::State) {
        let line = state.line();
        let before = std::mem::replace(&mut *self.telegram.lock().unwrap(), state.clone());
        if before == state {
            return;
        }
        if let telegram::State::Error { error, .. } = state {
            crate::log::line(&format!("[telegram] {error}"));
        }
        self.hub
            .tell(For::Socket, json!({ "ev": "remote", "line": line }));
    }

    fn network_line(&self) -> Value {
        let mut line = self.network.lock().unwrap().to_json();
        line["event"] = json!("network");
        line
    }

    /// The sessions that would lose work: at it, or waiting for an answer.
    fn busy(&self) -> Vec<String> {
        let of = |s: &Value| {
            matches!(s["status"].as_str(), Some("working" | "blocked"))
                .then(|| s["id"].as_str().map(str::to_string))
                .flatten()
        };
        self.sessions().iter().filter_map(of).collect()
    }

    /// Not even one that nobody was told of yet.
    fn has_no_sessions(&self) -> bool {
        let hub = &self.hub;
        hub.terminals.is_empty() && hub.chats.is_empty() && self.sessions().is_empty()
    }

    fn sessions(&self) -> Vec<Value> {
        let last = self.hub.last_sessions.lock().unwrap().clone();
        last.and_then(|line| serde_json::from_str::<Value>(&line).ok())
            .and_then(|mut ev| ev["sessions"].as_array_mut().map(std::mem::take))
            .unwrap_or_default()
    }

    fn change(&self, key: &str, value: &Value) -> Result<(), String> {
        let comes_in = match key {
            "remoteAccess" => *value == true,
            "telegramToken" => *value != "",
            _ => false,
        };
        if let Some(name) = self.master().filter(|_| comes_in) {
            return Err(group::member_of(&name));
        }
        if let Some(value) = self.settings.set(key, value)? {
            self.hub.tell(
                For::Full,
                json!({ "ev": "settings", "key": key, "value": value }),
            );
        }
        Ok(())
    }

    /// The ID of this computer.
    pub fn node(&self) -> &str {
        &self.node
    }

    pub fn group(&self) -> Option<Arc<Group>> {
        self.group.clone()
    }

    /// The Master of this computer, when it is a Member: devices come in there.
    pub fn master(&self) -> Option<String> {
        self.group.as_ref().and_then(|group| group.master())
    }

    /// For whoever has to follow the settings of `By::Socket`.
    pub fn access(&self) -> watch::Receiver<()> {
        self.access.subscribe()
    }

    /// This computer became a Member: no device comes in here any more.
    pub fn close_to_devices(&self) {
        if let Err(why) = self.change("remoteAccess", &json!(false)) {
            crate::log::line(&format!("[group] {why}"));
        }
        self.access.send_replace(());
    }

    fn engine_mode(&self, args: &Value) -> Result<Value, String> {
        let given = |key: &str| match args.get(key) {
            None => Ok(None),
            Some(v) => v.as_bool().map(Some).ok_or(BAD.to_string()),
        };
        let (keep, login) = (given("keep")?, given("login")?);
        if keep.is_none() && login.is_none() {
            return Err(BAD.into());
        }
        if let Some(login) = login {
            if self.mode != Mode::Demo {
                launch::set_at_login(&self.home, login)?;
            }
            self.change("login", &json!(login))?;
        }
        if let Some(keep) = keep {
            self.change("keep", &json!(keep))?;
            self.life.keep(keep);
            self.sign()
                .map_err(|e| format!("cannot write the lock file: {e}"))?;
        }
        Ok(Value::Null)
    }

    /// `args` are those of the "Supervisor protocol"; what it is silent about,
    /// such as a device that is not there, is an error here.
    fn remote(&self, cmd: &str, args: &Value) -> Result<Value, String> {
        use control::Command;
        if cmd == "state" {
            let mut lines = vec![self.network_line(), self.control.urls()];
            let group = self.group.as_deref();
            lines.extend(
                self.control
                    .state()
                    .into_iter()
                    .map(|l| for_computers(l, group)),
            );
            if self.groups.contains(&TELEGRAM) {
                lines.push(self.telegram.lock().unwrap().line());
            }
            return Ok(json!({ "lines": lines }));
        }
        let mut line = args.as_object().cloned().unwrap_or_default();
        line.insert("cmd".into(), json!(cmd));
        let command = control::parse_json(&Value::from(line).to_string()).ok_or(BAD)?;
        let devices = &self.control.devices;
        let (done, why) = match command {
            Command::Pair(open) => {
                if let Some(name) = self.master().filter(|_| open) {
                    return Err(group::member_of(&name));
                }
                match &*self.network.lock().unwrap() {
                    State::Error { error, .. } if open => return Err(error.clone()),
                    State::Off | State::Starting if open => return Err(NOT_ON.into()),
                    _ => {}
                }
                self.control.run(Command::Pair(open));
                (true, "")
            }
            Command::Decide {
                pid,
                approve,
                access,
            } => (
                self.control.decide(pid, approve, access),
                "nobody is waiting for that answer",
            ),
            Command::Access { id, access } => (devices.set_access(&id, access), "no such device"),
            Command::Revoke(id) => (devices.revoke(&id).is_some(), "no such device"),
            Command::Rename { id, name } => (devices.rename(&id, &name), "no such device"),
            _ => (false, BAD),
        };
        done.then_some(Value::Null).ok_or(why.into())
    }
}

/// The code that `pairing` has for an app is good for a computer too. Its link
/// also says which Master is meant.
fn for_computers(mut line: Value, group: Option<&Group>) -> Value {
    if let (Some(group), Some("pairing"), true) =
        (group, line["event"].as_str(), line["open"] == true)
    {
        let link = line["app"]["link"].as_str().unwrap_or_default();
        let link = format!("{link}&f={}", group.fingerprint());
        line["computer"] = json!({ "code": line["app"]["code"], "link": link });
    }
    line
}

/// One connection that asked for more. Dropping it lets go of the engine.
pub struct Guest {
    api: Arc<Api>,
    conn: u64,
    rights: For,
    /// It runs inside one of the engine's own sessions.
    pub session: bool,
    /// The program at the other end, when it is on this computer.
    pub process: Option<libc::pid_t>,
    news: broadcast::Receiver<News>,
    /// Whose CPU and memory it is told of.
    watched: HashSet<Series>,
    /// The Members, when there can be any.
    nodes: Option<Nodes>,
}

impl Drop for Guest {
    fn drop(&mut self) {
        for of in &self.watched {
            self.api.hub.watched.end(of);
        }
        self.api.life.left(self.conn);
        self.api.guests.fetch_sub(1, Ordering::Relaxed);
        self.api.guest_left.notify_one();
    }
}

impl Guest {
    /// The `engine` part of `hello`.
    pub fn hello(&self) -> Value {
        json!({
            "version": version::VERSION,
            "build": version::build(),
            "api": VERSION,
            "node": self.api.node,
            "caps": caps(self.api.groups, self.rights),
        })
    }

    /// What was said before and still holds, for a client that has just come:
    /// from here on `news` tells of changes.
    pub fn stands(&self) -> Vec<String> {
        self.api.hub.stands(self.rights)
    }

    /// The next event for this connection. `None`: some went by unseen, and it
    /// has to start over. What Members have for it waits until it has read most
    /// of what is on its way to it (`out`).
    pub async fn news(&mut self, out: &Outbox) -> Option<Answer> {
        loop {
            tokio::select! {
                // In the order it happened: what this computer says of a change
                // comes before what follows from it (`Group::change`).
                biased;
                news = self.news.recv() => {
                    let news = news.ok()?;
                    let watched = |of| self.watched.contains(of);
                    if self.rights >= news.to && news.usage.as_ref().is_none_or(watched) {
                        return Some(news.line.into());
                    }
                }
                line = async {
                    out.little_waits().await;
                    of_members(&mut self.nodes).await
                } => return Some(line),
            }
        }
    }

    /// Hand a request to the computer that it names, if that is another one. The
    /// `text` of it goes as it is, with the `room` that it takes.
    pub async fn pass_on(
        &mut self,
        req: &mut Value,
        text: &mut Utf8Bytes,
        room: impl FnOnce() -> Room,
    ) -> Passed {
        let Some(node) = req.as_object_mut().and_then(|req| req.remove("node")) else {
            return Passed::Here;
        };
        let node = match node.as_str() {
            Some(node) if node == self.api.node => return Passed::Named,
            Some(node) => node,
            None => return Passed::No(nodes::refusal("", req, Why::Unknown)),
        };
        // A file would be here twice until it is on its way.
        let mut about = json!({});
        for name in ["op", "rid", "cmd", "id", "cid"] {
            about[name] = req[name].take();
        }
        *req = Value::Null;
        let text = std::mem::take(text);
        let passed = match &mut self.nodes {
            Some(nodes) => nodes.pass_on(node, &about, text, room()).await,
            None => Err(nodes::refusal(node, &about, Why::Unknown)),
        };
        passed.map_or_else(Passed::No, |()| Passed::On)
    }

    /// Is this the line that says that the engine ends?
    pub fn is_goodbye(line: &str) -> bool {
        line.starts_with("{\"ev\":\"engine\"")
    }

    pub fn ask(&mut self, cmd: &str, args: &Value) -> Reply {
        let api = &self.api;
        let known = COMMANDS.iter().find(|(_, name, _)| *name == cmd);
        let Some((group, _, needs)) = known.filter(|(group, ..)| api.groups.contains(group)) else {
            return Reply::Unknown;
        };
        if self.rights < *needs {
            let why = if self.session {
                SESSION
            } else if *needs == For::Socket {
                SOCKET_ONLY
            } else {
                VIEW_ONLY
            };
            return Reply::Is(Err(why.into()));
        }
        let no = |why: &str| Reply::Is(Err(why.into()));
        let done = Reply::Is(Ok(Value::Null));
        let force = args["force"] == true;
        if *group == "remote" {
            return Reply::Is(api.remote(&cmd["remote_".len()..], args));
        }
        if let ("group", Some(all)) = (*group, &api.group) {
            return Reply::Is(all.ask(&cmd["group_".len()..], args));
        }
        match cmd {
            // The texts themselves are cut by whoever makes the chat's rows.
            "client_limits" => match args["size"].as_str() {
                Some("short" | "long") => done,
                _ => no(BAD),
            },
            "nodes_watch" => match (args["on"].as_bool(), &mut self.nodes) {
                (Some(on), Some(nodes)) => {
                    nodes.watch(on);
                    done
                }
                _ => no(BAD),
            },
            "usage_watch" => {
                let of = match args.get("id") {
                    None => None,
                    Some(id) => match id.as_str() {
                        Some(id) if api.sessions().iter().any(|s| s["id"] == id) => Some(id.into()),
                        Some(_) => return no("no such session"),
                        None => return no(BAD),
                    },
                };
                match args["on"].as_bool() {
                    Some(true) => {
                        if !self.watched.contains(&of) {
                            api.hub.watched.begin(&of);
                            self.watched.insert(of);
                        }
                    }
                    Some(false) => {
                        if self.watched.remove(&of) {
                            api.hub.watched.end(&of);
                        }
                    }
                    None => return no(BAD),
                }
                done
            }
            "engine_hold" => {
                api.life.hold(self.conn);
                done
            }
            "engine_quit" => match api.life.quit(self.conn, force, || api.busy()) {
                Quit::NotHeld => no("this connection does not hold the engine"),
                Quit::Busy(ids) => Reply::Is(Ok(json!({ "busy": ids }))),
                Quit::GoesOn => Reply::Is(Ok(json!({ "stops": false }))),
                Quit::Ends => Reply::Last(json!({ "stops": true })),
            },
            // For a newer one, which nobody has to wait for.
            "engine_stop" if args["unused"] == true => {
                match !api.life.is_held() && api.has_no_sessions() {
                    true => Reply::Last(json!({ "stops": true })),
                    false => Reply::Is(Ok(json!({ "stops": false }))),
                }
            }
            "engine_stop" | "app_update_restart" => {
                let busy = if force { Vec::new() } else { api.busy() };
                if busy.is_empty() {
                    if cmd == "app_update_restart" {
                        let asker = self.process.unwrap_or(std::process::id() as libc::pid_t);
                        *api.reopens.lock().unwrap() = Some(asker);
                    }
                    Reply::Last(json!({ "stops": true }))
                } else {
                    Reply::Is(Ok(json!({ "busy": busy })))
                }
            }
            "engine_status" => Reply::Is(Ok(json!({
                "version": version::VERSION,
                "build": version::build(),
                "mode": api.mode().name(),
                "started": api.started,
                "memory": crate::memory::used(),
                "sessions": api.sessions().len(),
            }))),
            "engine_log" => {
                let lines = match args.get("lines") {
                    None => 100,
                    Some(n) => match n.as_u64() {
                        Some(n) => n.min(5_000) as usize,
                        None => return no(BAD),
                    },
                };
                let text = crate::log::last(&api.home.log(), lines);
                Reply::Is(
                    text.map(|text| json!({ "text": text }))
                        .map_err(|e| format!("cannot read the log: {e}")),
                )
            }
            "engine_mode" => Reply::Is(api.engine_mode(args)),
            "settings_get" => Reply::Is(Ok(api.settings.all())),
            "settings_set" => {
                let (Some(key), Some(value)) = (args["key"].as_str(), args.get("value")) else {
                    return no(BAD);
                };
                match settings::who_changes(key) {
                    None => return no("no such setting"),
                    Some(By::Mode) => return no("engine_mode changes this one"),
                    Some(By::Socket) if self.rights < For::Socket => return no(SOCKET_ONLY),
                    Some(_) => {}
                }
                let set = api.change(key, value);
                if set.is_ok() && settings::who_changes(key) == Some(By::Socket) {
                    api.access.send_replace(());
                }
                Reply::Is(set.map(|()| Value::Null))
            }
            _ => Reply::PassOn,
        }
    }
}

/// The next line of a Member, if there can be one.
async fn of_members(nodes: &mut Option<Nodes>) -> Answer {
    match nodes {
        Some(nodes) => nodes.next().await,
        None => std::future::pending().await,
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::outbox::outbox;
    use crate::remote::bridge;
    use crate::remote::devices::Devices;

    pub fn api(name: &str, groups: &'static [&'static str]) -> Arc<Api> {
        let dir = crate::home::of_a_test(&format!("api-{name}"));
        let devices = Devices::load(dir.join("devices.json"));
        let hub = bridge::without_sessions();
        Api::new(Parts {
            mode: Mode::Engine,
            groups,
            node: "0123456789abcdef".into(),
            home: Home::choose(Some(dir.clone()), None, false).unwrap(),
            lock: Arc::new(Mutex::new(
                Lock::take(&dir.join("engine.lock")).unwrap().unwrap(),
            )),
            hub: hub.clone(),
            control: Control::new(true, false, "t".into(), 0, devices, State::Off),
            settings: Arc::new(Settings::load(dir.join("settings.json"))),
            life: Life::new(false, false),
            group: groups.contains(&"group").then(|| {
                let key = format!("{:0<64}", "0123456789abcdef");
                Group::load(key, groups, dir.join("group.json"), hub).0
            }),
        })
    }

    fn come(api: &Arc<Api>, rights: For) -> Guest {
        let through = Through {
            page: false,
            view_only: rights == For::All,
            desktop: rights == For::Socket,
            by: "Phone".into(),
        };
        api.guest(rights, through)
    }

    const ALL: &[&str] = &[
        "agents", "awake", "chat", "detail", "engine", "files", "group", "hold", "limits", "lost",
        "nodes", "preview", "quota", "remote", "row", "settings", "setup", "terminal", "update",
        "usage", "voice",
    ];

    fn refused(why: &str) -> Reply {
        Reply::Is(Err(why.into()))
    }

    /// Who may come in, and whether the engine runs, is decided at the computer.
    async fn news(guest: &mut Guest) -> Option<String> {
        Some(guest.news(&outbox().0).await?.line)
    }

    #[tokio::test]
    async fn a_device_gets_nothing_that_belongs_to_the_computer() {
        let api = api("rights", ALL);
        for rights in [For::All, For::Full] {
            let mut guest = come(&api, rights);
            for (_, cmd, needs) in COMMANDS.iter().filter(|(.., needs)| *needs > rights) {
                let why = if *needs == For::Socket {
                    SOCKET_ONLY
                } else {
                    VIEW_ONLY
                };
                assert_eq!(guest.ask(cmd, &json!({ "force": true })), refused(why));
            }
        }
        let caps = |rights| come(&api, rights).hello()["caps"].clone();
        assert_eq!(
            caps(For::All),
            json!(["detail", "limits", "nodes", "row", "usage"])
        );
        let not_from_afar = ["group", "hold", "remote", "update", "voice"];
        let from_afar = ALL.iter().filter(|group| !not_from_afar.contains(group));
        assert_eq!(caps(For::Full), json!(from_afar.collect::<Vec<_>>()));
        assert_eq!(caps(For::Socket), json!(ALL));
    }

    #[tokio::test]
    async fn a_device_with_full_access_changes_no_setting_of_access() {
        let api = api("settings", ALL);
        let mut guest = come(&api, For::Full);
        for (key, value) in [
            ("remoteAccess", json!(true)),
            ("remoteHttps", json!(true)),
            ("telegramToken", json!("123:x")),
            ("telegramChat", json!("5")),
        ] {
            let args = json!({ "key": key, "value": value });
            assert_eq!(guest.ask("settings_set", &args), refused(SOCKET_ONLY));
            assert_eq!(
                come(&api, For::Socket).ask("settings_set", &args),
                Reply::Is(Ok(Value::Null))
            );
        }
        let args = json!({ "key": "agentCommand", "value": "claude --x" });
        assert_eq!(guest.ask("settings_set", &args), Reply::Is(Ok(Value::Null)));
    }

    /// Each hears what it may: a look-only phone nothing of settings, and no
    /// device who else wants to be let in.
    #[tokio::test]
    async fn an_event_goes_only_to_who_may_have_it() {
        let api = api("events", ALL);
        let (mut all, mut full, mut socket) = (
            come(&api, For::All),
            come(&api, For::Full),
            come(&api, For::Socket),
        );
        api.set_network(State::Off, Vec::new());
        api.change("agentCommand", &json!("x")).unwrap();
        api.hub
            .tell(For::All, json!({ "ev": "engine", "stops": true }));
        let ev = |line: Option<String>| {
            serde_json::from_str::<Value>(&line.unwrap()).unwrap()["ev"].clone()
        };
        assert_eq!(ev(news(&mut all).await), "engine");
        assert_eq!(ev(news(&mut full).await), "settings");
        assert_eq!(ev(news(&mut full).await), "engine");
        for want in ["remote", "remote", "settings", "engine"] {
            assert_eq!(ev(news(&mut socket).await), want);
        }
    }

    /// The graph of the whole computer, of one session, or none at all: each
    /// connection has what it asked for, also one that may only look.
    #[tokio::test]
    async fn a_sample_goes_only_to_who_watches_it() {
        let api = api("usage", ALL);
        *api.hub.last_sessions.lock().unwrap() =
            Some(json!({ "ev": "sessions", "sessions": [{ "id": "t1" }] }).to_string());
        let (mut none, mut whole, mut one) = (
            come(&api, For::Socket),
            come(&api, For::All),
            come(&api, For::All),
        );
        let done = Reply::Is(Ok(Value::Null));
        assert_eq!(whole.ask("usage_watch", &json!({ "on": true })), done);
        let t1 = |on: bool| json!({ "id": "t1", "on": on });
        assert_eq!(one.ask("usage_watch", &t1(true)), done);
        for (args, why) in [
            (json!({ "id": "gone", "on": true }), "no such session"),
            (json!({ "id": 1, "on": true }), BAD),
            (json!({ "id": "t1" }), BAD),
        ] {
            assert_eq!(one.ask("usage_watch", &args), refused(why));
        }
        let say = |usage: Option<Series>, line: &str| {
            let line = line.to_string();
            let _ = api.hub.news.send(News {
                to: For::All,
                usage,
                line,
            });
        };
        say(Some(None), "whole");
        say(Some(Some("t1".into())), "t1");
        say(None, "all");
        assert_eq!(news(&mut none).await.unwrap(), "all");
        for (guest, watched) in [(&mut whole, "whole"), (&mut one, "t1")] {
            assert_eq!(news(guest).await.unwrap(), watched);
            assert_eq!(news(guest).await.unwrap(), "all");
        }
        assert_eq!(one.ask("usage_watch", &t1(false)), done);
        say(Some(Some("t1".into())), "t1");
        say(None, "all");
        assert_eq!(news(&mut one).await.unwrap(), "all");
    }

    #[tokio::test]
    async fn a_group_that_is_not_there_is_as_unknown_as_any_word() {
        let api = api("groups", &["hold"]);
        let mut guest = come(&api, For::Socket);
        assert_eq!(guest.hello()["caps"], json!(["hold"]));
        for cmd in ["settings_get", "remote_state", "term_open", "make_coffee"] {
            assert_eq!(guest.ask(cmd, &json!({})), Reply::Unknown, "{cmd}");
        }
    }

    /// Without a network there is nothing to pair over, and a secret stays one.
    #[tokio::test]
    async fn what_cannot_be_done_is_said() {
        let api = api("said", ALL);
        let mut guest = come(&api, For::Socket);
        assert_eq!(
            guest.ask("remote_pair", &json!({ "open": true })),
            refused("remote access is not on")
        );
        for (cmd, args) in [
            ("remote_pair", json!({})),
            ("remote_decide", json!({ "approve": true, "cmd": "pair" })),
            ("remote_revoke", json!(null)),
            ("engine_log", json!({ "lines": -1 })),
            ("engine_mode", json!({ "keep": "yes" })),
            ("settings_set", json!({ "value": 1 })),
        ] {
            assert_eq!(guest.ask(cmd, &args), refused(BAD), "{cmd}");
        }
    }

    /// What is meant for another computer is never done on this one.
    #[tokio::test]
    async fn a_message_for_another_computer_is_not_for_this_one() {
        for groups in [ALL, &["terminal"]] {
            let api = api("node", groups);
            let mut guest = come(&api, For::Socket);
            let mut plain = json!({ "op": "attach", "id": "t1" });
            let mut pass = async |req: &mut Value| {
                let mut text = req.to_string().into();
                let passed = guest.pass_on(req, &mut text, || Room::Little).await;
                (passed, text.to_string())
            };
            assert_eq!(pass(&mut plain).await.0, Passed::Here);
            let mut named = json!({ "op": "attach", "id": "t1", "node": "0123456789abcdef" });
            assert_eq!(pass(&mut named).await.0, Passed::Named);
            assert_eq!(named, plain);
            for node in [json!("fedcba9876543210"), json!(7), json!(null)] {
                let mut other = json!({ "op": "rpc", "rid": 4, "cmd": "stat", "node": node });
                let (Passed::No(line), _) = pass(&mut other).await else {
                    panic!("{node} was taken for this computer");
                };
                let said: Value = serde_json::from_str(&line).unwrap();
                assert_eq!(said["rid"], 4);
                assert_eq!(
                    (&said["ok"], &said["why"]),
                    (&json!(false), &json!("unknown"))
                );
            }
        }
    }

    /// Devices come in at the Master. Its code is good for a computer too.
    #[tokio::test]
    async fn a_member_lets_no_device_in() {
        let api = api("member", ALL);
        let mut guest = come(&api, For::Socket);
        let group = api.group.clone().unwrap();
        let ready = State::Ready {
            url: "http://100.64.0.7:7424/".into(),
        };
        api.set_network(ready, vec![("100.64.0.7:7424".into(), "tailscale")]);
        let open = json!({ "open": true });
        assert_eq!(guest.ask("remote_pair", &open), Reply::Is(Ok(Value::Null)));
        let Reply::Is(Ok(state)) = guest.ask("remote_state", &json!({})) else {
            panic!("no state");
        };
        let lines = state["lines"].as_array().unwrap();
        let pairing = lines.iter().find(|l| l["event"] == "pairing").unwrap();
        assert_eq!(pairing["computer"]["code"], pairing["app"]["code"]);
        let link = pairing["computer"]["link"].as_str().unwrap();
        assert!(link.starts_with(pairing["app"]["link"].as_str().unwrap()));
        assert!(link.ends_with(&format!("&f={}", group.fingerprint())));
        assert!(!pairing["app"].to_string().contains(group.fingerprint()));

        let args = json!({ "link": format!("{link}&a=100.64.0.9%3A7424") });
        assert_eq!(guest.ask("group_join", &args), Reply::Is(Ok(Value::Null)));
        let to = group::Master {
            key: format!("{:0<64}", "fedcba9876543210"),
            name: "Mac mini".into(),
            addrs: vec!["100.64.0.9:7424".into()],
        };
        assert!(group.joined(1, to));
        let no = refused("this computer is a Member of Mac mini");
        assert_eq!(guest.ask("remote_pair", &open), no);
        let on = json!({ "key": "remoteAccess", "value": true });
        assert_eq!(guest.ask("settings_set", &on), no);
        assert_eq!(guest.ask("group_join", &args), no);
        let done = Reply::Is(Ok(Value::Null));
        assert_eq!(guest.ask("remote_pair", &json!({ "open": false })), done);
        assert_eq!(guest.ask("group_leave", &json!({})), done);
        assert_eq!(guest.ask("settings_set", &on), done);
    }
}
