//! The group of computers (CONTRACT.md, K6.3 and K6.5): what this one is in it,
//! the others, who asks to join, and how joining goes. A Master opens its
//! Members for its clients; a Member knows its Master's name and address, and
//! nothing else of the group.
//!
//! The connections between computers are not here. Whoever makes them (`link`, or
//! the demo) says what came of it: `asks`, `connected`, `lost`, `joined` ...

use crate::api::For;
use crate::key::node_of;
use crate::outbox::Turns;
use crate::remote::bridge::Hub;
use crate::remote::devices::{clean_name, clean_platform, now, write_private};
use crate::remote::pairing::plain;
use crate::remote::web::Line;
use crate::term::now_ms;
use axum::response::Response;
use serde_json::{json, Value};
use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use tokio::sync::{mpsc, oneshot, watch};

/// Members a Master can have.
pub const MOST: usize = 8;
/// Addresses that are kept of a Master.
const ADDRS: usize = 8;

const BAD: &str = "bad arguments";
const NOBODY: &str = "nobody is waiting for that answer";
const NOT_THERE: &str = "no such computer";
const IN_NO_GROUP: &str = "this computer is in no group";

/// What a computer says about itself.
#[derive(Debug, Clone, PartialEq)]
pub struct About {
    /// `macos` or `linux`.
    pub platform: String,
    pub version: String,
    pub cores: u64,
    /// Bytes.
    pub ram: u64,
}

impl About {
    pub fn this_computer() -> About {
        About {
            platform: std::env::consts::OS.into(),
            version: env!("CARGO_PKG_VERSION").into(),
            cores: std::thread::available_parallelism().map_or(1, usize::from) as u64,
            ram: crate::memory::installed(),
        }
    }

    pub fn put_in(&self, row: &mut Value) {
        row["platform"] = json!(self.platform);
        row["version"] = json!(self.version);
        row["cores"] = json!(self.cores);
        row["ram"] = json!(self.ram);
    }

    pub fn read(row: &Value) -> About {
        let text = |key: &str| {
            let text = row[key].as_str().unwrap_or_default();
            text.chars().filter(|c| !c.is_control()).take(40).collect()
        };
        About {
            platform: text("platform"),
            version: text("version"),
            cores: row["cores"].as_u64().unwrap_or_default(),
            ram: row["ram"].as_u64().unwrap_or_default(),
        }
    }
}

/// What a computer is called. The computer itself and its Master may both change
/// it, also while the other one is off: the later name counts, on both of them.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Called {
    pub name: String,
    /// When a person said so, in Unix milliseconds. 0: it is what its system calls
    /// it, or did.
    pub at: u64,
}

impl Called {
    pub fn read(said: &Value) -> Option<Called> {
        let name = said["name"]
            .as_str()
            .filter(|name| !name.trim().is_empty())?;
        Some(Called {
            name: clean_name(name),
            at: said["at"].as_u64().unwrap_or_default(),
        })
    }

    pub fn say(&self) -> Value {
        json!({ "name": self.name, "at": self.at })
    }

    /// A new name now. It is later than the one before it whatever the clocks of the
    /// two computers say.
    fn change(&mut self, name: &str) {
        self.name = clean_name(name);
        self.at = now_ms().max(self.at.saturating_add(1));
    }

    fn is_later_than(&self, other: &Called) -> bool {
        (self.at, &self.name) > (other.at, &other.name)
    }
}

/// Whoever on the Master a Member is opened for. It is never more than full
/// access: what belongs to the socket of a computer stays there.
#[derive(Debug, Clone, PartialEq)]
pub struct Through {
    /// The browser page.
    pub page: bool,
    pub view_only: bool,
    /// Playdown Desktop on the Master, or a program there.
    pub desktop: bool,
    /// The name of the device, or of the Master for one of its own programs.
    pub by: String,
}

/// A way into a computer that is online.
#[derive(Clone)]
pub struct Way {
    /// Another number for every time that it came online.
    pub serial: u64,
    pub to: Arc<dyn Reach>,
}

pub trait Reach: Send + Sync {
    /// A connection to it, as its own clients have one. One for `files` is for
    /// those commands only: what is large on it is in nobody's way. On the others
    /// that waits for its turn among all that this client has.
    fn open(&self, through: Through, files: bool, turns: Turns) -> Line;

    /// What it answers to a `GET /file` or `GET /files` (`web::fetched`). `None`:
    /// it does not answer.
    fn fetch(&self, through: Through, what: Value) -> Fetched;
}

pub type Fetched = Pin<Box<dyn Future<Output = Option<Response>> + Send>>;

/// What a Member says when it comes online.
pub struct Online {
    pub about: About,
    /// What it calls itself.
    pub called: Option<Called>,
    pub home: Option<String>,
    pub groups: Vec<&'static str>,
    /// It lets its Master only look.
    pub view: bool,
    pub latency_ms: u64,
    pub to: Arc<dyn Reach>,
}

/// Why a computer cannot be reached.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Why {
    Offline,
    Update,
    Unknown,
}

impl Why {
    pub fn word(self) -> &'static str {
        match self {
            Why::Offline => "offline",
            Why::Update => "update",
            Why::Unknown => "unknown",
        }
    }

    pub fn text(self) -> &'static str {
        match self {
            Why::Offline => "that computer is offline",
            Why::Update => "Playdown on that computer has to be updated",
            Why::Unknown => NOT_THERE,
        }
    }
}

