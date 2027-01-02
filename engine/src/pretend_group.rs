//! The demo's group. Made up are the other computers, not what is said about
//! them (`group.rs`): a server that asks to join, and a Master to join.
//!
//! The server is a second engine inside this one, with sessions, files and
//! settings of its own. What Desktop does there goes the way it will go later:
//! through `nodes.rs`, with the rights it has there.

use crate::api::{Api, Parts};
use crate::demo::{Content, Demo};
use crate::engine::{state, Mode};
use crate::group::{About, Fetched, Group, Master, Online, Reach, Through, Wanted};
use crate::home::Home;
use crate::key::{node_of, Key};
use crate::life::Life;
use crate::lock::Lock;
use crate::log;
use crate::outbox::Turns;
use crate::remote::control::Control;
use crate::remote::devices::{now, write_private};
use crate::remote::web::{client, fetched, inside, AppState, Line, Who, ANSWER_WITHIN};
use crate::scenario::Scenario;
use crate::settings::Settings;
use axum::body::HttpBody;
use axum::http::header;
use rand::Rng;
use serde_json::{json, Value};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::{mpsc, oneshot};
use tokio::task::{JoinHandle, JoinSet};

const SERVER: &str = "Linux server";
/// What the server has of CONTRACT.md K6: nothing that belongs to a socket, and
/// no keep awake, which is for a Mac.
const SERVER_GROUPS: &[&str] = &[
    "agents", "chat", "detail", "engine", "files", "limits", "preview", "quota", "row", "settings",
    "setup", "terminal", "usage",
];

/// The Master there is to join: its name, ID and address.
const MASTER: (&str, &str, &str) = ("Mac mini", "00000000000000aa", "100.64.0.9:7424");

/// A fingerprint that goes with the made-up ID.
fn key_of_master() -> String {
    format!("{:0<64}", MASTER.1)
}

/// The fingerprint of the server.
fn key_of(server: &Home) -> Result<String, String> {
    let key = Key::of(server).map_err(|e| format!("cannot keep the server's key: {e}"))?;
    Ok(key.fingerprint)
}

/// How long the other computer and the person at it take.
const REACHED_AFTER: Duration = Duration::from_millis(500);
const ANSWERS_AFTER: Duration = Duration::from_millis(2500);

const REMOVED_AFTER: Duration = Duration::from_secs(3);

const LOOK_EVERY: Duration = Duration::from_millis(250);

/// The folder of an engine that plays this scenario, with the group in it.
pub fn set(home: &Home, scenario: Scenario) -> Result<Home, String> {
    let home = home.anew("scenario")?;
    let mut group = json!({});
    let mut settings = json!({});
    match scenario {
        Scenario::Group | Scenario::View => {
            let server = home.inside("server");
            server.create()?;
            let key = key_of(&server)?;
            let mut member =
                json!({ "key": key, "called": { "name": SERVER }, "joined": now(), "seen": now() });
            about().put_in(&mut member);
            group["members"] = json!([member]);
            settings["remoteAccess"] = json!(true);
        }
        Scenario::Member | Scenario::MasterOff | Scenario::Removed => {
            group["master"] = json!({
                "key": key_of_master(), "name": MASTER.0, "addrs": [MASTER.2], "joined": now(),
            });
        }
        _ => return Ok(home),
    }
    for (file, text) in [(home.group(), group), (home.settings(), settings)] {
        write_private(&file, &text.to_string())
            .map_err(|e| format!("cannot write {}: {e}", file.display()))?;
    }
    Ok(home)
}

/// The Master takes this computer out, once someone is there to see it.
async fn remove(api: Arc<Api>, group: Arc<Group>) {
    while !api.has_guests() {
        tokio::time::sleep(LOOK_EVERY).await;
    }
    tokio::time::sleep(REMOVED_AFTER).await;
    group.removed();
}

pub struct Others {
    /// The server's fingerprint.
    pub server: String,
    stop: oneshot::Sender<bool>,
    task: JoinHandle<()>,
}

impl Others {
    pub async fn start(
        api: Arc<Api>,
        group: Arc<Group>,
        wants: mpsc::UnboundedReceiver<Wanted>,
        home: &Home,
        scenario: Option<Scenario>,
    ) -> Result<Others, String> {
        let place = home.inside("server");
        place.create()?;
        let key = key_of(&place)?;
        let (stop, stopped) = oneshot::channel();
        let place = (home.clone(), key.clone());
        let run = run(api, group.clone(), wants, place, scenario, stopped);
        let others = Others {
            server: key,
            stop,
            task: tokio::spawn(run),
        };
        if matches!(scenario, Some(Scenario::Group | Scenario::View)) {
            // Whoever comes finds the Member there.
            let mut changed = group.watch();
            let there = async {
                let node = node_of(&others.server);
                while !group.is_online(&node) && changed.changed().await.is_ok() {}
            };
            let _ = tokio::time::timeout(Duration::from_secs(10), there).await;
        }
        Ok(others)
    }

