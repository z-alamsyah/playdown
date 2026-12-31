//! The Members of a Master, for one of its clients (CONTRACT.md, K6.5). With
//! `nodes_watch` that client has a connection of its own to each Member that is
//! online. What it sends with a `node` goes there, what comes from there gets
//! the `node`, and nothing in between looks inside.
//!
//! Once it asks for files there is a second connection, for these alone, and for
//! messages with pictures: typing does not wait for something large on its way
//! there or back.

use crate::api::{For, Guest};
use crate::files::Files;
use crate::group::{Group, Through, Way, Why};
use crate::outbox::{Answer, Turns};
use crate::ws::{Heard as Request, Room};
use axum::extract::ws::{Message, Utf8Bytes};
use serde::de::{Deserializer, IgnoredAny, MapAccess, Visitor};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{mpsc, watch};
use tokio::task::JoinHandle;
use tokio::time::{sleep_until, Instant};

/// Lines of Members that wait for the client. When it reads slowly, they do not
/// read on either.
const WAITING: usize = 4;
/// How long it takes to connect again to a Member that is still online.
const AGAIN_AFTER: Duration = Duration::from_secs(2);
/// A connection for files that nobody needed for so long is closed.
const FILES_FOR: Duration = Duration::from_secs(60);
/// It takes a moment to read through a line that is longer.
const LONG: usize = 256 * 1024;

/// Something from the connection to a Member; `None`: it ended.
struct Heard {
    node: String,
    /// Which connection.
    of: u64,
    line: Option<(Answer, Said)>,
}

/// What a client waits for.
#[derive(Debug, PartialEq)]
enum Asked {
    /// The `rid` of an `rpc`.
    Rpc(Value),
    /// Something for a chat, and what the client calls it. A `ping` follows it: when
    /// that is answered it was taken.
    Chat { id: Value, cid: Value },
}

/// One connection to a Member. Dropping it ends it.
struct Link {
    /// No other one has this number.
    id: u64,
    to: mpsc::Sender<Request>,
    /// What it has not answered.
    asked: Vec<Asked>,
    /// When it was last of use.
    used: Instant,
    reads: JoinHandle<()>,
}

impl Drop for Link {
    fn drop(&mut self) {
        self.reads.abort();
    }
}

/// What there is of one Member.
struct Links {
    way: Way,
    main: Link,
    files: Option<Link>,
}

impl Links {
    fn with(&mut self, id: u64) -> Option<&mut Link> {
        let all = [Some(&mut self.main), self.files.as_mut()];
        all.into_iter().flatten().find(|link| link.id == id)
    }

    /// Something for this chat is still on its way beside the files.
    fn is_behind(&self, chat: &Value) -> bool {
        let is = |asked: &Asked| matches!(asked, Asked::Chat { id, .. } if id == chat);
        let mut files = self.files.iter().flat_map(|link| &link.asked);
        files.any(is)
    }

    /// The first of those was taken.
    fn chat_has_it(&mut self) {
        if let Some(link) = &mut self.files {
            let is = |asked: &Asked| matches!(asked, Asked::Chat { .. });
            if let Some(at) = link.asked.iter().position(is) {
                link.asked.remove(at);
            }
            link.used = Instant::now();
        }
    }
}

pub struct Nodes {
    group: Arc<Group>,
    rights: For,
    through: Through,
    changed: watch::Receiver<u64>,
    on: bool,
    /// What the client was last told of the computers.
    told: Vec<Value>,
    links: HashMap<String, Links>,
    /// How many connections there were.
    made: u64,
    /// Members whose connection broke, though they are online, and until when
    /// they are left alone. For this client they are offline.
    broken: HashSet<String>,
    again: Instant,
    heard: (mpsc::Sender<Heard>, mpsc::Receiver<Heard>),
    turns: Turns,
    /// What the client is still to get.
    ready: VecDeque<Answer>,
}

impl Nodes {
    pub fn new(group: Arc<Group>, rights: For, through: Through) -> Nodes {
        Nodes {
            changed: group.watch(),
            group,
            rights,
            through,
            on: false,
            told: Vec::new(),
            links: HashMap::new(),
            made: 0,
            broken: HashSet::new(),
            again: Instant::now(),
            heard: mpsc::channel(WAITING),
            turns: Turns::default(),
            ready: VecDeque::new(),
        }
    }

