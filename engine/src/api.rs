//! What is new for a client that connects with `engine=1` (CONTRACT.md, K6):
//! the `engine` part of `hello`, the commands and events of each group, and who
//! may use them. Any other client never sees a trace of it (K1).
//!
//! Every connection, on the engine's socket or from a phone, runs through
//! `remote::web::client`. One that asked for more has a [`Guest`] there.

use crate::engine::Mode;
use crate::life::{Life, Quit};
use crate::lock::{Lock, Running};
use crate::remote::bridge::Hub;
use crate::remote::control::{self, Control};
use crate::remote::https::State;
use crate::settings::{self, By, Settings};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::{broadcast, Notify};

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
    ("engine", "engine_status", For::Full),
    ("engine", "engine_log", For::Socket),
    ("engine", "engine_mode", For::Socket),
    ("engine", "engine_stop", For::Socket),
    ("hold", "engine_hold", For::Socket),
    ("hold", "engine_quit", For::Socket),
    ("limits", "client_limits", For::All),
    ("remote", "remote_access", For::Socket),
    ("remote", "remote_decide", For::Socket),
    ("remote", "remote_pair", For::Socket),
    ("remote", "remote_rename", For::Socket),
    ("remote", "remote_revoke", For::Socket),
    ("remote", "remote_state", For::Socket),
    ("settings", "settings_get", For::Full),
    ("settings", "settings_set", For::Full),
    ("terminal", "session_move", For::Full),
    ("terminal", "term_open", For::Full),
    ("terminal", "workspace_close", For::Full),
];

const VIEW_ONLY: &str = "this device is view-only";
const SOCKET_ONLY: &str = "only on the computer itself";
const BAD: &str = "bad arguments";

/// An event of K6, as it is sent.
#[derive(Debug, Clone)]
pub struct News {
    pub to: For,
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

pub struct Api {
    mode: Mode,
    /// The groups that are there.
    groups: &'static [&'static str],
    /// This computer's ID.
    node: String,
    log: PathBuf,
    lock: Arc<Mutex<Lock>>,
    started: u64,
    hub: Arc<Hub>,
    pub control: Arc<Control>,
    pub settings: Settings,
    pub life: Life,
    /// Whether phones and browsers can reach this computer.
    network: Mutex<State>,
    /// A setting of `By::Socket` changed: who may come in, and how.
    pub access_changed: Notify,
    ended: Notify,
    guests: AtomicUsize,
    guest_left: Notify,
    next: AtomicU64,
}

/// What an [`Api`] is made of.
pub struct Parts {
    pub mode: Mode,
    pub groups: &'static [&'static str],
    pub node: String,
    pub log: PathBuf,
    pub lock: Arc<Mutex<Lock>>,
    pub hub: Arc<Hub>,
    pub control: Arc<Control>,
    pub settings: Settings,
    pub life: Life,
}

impl Api {
    pub fn new(parts: Parts) -> Arc<Api> {
        let api = Arc::new(Api {
            mode: parts.mode,
            groups: parts.groups,
            node: parts.node,
            log: parts.log,
            lock: parts.lock,
            started: crate::remote::devices::now(),
            hub: parts.hub,
            control: parts.control,
            settings: parts.settings,
            life: parts.life,
            network: Mutex::new(State::Off),
            access_changed: Notify::new(),
            ended: Notify::new(),
            guests: AtomicUsize::new(0),
            guest_left: Notify::new(),
            next: AtomicU64::new(1),
        });
        // Everything about pairing and devices goes to whoever is on the socket.
        let hub = api.hub.clone();
        api.control
            .send_to(move |line| hub.tell(For::Socket, json!({ "ev": "remote", "line": line })));
        api
    }

    /// A connection that asked for more.
    pub fn guest(self: &Arc<Self>, rights: For) -> Guest {
        self.guests.fetch_add(1, Ordering::Relaxed);
        Guest {
            api: self.clone(),
            conn: self.next.fetch_add(1, Ordering::Relaxed),
            rights,
            news: self.hub.news.subscribe(),
        }
    }