struct Member {
    /// The fingerprint of its key.
    key: String,
    node: String,
    called: Called,
    /// Unix seconds.
    joined: u64,
    seen: u64,
    about: About,
    view: bool,
    /// Its Playdown is too old for this one.
    old: bool,
    there: Option<There>,
}

struct There {
    way: Way,
    home: Option<String>,
    groups: Vec<&'static str>,
    latency_ms: u64,
}

impl Member {
    /// It says what it is called. `true`: that is new.
    fn is_called(&mut self, called: Option<Called>) -> bool {
        let known = &self.called;
        // What its system calls it now is told by itself alone.
        let system = |called: &Called| (called.at, known.at) == (0, 0) && called != known;
        let new = called.filter(|called| called.is_later_than(known) || system(called));
        let is_new = new.is_some();
        if let Some(new) = new {
            self.called = new;
        }
        is_new
    }

    fn status(&self) -> &'static str {
        match (&self.there, self.old) {
            (Some(_), _) => "online",
            (None, true) => Why::Update.word(),
            (None, false) => Why::Offline.word(),
        }
    }

    fn row(&self) -> Value {
        let there = self.there.as_ref();
        let mut row = json!({
            "node": self.node,
            "name": self.called.name,
            "self": false,
            "master": false,
            "status": self.status(),
            "last_seen": there.is_none().then_some(self.seen),
            "latency_ms": there.map(|there| there.latency_ms),
            "caps": there.map_or(Vec::new(), |there| crate::api::caps(&there.groups, most(self.view))),
            "access": access(self.view),
            "joined": self.joined,
        });
        self.about.put_in(&mut row);
        row
    }
}

/// What anyone may do on a Member.
fn most(view: bool) -> For {
    if view {
        For::All
    } else {
        For::Full
    }
}

fn access(view: bool) -> &'static str {
    if view {
        "view"
    } else {
        "full"
    }
}

/// The computer this one belongs to.
#[derive(Debug, Clone, PartialEq)]
pub struct Master {
    /// The fingerprint of its key.
    pub key: String,
    pub name: String,
    /// `host:port`, the one that worked last first.
    pub addrs: Vec<String>,
}

impl Master {
    /// It was reached at `addr`, and says its `name`, and its `addrs` of today.
    pub fn learn(&mut self, addr: &str, said: &Value) {
        if let Some(name) = said["name"].as_str().filter(|name| !name.is_empty()) {
            self.name = clean_name(name);
        }
        let now = said["addrs"].as_array().into_iter().flatten();
        let mut now: Vec<&str> = now.filter_map(Value::as_str).collect();
        if now.is_empty() {
            now = self.addrs.iter().map(String::as_str).collect();
        }
        let mut addrs = vec![addr.to_string()];
        for other in now {
            if is_address(other) && !addrs.iter().any(|known| known == other) {
                addrs.push(other.into());
            }
        }
        addrs.truncate(ADDRS);
        self.addrs = addrs;
    }
}

struct Belongs {
    to: Master,
    joined: u64,
    /// This computer lets it only look.
    view: bool,
    online: bool,
}

/// A computer that asks to join.
struct Request {
    req: u64,
    shown: Value,
    /// Taken when the answer is given.
    answer: Option<oneshot::Sender<bool>>,
}

/// Which Master to join, and with what code.
#[derive(Debug, Clone, PartialEq)]
pub struct Wanted {
    /// Tells this attempt from an earlier one.
    pub serial: u64,
    /// `host:port`, in the order to try them.
    pub addrs: Vec<String>,
    pub code: String,
    /// The fingerprint the Master has to have, when the link said so.
    pub fingerprint: Option<String>,
}

#[derive(Default)]
struct Inner {
    /// What a person calls this computer. `None`: as its system does.
    called: Option<Called>,
    members: Vec<Member>,
    belongs: Option<Belongs>,
    request: Option<Request>,
    /// The attempt to join that is on its way, and how far it is.
    joining: Option<(u64, Value)>,
    serial: u64,
}

impl Inner {
    fn next(&mut self) -> u64 {
        self.serial += 1;
        self.serial
    }

    fn role(&self) -> &'static str {
        match (&self.belongs, self.members.is_empty()) {
            (Some(_), _) => "member",
            (None, false) => "master",
            (None, true) => "standalone",
        }
    }

    fn member(&mut self, node: &str) -> Option<&mut Member> {
        self.members.iter_mut().find(|member| member.node == node)
    }
}

pub struct Group {
    /// The fingerprint of this computer's key.
    key: String,
    node: String,
    about: About,
    /// The groups of commands that this computer has.
    groups: &'static [&'static str],
    path: PathBuf,
    hub: Arc<Hub>,
    inner: Mutex<Inner>,
    /// Goes up with every change, for the connections that watch (`nodes.rs`).
    changed: watch::Sender<u64>,
    wanted: mpsc::UnboundedSender<Wanted>,
}

