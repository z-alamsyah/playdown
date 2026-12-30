//! The Members of a Master, for one of its clients (CONTRACT.md, K6.5). With
//! `nodes_watch` that client has a connection of its own to each Member that is
//! online. What it sends with a `node` goes there, what comes from there gets
//! the `node`, and nothing in between looks inside.

use crate::api::{For, Guest};
use crate::group::{Group, Through, Way, Why};
use axum::extract::ws::Message;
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

/// A line from the connection to a Member; `None`: it ended.
type Heard = (String, u64, Option<String>);

/// The connection to one Member. Dropping it ends it.
struct Link {
    serial: u64,
    to: mpsc::Sender<crate::ws::Heard>,
    /// The `rid` of every `rpc` it has not answered.
    asked: Vec<Value>,
    reads: JoinHandle<()>,
}

impl Drop for Link {
    fn drop(&mut self) {
        self.reads.abort();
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
    links: HashMap<String, Link>,
    /// Members whose connection broke, though they are online, and until when
    /// they are left alone. For this client they are offline.
    broken: HashSet<String>,
    again: Instant,
    heard: (mpsc::Sender<Heard>, mpsc::Receiver<Heard>),
    /// What the client is still to get.
    ready: VecDeque<String>,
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
            broken: HashSet::new(),
            again: Instant::now(),
            heard: mpsc::channel(WAITING),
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
    pub async fn next(&mut self) -> String {
        loop {
            if let Some(line) = self.ready.pop_front() {
                return line;
            }
            tokio::select! {
                Ok(()) = self.changed.changed(), if self.on => self.look(),
                Some(heard) = self.heard.1.recv() => self.take(heard),
                () = sleep_until(self.again), if !self.broken.is_empty() => {
                    self.broken.clear();
                    self.look();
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
            .filter(|(node, link)| ways.get(*node).is_none_or(|way| way.serial != link.serial))
            .map(|(node, _)| node.clone())
            .collect();
        for node in gone {
            self.end(&node);
        }
        let mut nodes = self.group.nodes(self.rights);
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
            self.ready.push_back(event.to_string());
            self.told = nodes;
        }
        for (node, way) in ways {
            if !self.links.contains_key(&node) && !self.broken.contains(&node) {
                let link = self.open(&node, &way);
                self.links.insert(node, link);
            }
        }
    }

    fn open(&self, node: &str, way: &Way) -> Link {
        let (to, mut from) = (way.open)(self.through.clone());
        let (heard, node, serial) = (self.heard.0.clone(), node.to_string(), way.serial);
        let reads = tokio::spawn(async move {
            let mut hello = true;
            while let Some(message) = from.recv().await {
                let Message::Text(line) = message else {
                    continue;
                };
                // That it is there, and that it ends, is said with `nodes`.
                if std::mem::take(&mut hello) || Guest::is_goodbye(&line) {
                    continue;
                }
                // Another computer is not trusted to say only what it should.
                let Some(line) = with_node(&line, &node) else {
                    break;
                };
                if heard
                    .send((node.clone(), serial, Some(line)))
                    .await
                    .is_err()
                {
                    return;
                }
            }
            let _ = heard.send((node, serial, None)).await;
        });
        Link {
            serial: way.serial,
            to,
            asked: Vec::new(),
            reads,
        }
    }

    fn take(&mut self, (node, serial, line): Heard) {
        let link = self.links.get_mut(&node);
        // Of a connection that was ended here meanwhile: too late.
        let Some(link) = link.filter(|link| link.serial == serial) else {
            return;
        };
        let Some(line) = line else {
            self.end(&node);
            self.broken.insert(node);
            self.again = Instant::now() + AGAIN_AFTER;
            return self.look();
        };
        if !link.asked.is_empty() {
            if let Some(rid) = answered(&line) {
                link.asked.retain(|asked| *asked != rid);
            }
        }
        self.ready.push_back(line);
    }

    /// The connection to `node` is over: nobody waits for an answer in vain.
    fn end(&mut self, node: &str) {
        if let Some(mut link) = self.links.remove(node) {
            for rid in std::mem::take(&mut link.asked) {
                self.ready.push_back(no_rpc(node, &rid, Why::Offline));
            }
        }
    }

    /// Hand a request to `node`. `Err`: what the client is told instead.
    pub async fn pass_on(&mut self, node: &str, req: &Value) -> Result<(), String> {
        if !self.on {
            return Err(refusal(node, req, Why::Unknown));
        }
        let Some(link) = self.links.get_mut(node) else {
            return Err(refusal(node, req, self.group.why_not(node)));
        };
        let to = link.to.clone();
        // It may be waiting for this client to read before it reads on itself.
        let room = loop {
            tokio::select! {
                room = to.reserve() => break room,
                Some(heard) = self.heard.1.recv() => self.take(heard),
            }
        };
        let (Ok(room), Some(link)) = (room, self.links.get_mut(node)) else {
            return Err(refusal(node, req, Why::Offline));
        };
        if req["op"] == "rpc" {
            link.asked.push(req["rid"].clone());
        }
        let line = Ok(Message::Text(req.to_string().into()));
        room.send((line, crate::ws::Room::Little));
        Ok(())
    }
}

/// The `rid` that an `rpc_result` answers.
fn answered(line: &str) -> Option<Value> {
    if !line.contains("\"ev\":\"rpc_result\"") {
        return None;
    }
    let event: Value = serde_json::from_str(line).ok()?;
    (event["ev"] == "rpc_result").then(|| event["rid"].clone())
}

/// A message with `node` added, which counts also when there is one already.
/// `None`: it is no message, that is no object with something in it.
fn with_node(line: &str, node: &str) -> Option<String> {
    let inside = line.trim().strip_prefix('{')?.strip_suffix('}')?;
    let said = !inside.trim().is_empty();
    if !said || serde_json::from_str::<serde::de::IgnoredAny>(line).is_err() {
        return None;
    }
    Some(format!("{{{inside},\"node\":{}}}", json!(node)))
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
    use crate::group::{About, Online};
    use crate::outbox::{outbox, Outbox};
    use crate::remote::bridge;
    use crate::remote::web::Line;
    use std::sync::Mutex;
    use std::time::Duration;

    const THERE: &str = "fedcba9876543210";

    /// The other end of a connection to the Member.
    type Far = (mpsc::Receiver<crate::ws::Heard>, Outbox);

    /// A group with one Member, a client that watches, and every connection that
    /// is made to the Member.
    fn start(name: &str) -> (Arc<Group>, Nodes, Arc<Mutex<Vec<Far>>>) {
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
        let made = Arc::new(Mutex::new(Vec::new()));
        come_online(&group, &made);
        nodes.watch(true);
        (group, nodes, made)
    }

    fn come_online(group: &Group, made: &Arc<Mutex<Vec<Far>>>) {
        let made = made.clone();
        let open = move |_| -> Line {
            let ((to, its), (back, from)) = (mpsc::channel(1), outbox());
            made.lock().unwrap().push((its, back));
            (to, from)
        };
        let online = Online {
            about: About::this_computer(),
            home: None,
            groups: vec!["limits"],
            view: false,
            latency_ms: 1,
            open: Arc::new(open),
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
        json!({ "op": "rpc", "rid": rid, "cmd": "stat", "args": {} })
    }

    #[tokio::test]
    async fn what_comes_from_a_member_says_so() {
        let (_group, mut nodes, made) = start("says");
        assert_eq!(next(&mut nodes).await["nodes"][1]["status"], "online");
        let mut far = made.lock().unwrap().pop().unwrap();
        say(&far, json!({ "ev": "hello", "home": "/x" })).await;
        say(&far, json!({ "ev": "sessions", "sessions": [] })).await;
        assert_eq!(
            next(&mut nodes).await,
            json!({ "ev": "sessions", "sessions": [], "node": THERE })
        );
        nodes.pass_on(THERE, &rpc(1)).await.unwrap();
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
        let mut far = made.lock().unwrap().pop().unwrap();
        say(&far, json!({ "ev": "hello" })).await;
        for rid in [1, 2] {
            nodes.pass_on(THERE, &rpc(rid)).await.unwrap();
            heard(&mut far).await;
        }
        say(&far, json!({ "ev": "rpc_result", "rid": 1, "ok": true })).await;
        assert_eq!(next(&mut nodes).await["rid"], 1);
        group.lost(THERE, None, false);
        let no = next(&mut nodes).await;
        assert_eq!((&no["rid"], &no["why"]), (&json!(2), &json!("offline")));
        assert_eq!(next(&mut nodes).await["nodes"][1]["status"], "offline");
        let no = nodes.pass_on(THERE, &rpc(3)).await.unwrap_err();
        assert!(no.contains("\"why\":\"offline\"") && no.contains("\"rid\":3"));

        // Back again: another connection, and nothing is left of the old one.
        come_online(&group, &made);
        assert_eq!(next(&mut nodes).await["nodes"][1]["status"], "online");
        assert_eq!(made.lock().unwrap().len(), 1);
        nodes.watch(false);
        let nothing = tokio::time::timeout(Duration::from_millis(50), nodes.next());
        assert!(nothing.await.is_err());
        assert!(nodes.pass_on(THERE, &rpc(4)).await.is_err());
    }

    #[test]
    fn what_is_no_message_is_not_passed_on() {
        let with = |line| with_node(line, "ab");
        assert_eq!(
            with(" {\"ev\":\"x\"}\n").unwrap(),
            "{\"ev\":\"x\",\"node\":\"ab\"}"
        );
        let twice: Value = serde_json::from_str(&with("{\"node\":\"cd\"}").unwrap()).unwrap();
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

    /// Only this client's connection to it breaks: it cannot go on where it was.
    #[tokio::test]
    async fn a_connection_that_breaks_is_made_again() {
        let (_group, mut nodes, made) = start("breaks");
        next(&mut nodes).await;
        drop(made.lock().unwrap().pop());
        let row = next(&mut nodes).await["nodes"][1].clone();
        assert_eq!(
            (&row["status"], &row["caps"]),
            (&json!("offline"), &json!([]))
        );
        assert!(nodes.pass_on(THERE, &rpc(1)).await.is_err());
        assert!(made.lock().unwrap().is_empty());
        assert_eq!(next(&mut nodes).await["nodes"][1]["status"], "online");
        let far = made.lock().unwrap().pop().unwrap();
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
        let mut far = made.lock().unwrap().pop().unwrap();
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
            let sent = nodes.pass_on(THERE, &req);
            let sent = tokio::time::timeout(Duration::from_secs(5), sent).await;
            sent.expect("stuck").unwrap();
        }
        for rid in 0..MANY {
            assert_eq!(next(&mut nodes).await["rid"], rid);
        }
        assert!(nodes.links[THERE].asked.is_empty());
    }
}
