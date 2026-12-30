//! The group of computers (CONTRACT.md, K6.3 and K6.5): what this one is in it,
//! the others, who asks to join, and how joining goes. A Master opens its
//! Members for its clients; a Member knows its Master's name and address, and
//! nothing else of the group.
//!
//! The connections between computers are not here. Whoever makes them says what
//! came of it (`asks`, `connected`, `lost`, `joined` ...): for now the demo only.
#![cfg_attr(not(feature = "demo"), allow(dead_code))]

use crate::api::For;
use crate::remote::bridge::Hub;
use crate::remote::devices::{clean_name, clean_platform, now, write_private};
use crate::remote::pairing::plain;
use crate::remote::web::Line;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tokio::sync::{mpsc, oneshot, watch};

/// Members a Master can have.
pub const MOST: usize = 8;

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

    fn read(row: &Value) -> About {
        let text = |key: &str| row[key].as_str().unwrap_or_default().to_string();
        About {
            platform: text("platform"),
            version: text("version"),
            cores: row["cores"].as_u64().unwrap_or_default(),
            ram: row["ram"].as_u64().unwrap_or_default(),
        }
    }
}

/// Whoever on the Master a Member is opened for. It is never more than full
/// access: what belongs to the socket of a computer stays there.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Through {
    /// The browser page.
    pub page: bool,
    pub view_only: bool,
}

/// A way into a computer that is online.
#[derive(Clone)]
pub struct Way {
    /// Another number for every time that it came online.
    pub serial: u64,
    /// Opens a connection to it, as its own clients have one.
    pub open: Arc<dyn Fn(Through) -> Line + Send + Sync>,
}