impl Group {
    /// Attempts to join come out of the receiver, for whoever makes the
    /// connections.
    pub fn load(
        key: String,
        groups: &'static [&'static str],
        path: PathBuf,
        hub: Arc<Hub>,
    ) -> (Arc<Group>, mpsc::UnboundedReceiver<Wanted>) {
        let (wanted, wants) = mpsc::unbounded_channel();
        let kept = std::fs::read(&path)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
            .unwrap_or_default();
        let inner = read(&kept);
        if let Some(called) = &inner.called {
            devices_see(&called.name);
        }
        let group = Group {
            node: node_of(&key),
            key,
            about: About::this_computer(),
            groups,
            path,
            hub,
            inner: Mutex::new(inner),
            changed: watch::channel(0).0,
            wanted,
        };
        (Arc::new(group), wants)
    }

    /// Something is different now: keep it, and tell everyone.
    fn change(&self, inner: &Inner) -> Result<(), String> {
        self.tell(json!({ "state": self.state_of(inner) }));
        self.changed.send_modify(|n| *n += 1);
        write_private(&self.path, &format!("{:#}\n", kept(inner)))
            .map_err(|e| format!("could not write {}: {e}", self.path.display()))
    }

    /// As [`Group::change`], for what nobody here asked for.
    fn changed_by_itself(&self, inner: &Inner) {
        if let Err(why) = self.change(inner) {
            crate::log::line(&format!("[group] {why}"));
        }
    }

    fn tell(&self, what: Value) {
        let mut event = what;
        event["ev"] = json!("group");
        self.hub.tell(For::Socket, event);
    }

    pub fn watch(&self) -> watch::Receiver<u64> {
        self.changed.subscribe()
    }

    /// What a computer that joins checks this one against.
    pub fn fingerprint(&self) -> &str {
        &self.key
    }

    /// What this computer is called.
    pub fn called(&self) -> Called {
        self.called_in(&self.inner.lock().unwrap())
    }

    fn called_in(&self, inner: &Inner) -> Called {
        inner.called.clone().unwrap_or_else(|| Called {
            name: crate::remote::computer_name(),
            at: 0,
        })
    }

    /// The name of the Master, on a Member.
    pub fn master(&self) -> Option<String> {
        let inner = self.inner.lock().unwrap();
        inner.belongs.as_ref().map(|b| b.to.name.clone())
    }

    fn state_of(&self, inner: &Inner) -> Value {
        let mut this = json!({
            "node": self.node,
            "name": self.called_in(inner).name,
            "self": true,
            "master": inner.role() == "master",
            "status": "online",
            "last_seen": null,
            "latency_ms": null,
            "caps": crate::api::caps(self.groups, For::Socket),
            "access": access(inner.belongs.as_ref().is_some_and(|b| b.view)),
            "joined": inner.belongs.as_ref().map(|b| b.joined),
        });
        self.about.put_in(&mut this);
        let mut computers = vec![this];
        computers.extend(inner.belongs.as_ref().map(|b| {
            json!({
                "node": node_of(&b.to.key),
                "name": b.to.name,
                "addr": b.to.addrs.first(),
                "self": false,
                "master": true,
                "status": if b.online { "online" } else { Why::Offline.word() },
            })
        }));
        computers.extend(inner.members.iter().map(Member::row));
        let asking = inner.request.as_ref().filter(|r| r.answer.is_some());
        json!({
            "role": inner.role(),
            "computers": computers,
            "request": asking.map(|r| r.shown.clone()),
            "join": inner.joining.as_ref().map(|(_, join)| join.clone()),
        })
    }

    /// The computers that a client with `rights` may open here. `looks`: it may
    /// only look here. A browser page types although its `rights`, which are
    /// for `rpc`, say no more than that.
    pub fn nodes(&self, rights: For, looks: bool) -> Vec<Value> {
        let rights = |view: bool| {
            if rights < most(view) {
                rights
            } else {
                most(view)
            }
        };
        let inner = self.inner.lock().unwrap();
        let mut out = vec![json!({
            "node": self.node,
            "name": self.called_in(&inner).name,
            "platform": self.about.platform,
            "status": "online",
            "self": true,
        })];
        out.extend(inner.members.iter().map(|member| {
            let there = member.there.as_ref();
            let rights = rights(member.view);
            json!({
                "node": member.node,
                "name": member.called.name,
                "platform": member.about.platform,
                "status": member.status(),
                "self": false,
                "view_only": looks || member.view,
                "home": there.and_then(|there| there.home.clone()),
                "caps": there.map_or(Vec::new(), |there| crate::api::caps(&there.groups, rights)),
            })
        }));
        out
    }

    /// The Members that are online, and how to get to them.
    pub fn ways(&self) -> Vec<(String, Way)> {
        let inner = self.inner.lock().unwrap();
        let way = |m: &Member| Some((m.node.clone(), m.there.as_ref()?.way.clone()));
        inner.members.iter().filter_map(way).collect()
    }

    #[cfg(feature = "demo")]
    pub fn is_online(&self, node: &str) -> bool {
        let mut inner = self.inner.lock().unwrap();
        inner.member(node).is_some_and(|m| m.there.is_some())
    }

    /// The way to `node`, or why there is none.
    pub fn way(&self, node: &str) -> Result<Way, Why> {
        match self.inner.lock().unwrap().member(node) {
            None => Err(Why::Unknown),
            Some(member) => match &member.there {
                Some(there) => Ok(there.way.clone()),
                None if member.old => Err(Why::Update),
                None => Err(Why::Offline),
            },
        }
    }

    /// One of the commands that begin with `group_`.
    pub fn ask(&self, cmd: &str, args: &Value) -> Result<Value, String> {
        let mut inner = self.inner.lock().unwrap();
        let node = args["node"].as_str();
        match cmd {
            "state" => return Ok(self.state_of(&inner)),
            "join" => return self.join(&mut inner, args),
            "join_cancel" => {
                inner.joining.take().ok_or("this computer is not joining")?;
                self.tell(json!({ "join": { "state": "cancelled" } }));
                self.changed.send_modify(|n| *n += 1);
                return Ok(Value::Null);
            }
            "decide" => {
                let approve = args["approve"].as_bool().ok_or(BAD)?;
                let req = args["req"].as_u64().ok_or(BAD)?;
                let asking = inner.request.as_mut().filter(|r| r.req == req);
                let answer = asking.and_then(|r| r.answer.take()).ok_or(NOBODY)?;
                let _ = answer.send(approve);
                return Ok(Value::Null);
            }
            "rename" => {
                let name = args["name"].as_str().map(str::trim).unwrap_or_default();
                let node = node.filter(|_| !name.is_empty()).ok_or(BAD)?;
                if node == self.node {
                    let mut called = self.called_in(&inner);
                    called.change(name);
                    devices_see(&called.name);
                    inner.called = Some(called);
                } else {
                    let member = inner.member(node).ok_or(NOT_THERE)?;
                    member.called.change(name);
                }
            }
            "remove" => {
                let node = node.ok_or(BAD)?;
                inner.member(node).ok_or(NOT_THERE)?;
                inner.members.retain(|member| member.node != node);
            }
            "access" => {
                let view = args["view"].as_bool().ok_or(BAD)?;
                inner.belongs.as_mut().ok_or(IN_NO_GROUP)?.view = view;
            }
            "leave" => {
                inner.belongs.take().ok_or(IN_NO_GROUP)?;
            }
            _ => return Err(BAD.into()),
        }
        self.change(&inner).map(|()| Value::Null)
    }

    fn join(&self, inner: &mut Inner, args: &Value) -> Result<Value, String> {
        let mut wanted = read_link(args)?;
        if let Some(belongs) = &inner.belongs {
            return Err(member_of(&belongs.to.name));
        }
        if !inner.members.is_empty() {
            return Err("this computer is a Master: remove its Members first".into());
        }
        if inner.joining.is_some() {
            return Err("this computer is joining already".into());
        }
        if inner.request.is_some() {
            return Err("another computer asks to join this one: answer it first".into());
        }
        wanted.serial = inner.next();
        let join = json!({ "state": "connecting" });
        inner.joining = Some((wanted.serial, join.clone()));
        self.tell(json!({ "join": join }));
        let _ = self.wanted.send(wanted);
        Ok(Value::Null)
    }

    // On the Master: what the connections of others come to.

    /// A computer that knows the code asks to join. `Err`, as `join.state`: there
    /// is no room, or another one is waiting for its answer.
    pub fn asks(
        &self,
        key: &str,
        name: &str,
        platform: &str,
        confirm: &str,
    ) -> Result<(u64, oneshot::Receiver<bool>), &'static str> {
        let mut inner = self.inner.lock().unwrap();
        if inner.belongs.is_some() || inner.joining.is_some() || inner.request.is_some() {
            return Err("busy");
        }
        // One that is a Member already takes its own place.
        if inner.members.iter().filter(|m| m.key != key).count() >= MOST {
            return Err("full");
        }
        let req = inner.next();
        let shown = json!({
            "req": req,
            "name": clean_name(name),
            "platform": clean_platform(platform),
            "confirm": confirm,
        });
        let (answer, answered) = oneshot::channel();
        self.tell(json!({ "request": shown }));
        inner.request = Some(Request {
            req,
            shown,
            answer: Some(answer),
        });
        Ok((req, answered))
    }

    /// Request `req` is over. `end`, as for a device: `approved`, `denied`,
    /// `timeout`, `cancelled`, `left`.
    pub fn finish(&self, req: u64, end: &str) {
        let mut inner = self.inner.lock().unwrap();
        if inner.request.as_ref().is_some_and(|r| r.req == req) {
            inner.request = None;
            self.tell(json!({ "request_end": { "req": req, "end": end } }));
        }
    }

    /// A computer that was approved is a Member from here on.
    pub fn add(&self, key: &str, name: &str, about: About) {
        let mut inner = self.inner.lock().unwrap();
        inner.members.retain(|member| member.key != key);
        inner.members.push(Member {
            node: node_of(key),
            key: key.into(),
            called: Called {
                name: clean_name(name),
                at: 0,
            },
            joined: now(),
            seen: now(),
            about,
            view: false,
            old: false,
            there: None,
        });
        self.changed_by_itself(&inner);
    }

    /// Member `node` is online. The number tells this time from others.
    /// `None`: it is no Member.
    pub fn connected(&self, node: &str, online: Online) -> Option<u64> {
        let mut inner = self.inner.lock().unwrap();
        let serial = inner.next();
        let member = inner.member(node)?;
        member.is_called(online.called);
        member.about = online.about;
        member.view = online.view;
        member.old = false;
        member.there = Some(There {
            way: Way {
                serial,
                to: online.to,
            },
            home: online.home,
            groups: online.groups,
            latency_ms: online.latency_ms,
        });
        self.changed_by_itself(&inner);
        Some(serial)
    }

    /// What Member `node` is called here. `None`: it is no Member any more.
    pub fn called_here(&self, node: &str) -> Option<Called> {
        let mut inner = self.inner.lock().unwrap();
        inner.member(node).map(|member| member.called.clone())
    }

    /// Member `node` says what it is called.
    pub fn is_called(&self, node: &str, called: Option<Called>) {
        let mut inner = self.inner.lock().unwrap();
        if inner.member(node).is_some_and(|m| m.is_called(called)) {
            self.changed_by_itself(&inner);
        }
    }

    /// How far away Member `node` is. Nobody is told of a change of this alone.
    pub fn is_away(&self, node: &str, ms: u64) {
        let mut inner = self.inner.lock().unwrap();
        if let Some(there) = inner.member(node).and_then(|m| m.there.as_mut()) {
            there.latency_ms = ms;
        }
    }

    /// The number of `connected`, 0 while it is not online. `None`: it is no
    /// Member any more.
    pub fn serial_of(&self, node: &str) -> Option<u64> {
        let mut inner = self.inner.lock().unwrap();
        let member = inner.member(node)?;
        Some(member.there.as_ref().map_or(0, |there| there.way.serial))
    }

    /// The Member that has this key.
    pub fn member_with(&self, key: &str) -> Option<String> {
        let inner = self.inner.lock().unwrap();
        let member = inner.members.iter().find(|member| member.key == key);
        member.map(|member| member.node.clone())
    }

    /// Member `node` left the group.
    pub fn left(&self, node: &str) {
        let mut inner = self.inner.lock().unwrap();
        let before = inner.members.len();
        inner.members.retain(|member| member.node != node);
        if inner.members.len() < before {
            self.changed_by_itself(&inner);
        }
    }

    /// Member `node` is no longer online, or its Playdown is too `old`.
    /// `serial`: only if it did not come online once more since then.
    pub fn lost(&self, node: &str, serial: Option<u64>, old: bool) {
        let mut inner = self.inner.lock().unwrap();
        let Some(member) = inner.member(node) else {
            return;
        };
        let current = member.there.as_ref().map(|there| there.way.serial);
        if (serial.is_some() && serial != current) || (current.is_none() && member.old == old) {
            return;
        }
        member.there = None;
        member.old = old;
        member.seen = now();
        self.changed_by_itself(&inner);
    }

    /// The Members there are, online or not.
    #[cfg(any(test, feature = "demo"))]
    pub fn members(&self) -> Vec<String> {
        let inner = self.inner.lock().unwrap();
        inner.members.iter().map(|m| m.node.clone()).collect()
    }

    // On the computer that joins.

    /// The Master was reached. Both computers show `confirm` now.
    pub fn waits(&self, serial: u64, name: &str, confirm: &str) {
        let mut inner = self.inner.lock().unwrap();
        if let Some((_, join)) = inner.joining.as_mut().filter(|(n, _)| *n == serial) {
            *join = json!({ "state": "waiting", "name": clean_name(name), "confirm": confirm });
            let join = join.clone();
            self.tell(json!({ "join": join }));
        }
    }

    /// Attempt `serial` came to nothing. `why` as in CONTRACT.md, K6.6.
    pub fn join_failed(&self, serial: u64, why: &str) {
        let mut inner = self.inner.lock().unwrap();
        if inner.joining.as_ref().is_some_and(|(n, _)| *n == serial) {
            inner.joining = None;
            self.tell(json!({ "join": { "state": why } }));
        }
    }

    /// Attempt `serial` was approved: a Member from here on. `false`: it was
    /// given up meanwhile.
    pub fn joined(&self, serial: u64, to: Master) -> bool {
        let mut inner = self.inner.lock().unwrap();
        if inner.joining.as_ref().is_none_or(|(n, _)| *n != serial) || !inner.members.is_empty() {
            return false;
        }
        inner.joining = None;
        inner.belongs = Some(Belongs {
            to,
            joined: now(),
            view: false,
            online: true,
        });
        self.tell(json!({ "join": { "state": "approved" } }));
        self.changed_by_itself(&inner);
        true
    }

    /// Whether attempt `serial` was given up before it came to anything.
    pub fn gave_up(&self, serial: u64) -> bool {
        let inner = self.inner.lock().unwrap();
        inner.belongs.is_none() && inner.joining.as_ref().is_none_or(|(n, _)| *n != serial)
    }

    /// Where this Member belongs.
    pub fn belongs_to(&self) -> Option<Master> {
        let inner = self.inner.lock().unwrap();
        inner.belongs.as_ref().map(|b| b.to.clone())
    }

    /// Whether this computer lets the Master with this key only look. `None`: it
    /// does not belong to that one any more.
    pub fn lets_only_look(&self, key: &str) -> Option<bool> {
        let inner = self.inner.lock().unwrap();
        let belongs = inner.belongs.as_ref().filter(|b| b.to.key == key)?;
        Some(belongs.view)
    }

    /// The Master was reached at `addr`, and `said` who it is ([`Master::learn`]).
    pub fn welcome(&self, addr: &str, said: &Value) {
        let mut inner = self.inner.lock().unwrap();
        if let Some(belongs) = &mut inner.belongs {
            let before = (belongs.to.clone(), belongs.online);
            belongs.to.learn(addr, said);
            belongs.online = true;
            if before != (belongs.to.clone(), true) {
                self.changed_by_itself(&inner);
            }
        }
    }

    /// The Master says what this computer is called.
    pub fn call_this(&self, called: Called) {
        let mut inner = self.inner.lock().unwrap();
        if called.is_later_than(&self.called_in(&inner)) {
            devices_see(&called.name);
            inner.called = Some(called);
            self.changed_by_itself(&inner);
        }
    }

    /// The Master came online or went.
    pub fn master_is(&self, online: bool) {
        let mut inner = self.inner.lock().unwrap();
        if let Some(belongs) = inner.belongs.as_mut().filter(|b| b.online != online) {
            belongs.online = online;
            self.changed_by_itself(&inner);
        }
    }

    /// The Master took this computer out.
    pub fn removed(&self) {
        let mut inner = self.inner.lock().unwrap();
        if inner.belongs.take().is_some() {
            self.tell(json!({ "join": { "state": "removed" } }));
            self.changed_by_itself(&inner);
        }
    }
}