    pub fn watch(&mut self, on: bool) {
        if on == self.on {
            return;
        }
        self.on = on;
        self.told.clear();
        if on {
            self.look();
        } else {
            self.links.clear();
            self.broken.clear();
            self.ready.clear();
        }
    }

    /// The next line for the client. Giving up waiting loses nothing.
    pub async fn next(&mut self) -> Answer {
        loop {
            if let Some(line) = self.ready.pop_front() {
                return line;
            }
            let files = self.links.values().filter_map(|links| links.files.as_ref());
            let idle = files.filter(|link| link.asked.is_empty());
            let idle = idle.map(|link| link.used + FILES_FOR).min();
            tokio::select! {
                Ok(()) = self.changed.changed(), if self.on => self.look(),
                Some(heard) = self.heard.1.recv() => self.take(heard),
                () = sleep_until(self.again), if !self.broken.is_empty() => {
                    self.broken.clear();
                    self.look();
                }
                () = sleep_until(idle.unwrap_or(self.again)), if idle.is_some() => {
                    for links in self.links.values_mut() {
                        links.files.take_if(|link| {
                            link.asked.is_empty() && link.used.elapsed() >= FILES_FOR
                        });
                    }
                }
            }
        }
    }

    /// Tell the client of the computers if something is different, and have a
    /// connection to each that is online.
    fn look(&mut self) {
        self.changed.mark_unchanged();
        let ways: HashMap<String, Way> = self.group.ways().into_iter().collect();
        let gone: Vec<String> = self
            .links
            .iter()
            .filter(|(node, links)| {
                let way = ways.get(*node);
                way.is_none_or(|way| way.serial != links.way.serial)
            })
            .map(|(node, _)| node.clone())
            .collect();
        for node in gone {
            self.end_all(&node);
        }
        let mut nodes = self.group.nodes(self.rights, self.through.view_only);
        for row in &mut nodes {
            if row["node"]
                .as_str()
                .is_some_and(|node| self.broken.contains(node))
            {
                row["status"] = json!(Why::Offline.word());
                (row["home"], row["caps"]) = (Value::Null, json!([]));
            }
        }
        if nodes != self.told {
            let event = json!({ "ev": "nodes", "nodes": nodes });
            self.ready.push_back(event.to_string().into());
            self.told = nodes;
        }
        for (node, way) in ways {
            if !self.links.contains_key(&node) && !self.broken.contains(&node) {
                let main = self.open(&node, &way, false);
                let files = None;
                self.links.insert(node, Links { way, main, files });
            }
        }
    }

    fn open(&mut self, node: &str, way: &Way, files: bool) -> Link {
        self.made += 1;
        let (to, mut from) = way.to.open(self.through.clone(), files, self.turns.clone());
        let (heard, node, of) = (self.heard.0.clone(), node.to_string(), self.made);
        let reads = tokio::spawn(async move {
            // That it is there, and that it ends, is said with `nodes`.
            let mut hello = !files;
            while let Some(Answer { line, held, turn }) = from.pass_on().await {
                if std::mem::take(&mut hello) || Guest::is_goodbye(&line) {
                    continue;
                }
                // Another computer is not trusted to say only what it should.
                let read = if line.len() > LONG {
                    let node = node.clone();
                    let read = tokio::task::spawn_blocking(move || with_node(line, &node));
                    read.await.ok().flatten()
                } else {
                    with_node(line, &node)
                };
                let Some((line, said)) = read else {
                    break;
                };
                if files && said == Said::More {
                    continue;
                }
                let node = node.clone();
                let line = Some((Answer { line, held, turn }, said));
                if heard.send(Heard { node, of, line }).await.is_err() {
                    return;
                }
            }
            let line = None;
            let _ = heard.send(Heard { node, of, line }).await;
        });
        Link {
            id: of,
            to,
            asked: Vec::new(),
            used: Instant::now(),
            reads,
        }
    }