    pub async fn stop(self, tidy: bool) {
        let _ = self.stop.send(tidy);
        let _ = self.task.await;
    }
}

async fn run(
    api: Arc<Api>,
    group: Arc<Group>,
    mut wants: mpsc::UnboundedReceiver<Wanted>,
    (home, key): (Home, String),
    scenario: Option<Scenario>,
    mut stopped: oneshot::Receiver<bool>,
) {
    let mut tasks = JoinSet::new();
    let mut look = tokio::time::interval(LOOK_EVERY);
    let mut changed = group.watch();
    changed.mark_changed();
    let mut server: Option<Server> = None;
    group.master_is(scenario != Some(Scenario::MasterOff));
    if scenario == Some(Scenario::Removed) {
        tasks.spawn(remove(api.clone(), group.clone()));
    }
    let tidy = loop {
        tokio::select! {
            tidy = &mut stopped => break tidy.unwrap_or(false),
            Some(wanted) = wants.recv() => {
                tasks.spawn(join(api.clone(), group.clone(), wanted));
            }
            Ok(()) = changed.changed() => {
                let is_member = !group.members().is_empty();
                match server.take() {
                    None if is_member => match Server::start(&home, &node_of(&key)).await {
                        Ok(mut there) => {
                            there.view = scenario == Some(Scenario::View);
                            group.connected(&there.node, there.online());
                            server = Some(there);
                        }
                        Err(why) => log::line(&format!("[demo] {SERVER} did not start: {why}")),
                    },
                    Some(there) if !is_member => there.demo.stop(true).await,
                    same => server = same,
                }
            }
            _ = look.tick() => {
                if let Some(line) = command(&home.dir().join("demo/group")) {
                    act(&line, &api, &group, &key, server.as_mut(), &mut tasks);
                }
            }
        }
        while tasks.try_join_next().is_some() {}
    };
    if let Some(server) = server {
        server.demo.stop(tidy).await;
    }
}

/// What someone wrote into this file, to have something happen.
fn command(file: &Path) -> Option<String> {
    let line = std::fs::read_to_string(file).ok()?;
    let line = line.trim();
    // Just made, and what it says is still to come.
    if line.is_empty() {
        return None;
    }
    let _ = std::fs::remove_file(file);
    Some(line.to_string())
}

fn act(
    line: &str,
    api: &Arc<Api>,
    group: &Arc<Group>,
    key: &str,
    server: Option<&mut Server>,
    tasks: &mut JoinSet<()>,
) {
    match (line, server) {
        ("ask", _) => {
            tasks.spawn(ask(api.control.clone(), group.clone(), key.into()));
        }
        ("offline", Some(server)) => group.lost(&server.node, None, false),
        ("update", Some(server)) => group.lost(&server.node, None, true),
        ("online", Some(server)) => {
            group.connected(&server.node, server.online());
        }
        ("view on" | "view off", Some(server)) => {
            server.view = line == "view on";
            group.connected(&server.node, server.online());
        }
        ("master offline" | "master online", _) => group.master_is(line == "master online"),
        ("removed", _) => group.removed(),
        _ => log::line(&format!("[demo] nothing to do for \"{line}\"")),
    }
}

/// Whether it is the server that uses the next code, and not a phone: once
/// there is a phone, and while the server is no Member.
pub fn is_next(control: &Control, group: &Group) -> bool {
    !control.devices.snapshot().is_empty() && group.members().is_empty()
}

/// The server asks to join, with the code of the window that is open.
pub async fn ask(control: Arc<Control>, group: Arc<Group>, key: String) {
    let Some(open) = control.pairing.status(now()) else {
        return log::line(&format!("[demo] {SERVER} has no code to join with"));
    };
    let Ok((req, answer)) = group.asks(&key, SERVER, "linux", &digits()) else {
        return;
    };
    let closed = async {
        while !control.pairing.is_over(open.serial) {
            tokio::time::sleep(LOOK_EVERY).await;
        }
    };
    let end = tokio::select! {
        answer = answer => if answer == Ok(true) { "approved" } else { "denied" },
        () = closed => "cancelled",
        () = tokio::time::sleep(ANSWER_WITHIN) => "timeout",
    };
    group.finish(req, end);
    if end == "approved" {
        group.add(&key, SERVER, about());
    }
}