/// What a Member says when it comes online.
pub struct Online {
    pub about: About,
    pub home: Option<String>,
    pub groups: Vec<&'static str>,
    /// It lets its Master only look.
    pub view: bool,
    pub latency_ms: u64,
    pub open: Arc<dyn Fn(Through) -> Line + Send + Sync>,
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
    node: String,
    name: String,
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
            "name": self.name,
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
    pub node: String,
    pub name: String,
    pub addr: String,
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
        node: String,
        groups: &'static [&'static str],
        path: PathBuf,
        hub: Arc<Hub>,
    ) -> (Arc<Group>, mpsc::UnboundedReceiver<Wanted>) {
        let (wanted, wants) = mpsc::unbounded_channel();
        let kept = std::fs::read(&path)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
            .unwrap_or_default();
        let group = Group {
            node,
            about: About::this_computer(),
            groups,
            path,
            hub,
            inner: Mutex::new(read(&kept)),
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

    /// What a computer that joins checks this one against. The demo has no
    /// certificate to take it from.
    pub fn fingerprint(&self) -> String {
        let hash = ring::digest::digest(&ring::digest::SHA256, self.node.as_bytes());
        hash.as_ref().iter().map(|b| format!("{b:02x}")).collect()
    }

    /// The name of the Master, on a Member.
    pub fn master(&self) -> Option<String> {
        let inner = self.inner.lock().unwrap();
        inner.belongs.as_ref().map(|b| b.to.name.clone())
    }

    fn state_of(&self, inner: &Inner) -> Value {
        let mut this = json!({
            "node": self.node,
            "name": crate::remote::computer_name(),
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
                "node": b.to.node,
                "name": b.to.name,
                "addr": b.to.addr,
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

    /// The computers that a client with `rights` may open here.
    pub fn nodes(&self, rights: For) -> Vec<Value> {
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
            "name": crate::remote::computer_name(),
            "platform": self.about.platform,
            "status": "online",
            "self": true,
        })];
        out.extend(inner.members.iter().map(|member| {
            let there = member.there.as_ref();
            let rights = rights(member.view);
            json!({
                "node": member.node,
                "name": member.name,
                "platform": member.about.platform,
                "status": member.status(),
                "self": false,
                "view_only": rights < For::Full,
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

    /// Why there is no way to `node`.
    #[cfg(feature = "demo")]
    pub fn is_online(&self, node: &str) -> bool {
        let mut inner = self.inner.lock().unwrap();
        inner.member(node).is_some_and(|m| m.there.is_some())
    }

    pub fn why_not(&self, node: &str) -> Why {
        match self.inner.lock().unwrap().member(node) {
            None => Why::Unknown,
            Some(member) if member.old => Why::Update,
            Some(_) => Why::Offline,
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
                inner.member(node).ok_or(NOT_THERE)?.name = clean_name(name);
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
        wanted.serial = inner.next();
        let join = json!({ "state": "connecting" });
        inner.joining = Some((wanted.serial, join.clone()));
        self.tell(json!({ "join": join }));
        let _ = self.wanted.send(wanted);
        Ok(Value::Null)
    }

    // On the Master: what the connections of others come to.

    /// A computer that knows the code asks to join. `None`: there is no room,
    /// or another one is waiting for its answer.
    pub fn asks(
        &self,
        name: &str,
        platform: &str,
        confirm: &str,
    ) -> Option<(u64, oneshot::Receiver<bool>)> {
        let mut inner = self.inner.lock().unwrap();
        if inner.belongs.is_some() || inner.request.is_some() || inner.members.len() >= MOST {
            return None;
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
        Some((req, answered))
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
    pub fn add(&self, node: &str, name: &str, about: About) {
        let mut inner = self.inner.lock().unwrap();
        inner.members.retain(|member| member.node != node);
        inner.members.push(Member {
            node: node.into(),
            name: clean_name(name),
            joined: now(),
            seen: now(),
            about,
            view: false,
            old: false,
            there: None,
        });
        self.changed_by_itself(&inner);
    }

    /// Member `node` is online.
    pub fn connected(&self, node: &str, online: Online) {
        let mut inner = self.inner.lock().unwrap();
        let serial = inner.next();
        let Some(member) = inner.member(node) else {
            return;
        };
        member.about = online.about;
        member.view = online.view;
        member.old = false;
        member.there = Some(There {
            way: Way {
                serial,
                open: online.open,
            },
            home: online.home,
            groups: online.groups,
            latency_ms: online.latency_ms,
        });
        self.changed_by_itself(&inner);
    }

    /// Member `node` is no longer online, or its Playdown is too `old`.
    pub fn lost(&self, node: &str, old: bool) {
        let mut inner = self.inner.lock().unwrap();
        let Some(member) = inner.member(node) else {
            return;
        };
        member.there = None;
        member.old = old;
        member.seen = now();
        self.changed_by_itself(&inner);
    }

    /// The Members there are, online or not.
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
        if inner.joining.as_ref().is_none_or(|(n, _)| *n != serial) {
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
    let good = |addr: &String| {
        !addr.is_empty() && addr.len() <= 255 && !addr.contains(|c: char| c == '/' || c <= ' ')
    };
    let code = plain(&code);
    if addrs.is_empty() || !addrs.iter().all(good) {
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
            "node": m.node, "name": m.name, "joined": m.joined, "seen": m.seen, "view": m.view,
        });
        m.about.put_in(&mut row);
        row
    };
    json!({
        "members": inner.members.iter().map(member).collect::<Vec<_>>(),
        "master": inner.belongs.as_ref().map(|b| json!({
            "node": b.to.node, "name": b.to.name, "addr": b.to.addr, "joined": b.joined, "view": b.view,
        })),
    })
}

fn read(kept: &Value) -> Inner {
    let text = |row: &Value, key: &str| row[key].as_str().unwrap_or_default().to_string();
    let member = |row: &Value| Member {
        node: text(row, "node"),
        name: text(row, "name"),
        joined: row["joined"].as_u64().unwrap_or_default(),
        seen: row["seen"].as_u64().unwrap_or_default(),
        about: About::read(row),
        view: row["view"] == true,
        old: false,
        there: None,
    };
    let master = &kept["master"];
    Inner {
        members: kept["members"]
            .as_array()
            .map(|rows| rows.iter().map(member).collect())
            .unwrap_or_default(),
        belongs: master.is_object().then(|| Belongs {
            to: Master {
                node: text(master, "node"),
                name: text(master, "name"),
                addr: text(master, "addr"),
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

    fn group(name: &str) -> (Arc<Group>, mpsc::UnboundedReceiver<Wanted>) {
        let path = std::env::temp_dir().join(format!("pde-group-{}-{name}", std::process::id()));
        let _ = std::fs::remove_file(&path);
        load(path)
    }

    fn load(path: PathBuf) -> (Arc<Group>, mpsc::UnboundedReceiver<Wanted>) {
        let groups = &["group", "limits", "nodes", "settings"];
        Group::load(HERE.into(), groups, path, bridge::without_sessions())
    }

    fn state(group: &Group) -> Value {
        group.ask("state", &json!({})).unwrap()
    }

    fn online(view: bool) -> Online {
        Online {
            about: About::this_computer(),
            home: Some("/home/me".into()),
            groups: vec!["hold", "limits", "settings"],
            view,
            latency_ms: 18,
            open: Arc::new(|_| crate::remote::web::inside().0),
        }
    }

    fn master() -> Master {
        Master {
            node: THERE.into(),
            name: "Mac mini".into(),
            addr: "100.64.0.9:7423".into(),
        }
    }

    #[tokio::test]
    async fn a_computer_joins_only_when_someone_says_yes() {
        let (group, _wants) = group("asks");
        assert_eq!(state(&group)["role"], "standalone");
        let (req, answer) = group.asks("Server", "linux", "123456").unwrap();
        assert!(
            group.asks("Another", "linux", "1").is_none(),
            "one at a time"
        );
        assert_eq!(state(&group)["request"]["confirm"], "123456");
        let decide = |req: u64| group.ask("decide", &json!({ "req": req, "approve": true }));
        assert_eq!(decide(req + 1), Err(NOBODY.into()));
        assert_eq!(decide(req), Ok(Value::Null));
        assert_eq!(answer.await, Ok(true));
        assert_eq!(decide(req), Err(NOBODY.into()), "answered already");
        assert_eq!(state(&group)["request"], Value::Null);
        group.finish(req, "approved");
        assert!(group.members().is_empty(), "a yes alone connects nobody");
        group.add(THERE, "Server", About::this_computer());
        assert_eq!(state(&group)["role"], "master");
        // Whoever has Members belongs to nobody.
        let args = json!({ "addr": "a:1", "code": "K7Q29XMF" });
        assert!(group.ask("join", &args).unwrap_err().contains("Members"));
        for n in 1..MOST {
            group.add(&format!("{n:016}"), "x", About::this_computer());
        }
        assert!(group.asks("One more", "linux", "1").is_none());
    }

    #[tokio::test]
    async fn a_member_has_what_it_and_the_client_both_allow() {
        let (group, _wants) = group("rights");
        group.add(THERE, "Server", About::this_computer());
        let row = |rights| group.nodes(rights)[1].clone();
        assert_eq!(row(For::Socket)["status"], "offline");
        assert_eq!(row(For::Socket)["caps"], json!([]));
        group.connected(THERE, online(false));
        // `hold` belongs to the computer itself, whoever asks from here.
        assert_eq!(row(For::Socket)["caps"], json!(["limits", "settings"]));
        assert_eq!(row(For::Full), row(For::Socket));
        assert_eq!(row(For::All)["caps"], json!(["limits"]));
        assert_eq!(row(For::All)["view_only"], true);
        group.connected(THERE, online(true));
        assert_eq!(row(For::Socket), row(For::All));
        assert_eq!(state(&group)["computers"][1]["access"], "view");
        group.lost(THERE, true);
        assert_eq!(group.why_not(THERE), Why::Update);
        group.lost(THERE, false);
        assert_eq!(group.why_not(THERE), Why::Offline);
        assert_eq!(group.why_not("0000"), Why::Unknown);
    }

    #[tokio::test]
    async fn it_is_the_same_group_after_a_restart() {
        let (first, _wants) = group("kept");
        first.add(THERE, "Server", About::this_computer());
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
        third.master_is(true);
        assert_eq!(state(&third)["computers"][1]["status"], "online");
        std::fs::remove_file(&first.path).unwrap();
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
        group.ask("join_cancel", &json!({})).unwrap();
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
        assert_eq!(group.nodes(For::Socket).len(), 1, "it sees only itself");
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