    fn take(&mut self, Heard { node, of, line }: Heard) {
        let Some(links) = self.links.get_mut(&node) else {
            return;
        };
        // Of a connection that was ended here meanwhile: too late.
        let Some(link) = links.with(of) else {
            return;
        };
        if let Some((line, said)) = line {
            match said {
                Said::Answer(rid) => {
                    link.asked.retain(|asked| *asked != Asked::Rpc(rid.clone()));
                    link.used = Instant::now();
                }
                // Not one that the client has sent.
                Said::Pong if of != links.main.id => return links.chat_has_it(),
                _ => {}
            }
            return self.ready.push_back(line);
        }
        if let Some(files) = links.files.take_if(|files| files.id == of) {
            // The next request makes another one.
            return self.end(&node, files);
        }
        self.end_all(&node);
        self.broken.insert(node);
        self.again = Instant::now() + AGAIN_AFTER;
        self.look();
    }

    fn end_all(&mut self, node: &str) {
        if let Some(links) = self.links.remove(node) {
            self.end(node, links.main);
            if let Some(files) = links.files {
                self.end(node, files);
            }
        }
    }

    /// A connection to `node` is over: nobody waits for an answer in vain.
    fn end(&mut self, node: &str, mut link: Link) {
        for asked in std::mem::take(&mut link.asked) {
            let req = match asked {
                Asked::Rpc(rid) => json!({ "op": "rpc", "rid": rid }),
                Asked::Chat { cid, .. } if !cid.is_string() => continue,
                Asked::Chat { id, cid } => json!({ "op": "ui_send", "id": id, "cid": cid }),
            };
            self.ready
                .push_back(refusal(node, &req, Why::Offline).into());
        }
    }

    /// Hand a request to `node`: `text`, of which `about` says the small things.
    /// `Err`: what the client is told instead.
    pub async fn pass_on(
        &mut self,
        node: &str,
        about: &Value,
        text: Utf8Bytes,
        room: Room,
    ) -> Result<(), String> {
        if !self.on {
            return Err(refusal(node, about, Why::Unknown));
        }
        let Some(links) = self.links.get(node) else {
            let why = self.group.way(node).err().unwrap_or(Why::Offline);
            return Err(refusal(node, about, why));
        };
        let op = about["op"].as_str().unwrap_or_default();
        let is_large = matches!(room, Room::Taken(_));
        let chat = is_for_a_chat(op) && (is_large || links.is_behind(&about["id"]));
        let files = chat || op == "rpc" && about["cmd"].as_str().is_some_and(is_for_files);
        let link = match &links.files {
            _ if !files => &links.main,
            Some(link) => link,
            None => {
                let link = self.open(node, &links.way.clone(), true);
                let links = self.links.get_mut(node).expect("just looked at");
                links.files.insert(link)
            }
        };
        let (id, to) = (link.id, link.to.clone());
        let offline = || refusal(node, about, Why::Offline);
        let place = self.place(&to).await.ok_or_else(offline)?;
        let link = self.links.get_mut(node).and_then(|links| links.with(id));
        let link = link.ok_or_else(offline)?;
        if op == "rpc" {
            link.asked.push(Asked::Rpc(about["rid"].clone()));
        } else if chat {
            let (id, cid) = (about["id"].clone(), about["cid"].clone());
            link.asked.push(Asked::Chat { id, cid });
        }
        place.send((Ok(Message::Text(text)), room));
        if chat {
            if let Some(place) = self.place(&to).await {
                let ping = Message::Text(r#"{"op":"ping"}"#.into());
                place.send((Ok(ping), Room::Little));
            }
        }
        Ok(())
    }

    /// Room for one more on the way to a Member. It may be waiting for this client to
    /// read before it reads on itself.
    async fn place<'a>(
        &mut self,
        to: &'a mpsc::Sender<Request>,
    ) -> Option<mpsc::Permit<'a, Request>> {
        loop {
            tokio::select! {
                place = to.reserve() => return place.ok(),
                Some(heard) = self.heard.1.recv() => {
                    self.take(heard);
                    // What is behind it may be what the Member waits for.
                    for line in &mut self.ready {
                        (line.held, line.turn) = (None, None);
                    }
                }
            }
        }
    }
}

/// What a client does in a chat. Two of these stay in their order.
fn is_for_a_chat(op: &str) -> bool {
    matches!(
        op,
        "ui_send" | "ui_allow" | "ui_deny" | "ui_interrupt" | "ui_mode" | "ui_model" | "ui_effort"
    )
}