/// How joining goes with the made-up Master. The code says how it ends.
async fn join(api: Arc<Api>, group: Arc<Group>, wanted: Wanted) {
    let serial = wanted.serial;
    let how = &wanted.code[..4];
    tokio::time::sleep(REACHED_AFTER).await;
    match how {
        "AWAY" => return group.join_failed(serial, "unreachable"),
        "CODE" => return group.join_failed(serial, "code"),
        "KEYS" => return group.join_failed(serial, "fingerprint"),
        _ => group.waits(serial, MASTER.0, &digits()),
    }
    tokio::time::sleep(ANSWERS_AFTER).await;
    match how {
        "DENY" => group.join_failed(serial, "denied"),
        "LATE" => group.join_failed(serial, "timeout"),
        "FULL" => group.join_failed(serial, "full"),
        _ => {
            let to = Master {
                name: MASTER.0.into(),
                key: key_of_master(),
                addrs: vec![wanted.addrs[0].clone()],
            };
            if group.joined(serial, to) {
                api.close_to_devices();
            }
        }
    }
}

fn digits() -> String {
    format!("{:06}", rand::thread_rng().gen_range(0..1_000_000u32))
}

fn about() -> About {
    About {
        platform: "linux".into(),
        version: env!("CARGO_PKG_VERSION").into(),
        cores: 8,
        ram: 32 << 30,
    }
}

struct Server {
    demo: Demo,
    node: String,
    state: AppState,
    view: bool,
}

impl Server {
    async fn start(home: &Home, node: &str) -> Result<Server, String> {
        let place = home.inside("server");
        let demo = Demo::start(Content {
            dir: place.dir().join("demo"),
            sock: home.dir().join("server.sock"),
            script: place.dir().join("demo.py"),
            env: &[("FAKE_ONE_WINDOW", "1"), ("FAKE_PROJECT", "billing-api")],
        })
        .await?;
        let lock = Lock::take(&place.lock())
            .map_err(|e| e.to_string())?
            .ok_or("its folder is in use")?;
        let (mut state, _) = state(&place, &demo.hub, Some(demo.dir.display().to_string()));
        state.api = Some(Api::new(Parts {
            mode: Mode::Demo,
            groups: SERVER_GROUPS,
            node: node.into(),
            home: place.clone(),
            lock: Arc::new(Mutex::new(lock)),
            hub: demo.hub.clone(),
            control: state.control(),
            settings: Arc::new(Settings::load(place.settings())),
            life: Life::new(false, false),
            group: None,
        }));
        Ok(Server {
            demo,
            node: node.into(),
            state,
            view: false,
        })
    }

    fn online(&self) -> Online {
        Online {
            about: about(),
            called: None,
            home: Some(self.demo.dir.display().to_string()),
            groups: SERVER_GROUPS.to_vec(),
            view: self.view,
            latency_ms: 18,
            to: Arc::new(Inside {
                state: self.state.clone(),
                view: self.view,
            }),
        }
    }
}

/// The server is in this very process.
struct Inside {
    state: AppState,
    view: bool,
}

impl Inside {
    fn through(&self, through: Through) -> Through {
        Through {
            view_only: through.view_only || self.view,
            ..through
        }
    }
}

impl Reach for Inside {
    fn open(&self, through: Through, _files: bool, _: Turns) -> Line {
        let (ours, its) = inside();
        let who = Who::Through(self.through(through));
        tokio::spawn(client(its, self.state.clone(), who, "", true, true));
        ours
    }

    fn fetch(&self, through: Through, what: Value) -> Fetched {
        let (state, through) = (self.state.clone(), self.through(through));
        Box::pin(async move {
            let mut res = fetched(&state, &through, &what).await;
            // As over a line (`link/fetch.rs`): it says how much comes.
            if let Some(length) = res.body().size_hint().exact() {
                res.headers_mut()
                    .insert(header::CONTENT_LENGTH, length.into());
            }
            Some(res)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_counts_once_it_is_written() {
        let file = crate::home::of_a_test("pretend-group").join("group");
        std::fs::write(&file, "").unwrap();
        assert_eq!(command(&file), None);
        assert!(file.exists());
        std::fs::write(&file, "offline\n").unwrap();
        assert_eq!(command(&file).as_deref(), Some("offline"));
        assert!(!file.exists());
    }
}