    #[cfg(feature = "demo")]
    pub fn listen(&self) -> broadcast::Receiver<News> {
        self.hub.news.subscribe()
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
            version: env!("CARGO_PKG_VERSION").into(),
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

    /// Remote access came up, went down, or cannot come up.
    #[cfg_attr(not(feature = "demo"), allow(dead_code))]
    pub fn set_network(&self, state: State) {
        *self.network.lock().unwrap() = state;
        for line in [self.network_line(), self.control.urls()] {
            self.hub
                .tell(For::Socket, json!({ "ev": "remote", "line": line }));
        }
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

    fn sessions(&self) -> Vec<Value> {
        let last = self.hub.last_sessions.lock().unwrap().clone();
        last.and_then(|line| serde_json::from_str::<Value>(&line).ok())
            .and_then(|mut ev| ev["sessions"].as_array_mut().map(std::mem::take))
            .unwrap_or_default()
    }

    fn change(&self, key: &str, value: &Value) -> Result<(), String> {
        if let Some(value) = self.settings.set(key, value)? {
            self.hub.tell(
                For::Full,
                json!({ "ev": "settings", "key": key, "value": value }),
            );
        }
        Ok(())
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
        if login == Some(true) && self.mode != Mode::Demo {
            return Err("start at login is not there yet".into());
        }
        if let Some(login) = login {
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
            lines.extend(self.control.state());
            return Ok(json!({ "lines": lines }));
        }
        let mut line = args.as_object().cloned().unwrap_or_default();
        line.insert("cmd".into(), json!(cmd));
        let command = control::parse_json(&Value::from(line).to_string()).ok_or(BAD)?;
        let devices = &self.control.devices;
        let (done, why) = match command {
            Command::Pair(open) => {
                let there = matches!(*self.network.lock().unwrap(), State::Ready { .. });
                if there || !open {
                    self.control.run(Command::Pair(open));
                }
                (there || !open, "remote access is not on")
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

/// One connection that asked for more. Dropping it lets go of the engine.
pub struct Guest {
    api: Arc<Api>,
    conn: u64,
    rights: For,
    news: broadcast::Receiver<News>,
}

impl Drop for Guest {
    fn drop(&mut self) {
        self.api.life.left(self.conn);
        self.api.guests.fetch_sub(1, Ordering::Relaxed);
        self.api.guest_left.notify_one();
    }
}

impl Guest {
    /// The `engine` part of `hello`.
    pub fn hello(&self) -> Value {
        let may = |group: &str| {
            COMMANDS
                .iter()
                .any(|(of, _, needs)| *of == group && self.rights >= *needs)
        };
        let caps: Vec<&str> = self
            .api
            .groups
            .iter()
            .copied()
            .filter(|group| may(group))
            .collect();
        json!({
            "version": env!("CARGO_PKG_VERSION"),
            "api": VERSION,
            "node": self.api.node,
            "caps": caps,
        })
    }

    /// The terminals that a device holds right now, for a client that has just
    /// come: from here on `news` tells of changes.
    pub fn held(&self) -> Vec<String> {
        if self.rights >= For::Full {
            self.api
                .hub
                .held
                .lock()
                .unwrap()
                .values()
                .cloned()
                .collect()
        } else {
            Vec::new()
        }
    }

    /// The next event for this connection. `None`: some went by unseen, and it
    /// has to start over.
    pub async fn news(&mut self) -> Option<String> {
        loop {
            let news = self.news.recv().await.ok()?;
            if self.rights >= news.to {
                return Some(news.line);
            }
        }
    }

    /// Is this the line that says that the engine ends?
    pub fn is_goodbye(line: &str) -> bool {
        line.starts_with("{\"ev\":\"engine\"")
    }

    pub fn ask(&self, cmd: &str, args: &Value) -> Reply {
        let api = &self.api;
        let known = COMMANDS.iter().find(|(_, name, _)| *name == cmd);
        let Some((group, _, needs)) = known.filter(|(group, ..)| api.groups.contains(group)) else {
            return Reply::Unknown;
        };
        if self.rights < *needs {
            let why = if *needs == For::Socket {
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
        match cmd {
            // The texts themselves are cut by whoever makes the chat's rows.
            "client_limits" => match args["size"].as_str() {
                Some("short" | "long") => done,
                _ => no(BAD),
            },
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
            "engine_stop" => {
                let busy = if force { Vec::new() } else { api.busy() };
                if busy.is_empty() {
                    Reply::Last(json!({ "stops": true }))
                } else {
                    Reply::Is(Ok(json!({ "busy": busy })))
                }
            }
            "engine_status" => Reply::Is(Ok(json!({
                "version": env!("CARGO_PKG_VERSION"),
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
                let text = crate::log::last(&api.log, lines);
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
                    api.access_changed.notify_one();
                }
                Reply::Is(set.map(|()| Value::Null))
            }
            _ => Reply::PassOn,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::remote::bridge;
    use crate::remote::devices::Devices;

    fn api(name: &str, groups: &'static [&'static str]) -> Arc<Api> {
        let dir = std::env::temp_dir().join(format!("pde-api-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir(&dir).unwrap();
        let devices = Devices::load(dir.join("devices.json"));
        Api::new(Parts {
            mode: Mode::Engine,
            groups,
            node: "0123456789abcdef".into(),
            log: dir.join("engine.log"),
            lock: Arc::new(Mutex::new(
                Lock::take(&dir.join("engine.lock")).unwrap().unwrap(),
            )),
            hub: bridge::without_sessions(),
            control: Control::new(true, false, "t".into(), 0, devices, State::Off),
            settings: Settings::load(dir.join("settings.json")),
            life: Life::new(false, false),
        })
    }

    const ALL: &[&str] = &["engine", "hold", "limits", "remote", "settings", "terminal"];

    fn refused(why: &str) -> Reply {
        Reply::Is(Err(why.into()))
    }

    /// Who may come in, and whether the engine runs, is decided at the computer.
    #[tokio::test]
    async fn a_device_gets_nothing_that_belongs_to_the_computer() {
        let api = api("rights", ALL);
        for rights in [For::All, For::Full] {
            let guest = api.guest(rights);
            for (_, cmd, needs) in COMMANDS.iter().filter(|(.., needs)| *needs > rights) {
                let why = if *needs == For::Socket {
                    SOCKET_ONLY
                } else {
                    VIEW_ONLY
                };
                assert_eq!(guest.ask(cmd, &json!({ "force": true })), refused(why));
            }
        }
        let caps = |rights| api.guest(rights).hello()["caps"].clone();
        assert_eq!(caps(For::All), json!(["limits"]));
        assert_eq!(
            caps(For::Full),
            json!(["engine", "limits", "settings", "terminal"])
        );
        assert_eq!(caps(For::Socket), json!(ALL));
    }

    #[tokio::test]
    async fn a_device_with_full_access_changes_no_setting_of_access() {
        let api = api("settings", ALL);
        let guest = api.guest(For::Full);
        for (key, value) in [
            ("remoteAccess", json!(true)),
            ("remoteHttps", json!(true)),
            ("telegramToken", json!("123:x")),
            ("telegramChat", json!("5")),
        ] {
            let args = json!({ "key": key, "value": value });
            assert_eq!(guest.ask("settings_set", &args), refused(SOCKET_ONLY));
            assert_eq!(
                api.guest(For::Socket).ask("settings_set", &args),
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
            api.guest(For::All),
            api.guest(For::Full),
            api.guest(For::Socket),
        );
        api.set_network(State::Off);
        api.change("agentCommand", &json!("x")).unwrap();
        api.hub
            .tell(For::All, json!({ "ev": "engine", "stops": true }));
        let ev = |line: Option<String>| {
            serde_json::from_str::<Value>(&line.unwrap()).unwrap()["ev"].clone()
        };
        assert_eq!(ev(all.news().await), "engine");
        assert_eq!(ev(full.news().await), "settings");
        assert_eq!(ev(full.news().await), "engine");
        for want in ["remote", "remote", "settings", "engine"] {
            assert_eq!(ev(socket.news().await), want);
        }
    }

    #[tokio::test]
    async fn a_group_that_is_not_there_is_as_unknown_as_any_word() {
        let api = api("groups", &["hold"]);
        let guest = api.guest(For::Socket);
        assert_eq!(guest.hello()["caps"], json!(["hold"]));
        for cmd in ["settings_get", "remote_state", "term_open", "make_coffee"] {
            assert_eq!(guest.ask(cmd, &json!({})), Reply::Unknown, "{cmd}");
        }
    }

    /// Without a network there is nothing to pair over, and a secret stays one.
    #[tokio::test]
    async fn what_cannot_be_done_is_said() {
        let api = api("said", ALL);
        let guest = api.guest(For::Socket);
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
        assert_eq!(
            guest.ask("engine_mode", &json!({ "login": true })),
            refused("start at login is not there yet")
        );
    }
}