/// Whether what it asks for, or the answer, can be large. What happens to a file
/// that is watched comes to the connection that asked, with everything else.
fn is_for_files(cmd: &str) -> bool {
    Files::knows(cmd) && !matches!(cmd, "fs_watch" | "fs_unwatch")
}

/// What a message of a Member is.
#[derive(Debug, PartialEq)]
enum Said {
    /// To the `rpc` with this `rid`.
    Answer(Value),
    Pong,
    More,
}

/// A message with `node` added, which counts also when there is one already. `None`:
/// it is no message, that is no object with something in it.
fn with_node(mut line: String, node: &str) -> Option<(String, Said)> {
    let mut all = serde_json::Deserializer::from_str(&line);
    let said = all.deserialize_map(Read).ok()?;
    all.end().ok()?;
    line.truncate(line.rfind('}')?);
    line += &format!(",\"node\":{}}}", json!(node));
    Some((line, said))
}

/// Reads what [`with_node`] has to know, and keeps nothing else.
struct Read;

impl<'de> Visitor<'de> for Read {
    type Value = Said;

    fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("a message")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Said, A::Error> {
        let (mut some, mut ev, mut rid) = (false, Value::Null, Value::Null);
        while let Some(name) = map.next_key::<String>()? {
            some = true;
            match name.as_str() {
                "ev" => ev = map.next_value()?,
                "rid" => rid = map.next_value()?,
                _ => drop(map.next_value::<IgnoredAny>()?),
            }
        }
        if !some {
            return Err(serde::de::Error::custom("nothing is said"));
        }
        Ok(match ev.as_str() {
            Some("rpc_result") => Said::Answer(rid),
            Some("pong") => Said::Pong,
            _ => Said::More,
        })
    }
}

fn no_rpc(node: &str, rid: &Value, why: Why) -> String {
    json!({
        "ev": "rpc_result", "rid": rid, "ok": false, "error": why.text(), "why": why.word(), "node": node,
    })
    .to_string()
}