/// The name that devices, the browser page and links have of this computer.
fn devices_see(name: &str) {
    // There is one name in a process, and the tests are many computers in one.
    if !cfg!(test) {
        crate::remote::set_name(name);
    }
}

/// Why a Member does not do what only another computer may.
pub fn member_of(name: &str) -> String {
    format!("this computer is a Member of {name}")
}

/// `{link}`, as `pairing` has it for a computer, or `{addr, code}`.
fn read_link(args: &Value) -> Result<Wanted, String> {
    let (mut addrs, mut code, mut fingerprint) = (Vec::new(), String::new(), None);
    if let Some(link) = args["link"].as_str() {
        let query = link.trim().strip_prefix("playdown://pair?");
        for part in query.ok_or("not a link of Playdown")?.split('&') {
            let (key, value) = part.split_once('=').unwrap_or((part, ""));
            let value = unpercent(value).ok_or("not a link of Playdown")?;
            match key {
                "a" => addrs.push(value),
                "c" => code = value,
                "f" => fingerprint = Some(value),
                _ => {}
            }
        }
    } else {
        addrs.push(args["addr"].as_str().ok_or(BAD)?.trim().to_string());
        code = args["code"].as_str().ok_or(BAD)?.to_string();
    }
    let code = plain(&code);
    addrs.truncate(ADDRS);
    if addrs.is_empty() || !addrs.iter().all(|addr| is_address(addr)) {
        return Err("not an address".into());
    }
    if code.len() != 8 {
        return Err("a code has 8 letters and digits".into());
    }
    Ok(Wanted {
        serial: 0,
        addrs,
        code,
        fingerprint,
    })
}