/// What a client is told of a request that cannot go to `node`.
pub fn refusal(node: &str, req: &Value, why: Why) -> String {
    match req["op"].as_str() {
        Some("rpc") => no_rpc(node, &req["rid"], why),
        Some("ui_send") if req["cid"].is_string() => json!({
            "ev": "ui_ack", "id": req["id"], "cid": req["cid"], "ok": false, "why": why.word(), "node": node,
        })
        .to_string(),
        _ => json!({
            "ev": "error", "op": req["op"], "id": req["id"], "msg": why.text(), "why": why.word(), "node": node,
        })
        .to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::group::{About, Fetched, Online, Reach};
    use crate::outbox::{outbox, Outbox};
    use crate::remote::bridge;
    use crate::remote::web::Line;
    use std::sync::Mutex;
    use std::time::Duration;

    const THERE: &str = "fedcba9876543210";

    /// The other end of a connection to the Member, and whether it is for files.
    type Far = (mpsc::Receiver<Request>, Outbox, bool);

    /// Every connection that is made to the Member.
    #[derive(Clone, Default)]
    struct Made(Arc<Mutex<Vec<Far>>>);

    impl Made {
        fn last(&self) -> Far {
            self.0.lock().unwrap().pop().expect("a connection")
        }

        fn are(&self, files: &[bool]) {
            let all = self.0.lock().unwrap();
            assert!(all.iter().map(|far| far.2).eq(files.iter().copied()));
        }
    }

    impl Reach for Made {
        fn open(&self, _: Through, files: bool, _: Turns) -> Line {
            let ((to, its), (back, from)) = (mpsc::channel(1), outbox());
            self.0.lock().unwrap().push((its, back, files));
            (to, from)
        }

        fn fetch(&self, _: Through, _: Value) -> Fetched {
            unreachable!("not for a WebSocket")
        }
    }

    /// A group with one Member, and a client that watches.
    fn start(name: &str) -> (Arc<Group>, Nodes, Made) {
        let path = crate::home::of_a_test(&format!("nodes-{name}")).join("group.json");
        let (group, _) = Group::load("00".into(), &["nodes"], path, bridge::without_sessions());
        group.add(&format!("{THERE:0<64}"), "Server", About::this_computer());
        let through = Through {
            page: false,
            view_only: false,
            desktop: false,
            by: "Phone".into(),
        };
        let mut nodes = Nodes::new(group.clone(), For::Full, through);
        let made = Made::default();
        come_online(&group, &made);
        nodes.watch(true);
        (group, nodes, made)
    }

    fn come_online(group: &Group, made: &Made) {
        let online = Online {
            about: About::this_computer(),
            called: None,
            home: None,
            groups: vec!["limits"],
            view: false,
            latency_ms: 1,
            to: Arc::new(made.clone()),
        };
        group.connected(THERE, online);
    }

    async fn next(nodes: &mut Nodes) -> Value {
        let line = tokio::time::timeout(Duration::from_secs(5), nodes.next()).await;
        serde_json::from_str(&line.expect("a line")).unwrap()
    }

    async fn say(far: &Far, line: Value) {
        far.1.send(line.to_string()).await.unwrap();
    }

    async fn heard(far: &mut Far) -> Value {
        match far.0.recv().await {
            Some((Ok(Message::Text(text)), _)) => serde_json::from_str(&text).unwrap(),
            other => panic!("{other:?}"),
        }
    }

    fn rpc(rid: u64) -> Value {
        json!({ "op": "rpc", "rid": rid, "cmd": "limits", "args": {} })
    }

    async fn ask(nodes: &mut Nodes, req: &Value) -> Result<(), String> {
        let text = req.to_string().into();
        nodes.pass_on(THERE, req, text, Room::Little).await
    }

    #[tokio::test]
    async fn what_comes_from_a_member_says_so() {
        let (_group, mut nodes, made) = start("says");
        assert_eq!(next(&mut nodes).await["nodes"][1]["status"], "online");
        let mut far = made.last();
        say(&far, json!({ "ev": "hello", "home": "/x" })).await;
        say(&far, json!({ "ev": "sessions", "sessions": [] })).await;
        assert_eq!(
            next(&mut nodes).await,
            json!({ "ev": "sessions", "sessions": [], "node": THERE })
        );
        ask(&mut nodes, &rpc(1)).await.unwrap();
        assert_eq!(heard(&mut far).await, rpc(1));
        say(&far, json!({ "ev": "rpc_result", "rid": 1, "ok": true })).await;
        assert_eq!(next(&mut nodes).await["node"], THERE);
        // Its engine ends: that is said by the list, not as if it were ours.
        say(&far, json!({ "ev": "engine", "stops": true })).await;
        say(&far, json!({ "ev": "pong" })).await;
        assert_eq!(next(&mut nodes).await["ev"], "pong");
    }

    #[tokio::test]
    async fn nobody_waits_for_a_member_that_went() {
        let (group, mut nodes, made) = start("went");
        next(&mut nodes).await;
        let mut far = made.last();
        say(&far, json!({ "ev": "hello" })).await;
        for rid in [1, 2] {
            ask(&mut nodes, &rpc(rid)).await.unwrap();
            heard(&mut far).await;
        }
        say(&far, json!({ "ev": "rpc_result", "rid": 1, "ok": true })).await;
        assert_eq!(next(&mut nodes).await["rid"], 1);
        group.lost(THERE, None, false);
        let no = next(&mut nodes).await;
        assert_eq!((&no["rid"], &no["why"]), (&json!(2), &json!("offline")));
        assert_eq!(next(&mut nodes).await["nodes"][1]["status"], "offline");
        let no = ask(&mut nodes, &rpc(3)).await.unwrap_err();
        assert!(no.contains("\"why\":\"offline\"") && no.contains("\"rid\":3"));

        // Back again: another connection, and nothing is left of the old one.
        come_online(&group, &made);
        assert_eq!(next(&mut nodes).await["nodes"][1]["status"], "online");
        made.are(&[false]);
        nodes.watch(false);
        let nothing = tokio::time::timeout(Duration::from_millis(50), nodes.next());
        assert!(nothing.await.is_err());
        assert!(ask(&mut nodes, &rpc(4)).await.is_err());
    }

    #[test]
    fn what_is_no_message_is_not_passed_on() {
        let with = |line: &str| with_node(line.into(), "ab");
        let (line, said) = with("{\"ev\":\"x\",\"rid\":3} \n").unwrap();
        assert_eq!(line, "{\"ev\":\"x\",\"rid\":3,\"node\":\"ab\"}");
        assert_eq!(said, Said::More);
        let (_, said) = with(r#"{"a":[{"rid":1}],"rid":2,"ev":"rpc_result"}"#).unwrap();
        assert_eq!(said, Said::Answer(json!(2)));
        assert_eq!(with(r#"{"ev":"pong"}"#).unwrap().1, Said::Pong);
        let (twice, _) = with("{\"node\":\"cd\"}").unwrap();
        let twice: Value = serde_json::from_str(&twice).unwrap();
        assert_eq!(twice["node"], "ab", "it cannot speak for another one");
        for bad in [
            "",
            "{}",
            "[1]",
            "7",
            "{\"ev\":}",
            "{\"a\":1}{\"b\":2}",
            "{\"a\":1",
        ] {
            assert_eq!(with(bad), None, "{bad}");
        }
    }

    /// A large file on its way holds nothing up, and what comes with it that is
    /// no answer is not for the client.
    #[tokio::test]
    async fn files_have_a_connection_of_their_own() {
        let (_group, mut nodes, made) = start("files");
        next(&mut nodes).await;
        let mut far = made.last();
        say(&far, json!({ "ev": "hello" })).await;
        let file = |rid| json!({ "op": "rpc", "rid": rid, "cmd": "read_file" });
        ask(&mut nodes, &file(1)).await.unwrap();
        // There is room for one. It has not come for it, and nobody minds.
        for op in ["input", "input", "ping"] {
            let typed = json!({ "op": op, "id": "t1" });
            ask(&mut nodes, &typed).await.unwrap();
            assert_eq!(heard(&mut far).await, typed);
        }
        ask(
            &mut nodes,
            &json!({ "op": "rpc", "rid": 2, "cmd": "fs_watch" }),
        )
        .await
        .unwrap();
        assert_eq!(heard(&mut far).await["rid"], 2);
        made.are(&[true]);
        let mut files = made.last();
        assert_eq!(heard(&mut files).await, file(1));
        say(&files, json!({ "ev": "sessions", "sessions": [] })).await;
        let whole = "x".repeat(2 * LONG);
        let answer = json!({ "ev": "rpc_result", "rid": 1, "result": whole });
        say(&files, answer).await;
        let got = next(&mut nodes).await;
        assert_eq!(
            (&got["rid"], &got["node"], &got["result"]),
            (&json!(1), &json!(THERE), &json!(whole))
        );

        // It breaks: only who waits for a file hears of it.
        ask(&mut nodes, &file(3)).await.unwrap();
        drop(files);
        let no = next(&mut nodes).await;
        assert_eq!((&no["rid"], &no["why"]), (&json!(3), &json!("offline")));
        say(&far, json!({ "ev": "pong" })).await;
        assert_eq!(next(&mut nodes).await["ev"], "pong");
        ask(&mut nodes, &file(4)).await.unwrap();
        made.are(&[true]);

        // It is kept while someone waits, and a while longer.
        let link = |nodes: &mut Nodes| {
            let files = nodes.links.get_mut(THERE).unwrap().files.as_mut();
            files.map(|link| link.used -= FILES_FOR).is_some()
        };
        assert!(link(&mut nodes));
        let nothing = Duration::from_millis(50);
        let waits = tokio::time::timeout(nothing, nodes.next()).await;
        assert!(waits.is_err() && link(&mut nodes));
        let files = made.last();
        say(&files, json!({ "ev": "rpc_result", "rid": 4 })).await;
        assert_eq!(next(&mut nodes).await["rid"], 4);
        assert!(link(&mut nodes));
        let waits = tokio::time::timeout(nothing, nodes.next()).await;
        assert!(waits.is_err() && !link(&mut nodes));
        assert!(files.1.send("late".to_string()).await.is_err());
    }

    /// A message with pictures is as large as a file. What the person does in that
    /// chat next does not overtake it, and typing does not wait for it.
    #[tokio::test]
    async fn a_message_with_pictures_goes_beside_the_files() {
        let (_group, mut nodes, made) = start("pictures");
        next(&mut nodes).await;
        let mut far = made.last();
        say(&far, json!({ "ev": "hello" })).await;
        let send = |chat: &str, cid| json!({ "op": "ui_send", "id": chat, "cid": cid });
        let (one, two) = (send("c1", "m-1"), send("c1", "m-2"));
        // Small, and the only one: with everything else.
        ask(&mut nodes, &two).await.unwrap();
        assert_eq!(heard(&mut far).await, two);
        made.are(&[]);
        let room = crate::ws::room(300 * 1024).await;
        let (node, text) = (THERE, one.to_string().into());
        // The Member takes in one at a time.
        let its = tokio::spawn({
            let made = made.clone();
            async move {
                while made.0.lock().unwrap().is_empty() {
                    tokio::task::yield_now().await;
                }
                let mut files = made.last();
                assert!(files.2);
                let mut all = Vec::new();
                for _ in 0..4 {
                    all.push(heard(&mut files).await);
                }
                (files, all)
            }
        });
        nodes.pass_on(node, &one, text, room).await.unwrap();
        for op in [json!({ "op": "input", "id": "t1" }), send("c2", "m-3")] {
            ask(&mut nodes, &op).await.unwrap();
            assert_eq!(heard(&mut far).await, op);
        }
        ask(&mut nodes, &two).await.unwrap();
        let (files, all) = its.await.unwrap();
        let ping = json!({ "op": "ping" });
        assert_eq!(all, [one, ping.clone(), two.clone(), ping]);

        // Both were taken: the next one goes as ever. The client has sent no `ping`.
        for _ in 0..2 {
            say(&files, json!({ "ev": "pong" })).await;
        }
        say(&files, json!({ "ev": "rpc_result", "rid": 1 })).await;
        assert_eq!(next(&mut nodes).await["rid"], 1);
        ask(&mut nodes, &two).await.unwrap();
        assert_eq!(heard(&mut far).await, two);

        // Of one that it did not take before it broke the client hears.
        let its = tokio::spawn(async move {
            let mut files = files;
            assert_eq!(heard(&mut files).await["cid"], "m-2");
            heard(&mut files).await;
        });
        let room = crate::ws::room(300 * 1024).await;
        let text = two.to_string().into();
        nodes.pass_on(node, &two, text, room).await.unwrap();
        its.await.unwrap();
        let no = json!({ "ev": "ui_ack", "id": "c1", "cid": "m-2", "ok": false, "why": "offline", "node": THERE });
        assert_eq!(next(&mut nodes).await, no);
    }

    /// Only this client's connection to it breaks: it cannot go on where it was.
    #[tokio::test]
    async fn a_connection_that_breaks_is_made_again() {
        let (_group, mut nodes, made) = start("breaks");
        next(&mut nodes).await;
        drop(made.last());
        let row = next(&mut nodes).await["nodes"][1].clone();
        assert_eq!(
            (&row["status"], &row["caps"]),
            (&json!("offline"), &json!([]))
        );
        assert!(ask(&mut nodes, &rpc(1)).await.is_err());
        made.are(&[]);
        assert_eq!(next(&mut nodes).await["nodes"][1]["status"], "online");
        let far = made.last();
        say(&far, json!({ "ev": "hello" })).await;
        say(&far, json!({ "ev": "pong" })).await;
        assert_eq!(next(&mut nodes).await["ev"], "pong");
    }

    /// A client that sends a lot before it reads, to a Member that answers each:
    /// neither may wait for the other for ever.
    #[tokio::test]
    async fn a_client_that_sends_and_sends_gets_every_answer() {
        const MANY: u64 = 500;
        let (_group, mut nodes, made) = start("many");
        next(&mut nodes).await;
        let mut far = made.last();
        tokio::spawn(async move {
            say(&far, json!({ "ev": "hello" })).await;
            for _ in 0..MANY {
                let rid = heard(&mut far).await["rid"].clone();
                say(&far, json!({ "ev": "rpc_result", "rid": rid })).await;
            }
            std::future::pending::<()>().await;
        });
        for rid in 0..MANY {
            let req = rpc(rid);
            let sent = ask(&mut nodes, &req);
            let sent = tokio::time::timeout(Duration::from_secs(5), sent).await;
            sent.expect("stuck").unwrap();
        }
        for rid in 0..MANY {
            assert_eq!(next(&mut nodes).await["rid"], rid);
        }
        assert!(nodes.links[THERE].main.asked.is_empty());
        made.are(&[]);
    }
}