fn is_address(addr: &str) -> bool {
    !addr.is_empty() && addr.len() <= 255 && !addr.contains(|c: char| c == '/' || c <= ' ')
}

/// A text of an address, `%3A` read as `:`.
fn unpercent(text: &str) -> Option<String> {
    let mut out = Vec::new();
    let mut rest = text.as_bytes();
    while let Some((&first, after)) = rest.split_first() {
        if first == b'%' {
            let hex = std::str::from_utf8(after.get(..2)?).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            rest = &after[2..];
        } else {
            out.push(first);
            rest = after;
        }
    }
    String::from_utf8(out).ok()
}

/// What the file keeps.
fn kept(inner: &Inner) -> Value {
    let member = |m: &Member| {
        let mut row = json!({
            "key": m.key, "called": m.called.say(), "joined": m.joined, "seen": m.seen, "view": m.view,
        });
        m.about.put_in(&mut row);
        row
    };
    json!({
        "called": inner.called.as_ref().map(Called::say),
        "members": inner.members.iter().map(member).collect::<Vec<_>>(),
        "master": inner.belongs.as_ref().map(|b| json!({
            "key": b.to.key, "name": b.to.name, "addrs": b.to.addrs, "joined": b.joined, "view": b.view,
        })),
    })
}

fn read(kept: &Value) -> Inner {
    let text = |row: &Value, key: &str| row[key].as_str().unwrap_or_default().to_string();
    let has_key = |row: &&Value| row["key"].as_str().is_some_and(|key| key.len() == 64);
    let member = |row: &Value| Member {
        node: node_of(&text(row, "key")),
        key: text(row, "key"),
        called: Called::read(&row["called"]).unwrap_or_default(),
        joined: row["joined"].as_u64().unwrap_or_default(),
        seen: row["seen"].as_u64().unwrap_or_default(),
        about: About::read(row),
        view: row["view"] == true,
        old: false,
        there: None,
    };
    let master = &kept["master"];
    Inner {
        called: Called::read(&kept["called"]),
        members: kept["members"]
            .as_array()
            .map(|rows| rows.iter().filter(has_key).map(member).collect())
            .unwrap_or_default(),
        belongs: has_key(&master).then(|| Belongs {
            to: Master {
                key: text(master, "key"),
                name: text(master, "name"),
                addrs: master["addrs"]
                    .as_array()
                    .map(|addrs| {
                        addrs
                            .iter()
                            .filter_map(|a| Some(a.as_str()?.into()))
                            .collect()
                    })
                    .unwrap_or_default(),
            },
            joined: master["joined"].as_u64().unwrap_or_default(),
            view: master["view"] == true,
            online: false,
        }),
        ..Inner::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::remote::bridge;

    const HERE: &str = "0123456789abcdef";
    const THERE: &str = "fedcba9876543210";

    /// The fingerprint of the computer with this ID.
    fn key(node: &str) -> String {
        format!("{node:0<64}")
    }

    fn group(name: &str) -> (Arc<Group>, mpsc::UnboundedReceiver<Wanted>) {
        load(crate::home::of_a_test(&format!("group-{name}")).join("group.json"))
    }

    fn load(path: PathBuf) -> (Arc<Group>, mpsc::UnboundedReceiver<Wanted>) {
        let groups = &["group", "limits", "nodes", "settings"];
        Group::load(key(HERE), groups, path, bridge::without_sessions())
    }

    fn state(group: &Group) -> Value {
        group.ask("state", &json!({})).unwrap()
    }

    fn online(view: bool) -> Online {
        Online {
            about: About::this_computer(),
            called: None,
            home: Some("/home/me".into()),
            groups: vec!["hold", "limits", "settings"],
            view,
            latency_ms: 18,
            to: Arc::new(Nowhere),
        }
    }

    struct Nowhere;

    impl Reach for Nowhere {
        fn open(&self, _: Through, _: bool, _: Turns) -> Line {
            crate::remote::web::inside().0
        }

        fn fetch(&self, _: Through, _: Value) -> Fetched {
            Box::pin(std::future::ready(None))
        }
    }

    fn master() -> Master {
        Master {
            key: key(THERE),
            name: "Mac mini".into(),
            addrs: vec!["100.64.0.9:7424".into()],
        }
    }

    #[tokio::test]
    async fn a_computer_joins_only_when_someone_says_yes() {
        let (group, _wants) = group("asks");
        assert_eq!(state(&group)["role"], "standalone");
        let ask = |node: &str| group.asks(&key(node), "Server", "linux", "123456");
        let (req, answer) = ask(THERE).unwrap();
        assert_eq!(ask("aa").unwrap_err(), "busy", "one at a time");
        let args = json!({ "addr": "a:1", "code": "K7Q29XMF" });
        let no = group.ask("join", &args).unwrap_err();
        assert!(no.contains("asks to join this one"), "{no}");
        assert_eq!(state(&group)["request"]["confirm"], "123456");
        let decide = |req: u64| group.ask("decide", &json!({ "req": req, "approve": true }));
        assert_eq!(decide(req + 1), Err(NOBODY.into()));
        assert_eq!(decide(req), Ok(Value::Null));
        assert_eq!(answer.await, Ok(true));
        assert_eq!(decide(req), Err(NOBODY.into()), "answered already");
        assert_eq!(state(&group)["request"], Value::Null);
        group.finish(req, "approved");
        assert!(group.members().is_empty(), "a yes alone connects nobody");
        group.add(&key(THERE), "Server", About::this_computer());
        assert_eq!(state(&group)["role"], "master");
        assert_eq!(group.member_with(&key(THERE)).as_deref(), Some(THERE));
        assert_eq!(group.member_with(&key("aa")), None);
        // Whoever has Members belongs to nobody.
        assert!(group.ask("join", &args).unwrap_err().contains("Members"));
        for n in 1..MOST {
            group.add(&key(&format!("{n:016}")), "x", About::this_computer());
        }
        assert_eq!(ask("aa").unwrap_err(), "full");
        assert!(ask(THERE).is_ok(), "it has its place already");
    }

    #[tokio::test]
    async fn a_member_has_what_it_and_the_client_both_allow() {
        let (group, _wants) = group("rights");
        group.add(&key(THERE), "Server", About::this_computer());
        let row = |rights| group.nodes(rights, false)[1].clone();
        assert_eq!(row(For::Socket)["status"], "offline");
        assert_eq!(row(For::Socket)["caps"], json!([]));
        let first = group.connected(THERE, online(false));
        // `hold` belongs to the computer itself, whoever asks from here.
        assert_eq!(row(For::Socket)["caps"], json!(["limits", "settings"]));
        assert_eq!(row(For::Full), row(For::Socket));
        assert_eq!(row(For::All)["caps"], json!(["limits"]));
        // As a browser page has it, which types all the same.
        assert_eq!(row(For::All)["view_only"], false);
        assert_eq!(group.nodes(For::All, true)[1]["view_only"], true);
        let again = group.connected(THERE, online(true));
        assert_eq!(row(For::Socket), row(For::All));
        assert_eq!(row(For::Socket)["view_only"], true);
        assert_eq!(state(&group)["computers"][1]["access"], "view");
        // The end of a connection that another one replaced means nothing.
        group.lost(THERE, first, false);
        assert_eq!(group.serial_of(THERE), again);
        group.lost(THERE, again, false);
        assert_eq!(group.serial_of(THERE), Some(0));
        group.lost(THERE, None, true);
        assert_eq!(group.way(THERE).err(), Some(Why::Update));
        group.lost(THERE, None, false);
        assert_eq!(group.way(THERE).err(), Some(Why::Offline));
        assert_eq!(group.way("0000").err(), Some(Why::Unknown));
        assert_eq!(group.connected("0000", online(false)), None);
    }

    #[tokio::test]
    async fn it_is_the_same_group_after_a_restart() {
        let (first, _wants) = group("kept");
        first.add(&key(THERE), "Server", About::this_computer());
        let args = json!({ "node": THERE, "name": " Build \n server " });
        first.ask("rename", &args).unwrap();
        let (again, _wants) = load(first.path.clone());
        assert_eq!(state(&again), state(&first));
        assert_eq!(state(&again)["computers"][1]["name"], "Build  server");
        again.ask("remove", &json!({ "node": THERE })).unwrap();
        assert_eq!(
            again.ask("remove", &json!({ "node": THERE })),
            Err(NOT_THERE.into())
        );

        let args = json!({ "addr": "a:1", "code": "K7Q29XMF" });
        again.ask("join", &args).unwrap();
        assert!(again.joined(1, master()));
        again.ask("access", &json!({ "view": true })).unwrap();
        let (third, _wants) = load(first.path.clone());
        assert_eq!(third.master().as_deref(), Some("Mac mini"));
        assert_eq!(state(&third)["computers"][0]["access"], "view");
        // It is there once it was heard of.
        assert_eq!(state(&third)["computers"][1]["status"], "offline");
        let said = json!({ "name": "Mini", "addrs": ["100.64.0.9:7424", "100.64.0.8:7424", "no address"] });
        third.welcome("100.64.0.8:7424", &said);
        let master = state(&third)["computers"][1].clone();
        assert_eq!(master["status"], "online");
        assert_eq!(
            (&master["name"], &master["addr"]),
            (&json!("Mini"), &json!("100.64.0.8:7424"))
        );
        let addrs = third.belongs_to().unwrap().addrs;
        assert_eq!(addrs, ["100.64.0.8:7424", "100.64.0.9:7424"]);
        assert_eq!(third.lets_only_look(&key(THERE)), Some(true));
        assert_eq!(third.lets_only_look(&key("aa")), None);
        std::fs::remove_file(&first.path).unwrap();
    }

    #[tokio::test]
    async fn the_later_name_counts_wherever_it_was_given() {
        let (group, _wants) = group("called");
        let rename = |node: &str, name: &str| {
            let args = json!({ "node": node, "name": name });
            group.ask("rename", &args)
        };
        let names = |group: &Group| -> Vec<Value> {
            let nodes = group.nodes(For::Socket, false);
            nodes.iter().map(|node| node["name"].clone()).collect()
        };
        let own = names(&group)[0].clone();
        assert_eq!(group.called().at, 0);
        assert_eq!(rename(HERE, " "), Err(BAD.into()));
        assert_eq!(rename(THERE, "x"), Err(NOT_THERE.into()));
        group.add(&key(THERE), "zeta", About::this_computer());
        let says = |name: &str, at: u64| {
            let called = Called {
                name: name.into(),
                at,
            };
            group.is_called(THERE, Some(called));
        };
        // Its system calls it something else now.
        says("alpha", 0);
        assert_eq!(names(&group), [own.clone(), json!("alpha")]);
        let far = now_ms() + 1_000_000;
        says("Build", far);
        rename(THERE, "Server").unwrap();
        assert_eq!(
            group.called_here(THERE).unwrap().at,
            far + 1,
            "its clock is ahead"
        );
        says("Build", far);
        says("beta", 0);
        assert_eq!(names(&group), [own, json!("Server")]);
        assert_eq!(group.called_here("0000"), None);

        rename(HERE, " Desk\n").unwrap();
        let mine = group.called();
        assert_eq!((mine.name.as_str(), mine.at > 0), ("Desk", true));
        let (again, _wants) = load(group.path.clone());
        assert_eq!(names(&again), ["Desk", "Server"]);
        assert_eq!(state(&again)["computers"][0]["name"], "Desk");
        let call = |name: &str, at: u64| {
            again.call_this(Called {
                name: name.into(),
                at,
            })
        };
        call("Older", mine.at - 1);
        assert_eq!(again.called(), mine);
        call("Newer", mine.at + 1);
        assert_eq!(names(&again)[0], "Newer");
        std::fs::remove_file(&group.path).unwrap();
    }

    #[tokio::test]
    async fn an_attempt_that_was_given_up_joins_nothing() {
        let (group, mut wants) = group("joining");
        let args = json!({ "addr": " mini:7423 ", "code": "k7q2 9xmf" });
        group.ask("join", &args).unwrap();
        let first = wants.recv().await.unwrap();
        assert_eq!(
            (first.addrs[0].as_str(), first.code.as_str()),
            ("mini:7423", "K7Q29XMF")
        );
        assert!(group.ask("join", &args).unwrap_err().contains("already"));
        assert!(!group.gave_up(first.serial));
        group.ask("join_cancel", &json!({})).unwrap();
        assert!(group.gave_up(first.serial));
        assert!(group.ask("join_cancel", &json!({})).is_err());
        group.ask("join", &args).unwrap();
        group.waits(first.serial, "Old", "1");
        group.join_failed(first.serial, "denied");
        assert!(!group.joined(first.serial, master()));
        assert_eq!(state(&group)["join"], json!({ "state": "connecting" }));
        let second = wants.recv().await.unwrap();
        group.waits(second.serial, "Mac mini", "071936");
        assert_eq!(state(&group)["join"]["confirm"], "071936");
        assert!(group.joined(second.serial, master()));
        assert_eq!(state(&group)["role"], "member");
        assert!(!group.gave_up(second.serial));
        assert_eq!(
            group.nodes(For::Socket, false).len(),
            1,
            "it sees only itself"
        );
        group.removed();
        assert_eq!(state(&group)["role"], "standalone");
    }

    #[test]
    fn a_link_says_where_and_who() {
        let link = "playdown://pair?c=K7Q2-9XMF&a=100.64.0.7%3A7423&a=mini%3A1&n=My%20Mac&f=ab12";
        let wanted = read_link(&json!({ "link": link })).unwrap();
        assert_eq!(wanted.addrs, ["100.64.0.7:7423", "mini:1"]);
        assert_eq!(wanted.fingerprint.as_deref(), Some("ab12"));
        for bad in [
            json!({}),
            json!({ "link": "https://example.com/?c=K7Q29XMF" }),
            json!({ "link": "playdown://pair?c=K7Q29XMF" }),
            json!({ "link": "playdown://pair?c=K7Q29XMF&a=%zz" }),
            json!({ "link": "playdown://pair?c=K7Q29XMF&a=%C3" }),
            json!({ "link": "playdown://pair?c=K7Q29XMF&a=%" }),
            json!({ "addr": "a b", "code": "K7Q29XMF" }),
            json!({ "addr": "http://a", "code": "K7Q29XMF" }),
            json!({ "addr": "a:1", "code": "K7Q2" }),
            json!({ "addr": "a:1" }),
        ] {
            assert!(read_link(&bad).is_err(), "{bad}");
        }
    }
}
