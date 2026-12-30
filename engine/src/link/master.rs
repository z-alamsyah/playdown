//! The Master's end: computers that come in at its port.

use super::*;
use crate::api::Api;
use crate::group::{About, Called, Fetched, Group, Online, Reach, Through};
use crate::key::Key;
use crate::outbox::{passage, Turns};
use crate::remote::web::{Line as Connection, ANSWER_WITHIN};
use std::collections::HashMap;
use std::future::Future;
use std::sync::{Arc, Mutex};
use std::time::Instant;
use tokio::sync::{oneshot, Semaphore};

/// Computers that are being asked who they are.
const STRANGERS: usize = 16;

pub struct Computers {
    key: Arc<Key>,
    api: Arc<Api>,
    group: Arc<Group>,
    strangers: Semaphore,
    /// The connections that a Member was asked for, by the secret it has to
    /// come with.
    asked: Mutex<HashMap<String, (String, oneshot::Sender<Wire>)>>,
}

impl Computers {
    pub fn new(key: Arc<Key>, api: Arc<Api>, group: Arc<Group>) -> Arc<Computers> {
        Arc::new(Computers {
            key,
            api,
            group,
            strangers: Semaphore::new(STRANGERS),
            asked: Mutex::default(),
        })
    }

    /// Someone speaks TLS at the port. Ends with that connection.
    pub async fn come_in(self: Arc<Self>, stream: impl Io + 'static) {
        let Ok(room) = self.strangers.try_acquire() else {
            return;
        };
        let who = async {
            let (tls, key) = self.key.accept(stream).await.ok()?;
            let node = self.group.member_with(&key);
            let mut wire = wire(tls, Role::Server).await;
            let first = hear(&mut wire).await?;
            Some((wire, key, node, first))
        };
        let who = tokio::time::timeout(ANSWERS_WITHIN, who).await;
        drop(room);
        let Ok(Some((wire, key, node, first))) = who else {
            return;
        };
        match (node, &first["join"], &first["member"], &first["line"]) {
            (_, join @ Value::Object(_), _, _) => self.join(wire, &key, join).await,
            (Some(node), _, member @ Value::Object(_), _) => self.member(wire, &node, member).await,
            (Some(node), _, _, Value::String(line)) => self.line(wire, &node, line),
            // It does not know yet that it was taken out.
            _ => end(wire, no("removed")).await,
        }
    }

    /// A computer wants to belong to this one.
    async fn join(&self, mut wire: Wire, key: &str, join: &Value) {
        let control = &self.api.control;
        if join["v"] != VERSION {
            return end(wire, no("update")).await;
        }
        let Some(open) = control.window_of(text(join, "code")) else {
            return end(wire, no("code")).await;
        };
        let code = crate::remote::pairing::plain(&open.app_code);
        let (its_seal, ours) = (text(join, "seal").to_string(), secret());
        let us = json!({ "name": self.group.called().name, "seal": sealed("master", &ours) });
        if say(&mut wire, us).await.is_err() {
            return;
        }
        let Some(its) = hear_soon(&mut wire).await else {
            return;
        };
        let its = text(&its, "secret");
        if sealed("joins", its) != its_seal {
            return;
        }
        let confirm = digits(&code, [&self.key.fingerprint, key], [&ours, its]);
        let name = text(join, "name");
        let about = About::read(&join["about"]);
        let asks = self.group.asks(key, name, &about.platform, &confirm);
        let (req, answer) = match asks {
            Ok(asks) => asks,
            Err(why) => return end(wire, no(why)).await,
        };
        // However this ends, nobody is asked about it any more.
        let request = Request(&self.group, req);
        if say(&mut wire, json!({ "secret": ours })).await.is_err() {
            return;
        }
        let closed = async {
            while !control.pairing.is_over(open.serial) {
                tokio::time::sleep(Duration::from_millis(250)).await;
            }
        };
        let how = tokio::select! {
            answer = answer => if answer == Ok(true) { "approved" } else { "denied" },
            () = closed => "cancelled",
            () = tokio::time::sleep(ANSWER_WITHIN) => "timeout",
            // It has nothing more to say: it gave up.
            _ = hear(&mut wire) => "left",
        };
        if how != "approved" {
            request.ends(how);
            let why = if how == "timeout" { how } else { "denied" };
            return end(wire, no(why)).await;
        }
        // It is a Member once it knows that it is.
        let welcome = json!({ "yes": self.welcome() });
        let done = say(&mut wire, welcome).await.is_ok();
        let done = done
            && hear_soon(&mut wire)
                .await
                .is_some_and(|said| said["done"] == true);
        if !done {
            return request.ends("left");
        }
        request.ends("approved");
        self.group.add(key, name, about);
    }

    /// What a Member keeps of its Master.
    fn welcome(&self) -> Value {
        let reach = self.api.control.reach();
        let here = reach.as_array().into_iter().flatten();
        // Not the address for browsers: someone else ends the encryption there.
        let here = here.filter(|row| row["kind"] == "tailscale");
        let addrs: Vec<&Value> = here.map(|row| &row["addr"]).collect();
        json!({ "name": self.group.called().name, "addrs": addrs })
    }

    /// Member `node` is online, for as long as this connection is there.
    async fn member(self: Arc<Self>, mut wire: Wire, node: &str, hello: &Value) {
        if hello["v"] != VERSION {
            self.group.lost(node, None, true);
            return end(wire, no("update")).await;
        }
        let (asks, mut asked) = mpsc::unbounded_channel::<Value>();
        let online = |hello: &Value, latency_ms: u64| {
            let to = Arc::new(Calls {
                computers: self.clone(),
                node: node.to_string(),
                asks: asks.clone(),
            });
            Online {
                about: About::read(&hello["about"]),
                called: Called::read(&hello["called"]),
                home: hello["home"].as_str().map(str::to_string),
                groups: crate::api::known(&hello["groups"]),
                view: hello["view"] == true,
                latency_ms,
                to,
            }
        };
        let Some(mut latency) = far(&mut wire).await else {
            return;
        };
        let mut name = self.group.called().name;
        if say(&mut wire, json!({ "welcome": self.welcome() }))
            .await
            .is_err()
        {
            return;
        }
        // The last name of it that it told, or was told.
        let mut told = Called::read(&hello["called"]).unwrap_or_default().at;
        let Some(serial) = self.group.connected(node, online(hello, latency)) else {
            return end(wire, no("removed")).await;
        };
        let mut there = There(&self.group, node, serial);
        let mut changed = self.group.watch();
        let mut ping = tokio::time::interval(PING_EVERY);
        let (mut heard, mut pinged) = (Instant::now(), Instant::now());
        loop {
            let mut news = Vec::new();
            let called = self.group.called_here(node);
            if let Some(called) = called.filter(|called| called.at > told) {
                told = called.at;
                news.push(json!({ "called": called.say() }));
            }
            let own = self.group.called().name;
            if own != name {
                name = own;
                news.push(json!({ "welcome": self.welcome() }));
            }
            for line in news {
                if say(&mut wire, line).await.is_err() {
                    return;
                }
            }
            tokio::select! {
                message = wire.next() => {
                    heard = Instant::now();
                    let said: Value = match message {
                        Some(Ok(Message::Text(text))) => serde_json::from_str(&text).unwrap_or_default(),
                        Some(Ok(Message::Pong(_))) => {
                            latency = pinged.elapsed().as_millis() as u64;
                            self.group.is_away(node, latency);
                            continue;
                        }
                        Some(Ok(Message::Ping(_))) => continue,
                        _ => return,
                    };
                    if let Some(called) = Called::read(&said["called"]) {
                        told = told.max(called.at);
                        self.group.is_called(node, Some(called));
                        continue;
                    }
                    match (&said["member"], &said["bye"]) {
                        // What it lets its Master do is different now.
                        (hello @ Value::Object(_), _) => {
                            match self.group.connected(node, online(hello, latency)) {
                                Some(serial) => there.2 = serial,
                                None => return,
                            }
                        }
                        (_, Value::String(bye)) if bye == "left" => return self.group.left(node),
                        _ => return crate::log::line(&format!("[group] {node} said what no Member says")),
                    }
                }
                Some(line) = asked.recv() => {
                    if say(&mut wire, line).await.is_err() {
                        return;
                    }
                }
                Ok(()) = changed.changed() => {
                    match self.group.serial_of(node) {
                        None => return end(wire, json!({ "bye": "removed" })).await,
                        // It called again, and that connection counts now.
                        Some(now) if now != there.2 => return,
                        Some(_) => {}
                    }
                }
                _ = ping.tick() => {
                    pinged = Instant::now();
                    let ping = wire.send(Message::Ping(Bytes::new()));
                    let sent = tokio::time::timeout(ANSWERS_WITHIN, ping).await;
                    if heard.elapsed() > GONE_AFTER || !matches!(sent, Ok(Ok(()))) {
                        return;
                    }
                }
            }
        }
    }

    /// The Member comes for a client.
    fn line(&self, wire: Wire, node: &str, id: &str) {
        let mut asked = self.asked.lock().unwrap();
        if asked.get(id).is_some_and(|(of, _)| of == node) {
            if let Some((_, comes)) = asked.remove(id) {
                let _ = comes.send(wire);
            }
        }
    }
}

/// Asks a Member that is online for connections.
struct Calls {
    computers: Arc<Computers>,
    node: String,
    asks: mpsc::UnboundedSender<Value>,
}

impl Calls {
    /// `None`: the Member does not come for it in time.
    fn call(
        &self,
        through: Through,
        what: &str,
        of: Value,
    ) -> impl Future<Output = Option<Wire>> + Send + 'static {
        let (id, (comes, came)) = (secret(), oneshot::channel());
        let computers = self.computers.clone();
        let asked = (self.node.clone(), comes);
        computers.asked.lock().unwrap().insert(id.clone(), asked);
        let mut open = json!({
            "line": id,
            "page": through.page,
            "view_only": through.view_only,
            "desktop": through.desktop,
            "by": through.by,
        });
        open[what] = of;
        let _ = self.asks.send(json!({ "open": open }));
        async move {
            let came = tokio::time::timeout(ANSWERS_WITHIN, came).await;
            computers.asked.lock().unwrap().remove(&id);
            came.ok()?.ok()
        }
    }
}

impl Reach for Calls {
    /// It is there at once, and ends when the Member does not come for it.
    fn open(&self, through: Through, files: bool, turns: Turns) -> Connection {
        let came = self.call(through, "files", files.into());
        let ((to, says), (hears, from)) = (mpsc::channel(256), passage((!files).then_some(turns)));
        tokio::spawn(async move {
            if let Some(wire) = came.await {
                carry(wire, says, hears).await;
            }
        });
        (to, from)
    }

    fn fetch(&self, through: Through, what: Value) -> Fetched {
        let came = self.call(through, "fetch", what);
        Box::pin(async move { fetch::receive(came.await?).await })
    }
}

/// How many milliseconds a word takes there and back.
async fn far(wire: &mut Wire) -> Option<u64> {
    let since = Instant::now();
    let ping = async {
        wire.send(Message::Ping(Bytes::new())).await.ok()?;
        while !wire.next().await?.ok()?.is_pong() {}
        Some(since.elapsed().as_millis() as u64)
    };
    tokio::time::timeout(ANSWERS_WITHIN, ping).await.ok()?
}

/// A computer that is asking to join. Dropped without a word, it left.
struct Request<'a>(&'a Group, u64);

impl Request<'_> {
    fn ends(self, how: &str) {
        self.0.finish(self.1, how);
    }
}

impl Drop for Request<'_> {
    fn drop(&mut self) {
        // Nothing, when it ended already.
        self.0.finish(self.1, "left");
    }
}

/// A Member that is online: with this it goes offline, also when the port is
/// closed under it.
struct There<'a>(&'a Group, &'a str, u64);

impl Drop for There<'_> {
    fn drop(&mut self) {
        self.0.lost(self.1, Some(self.2), false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::tests::api;
    use crate::home::Home;
    use axum::extract::ws::Message as Connected;

    struct Place {
        computers: Arc<Computers>,
        group: Arc<Group>,
    }

    fn key(name: &str) -> Key {
        let dir = crate::home::of_a_test(&format!("link-{name}"));
        Key::of(&Home::choose(Some(dir), None, false).unwrap()).unwrap()
    }

    fn place(name: &str) -> Place {
        let api = api(&format!("link-{name}"), &["group", "nodes", "terminal"]);
        let group = api.group().unwrap();
        let key = Arc::new(key(&format!("{name}-master")));
        let computers = Computers::new(key, api, group.clone());
        Place { computers, group }
    }

    impl Place {
        /// The computer with this key calls, and says this first.
        async fn call(&self, key: &Key, first: Value) -> Wire {
            let (near, far) = tokio::io::duplex(64 * 1024);
            tokio::spawn(self.computers.clone().come_in(far));
            let (tls, _) = key.connect(near).await.unwrap();
            let mut wire = wire(tls, Role::Client).await;
            say(&mut wire, first).await.unwrap();
            wire
        }

        async fn member(&self, key: &Key) -> Wire {
            let hello = json!({ "v": VERSION, "groups": ["terminal"], "home": "/x" });
            let mut wire = self.call(key, json!({ "member": hello })).await;
            let welcome = hear_soon(&mut wire).await.unwrap();
            assert!(welcome["welcome"].is_object(), "{welcome}");
            while self.group.serial_of(&key.node()) == Some(0) {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
            wire
        }

        fn request(&self) -> Value {
            self.group.ask("state", &json!({})).unwrap()["request"].clone()
        }
    }

    /// The other end has nothing more to say.
    async fn is_over(wire: &mut Wire) -> bool {
        let end = async { while hear(wire).await.is_some() {} };
        tokio::time::timeout(Duration::from_secs(5), end)
            .await
            .is_ok()
    }

    #[tokio::test]
    async fn who_is_not_known_gets_no_further() {
        let (place, stranger) = (place("stranger"), key("stranger"));
        let member = json!({ "member": { "v": VERSION } });
        for (first, why) in [
            (member.clone(), "removed"),
            (json!({ "line": "00" }), "removed"),
            (json!({ "op": "rpc" }), "removed"),
            (
                json!({ "join": { "v": VERSION + 1, "code": "K7Q29XMF" } }),
                "update",
            ),
            (
                json!({ "join": { "v": VERSION, "code": "K7Q29XMF" } }),
                "code",
            ),
        ] {
            let mut wire = place.call(&stranger, first.clone()).await;
            assert_eq!(hear_soon(&mut wire).await, Some(no(why)), "{first}");
            assert!(is_over(&mut wire).await);
        }
        assert_eq!(place.request(), Value::Null);
        // The same once there is a group: it is not that one.
        let known = key("known");
        place
            .group
            .add(&known.fingerprint, "Known", About::this_computer());
        let mut wire = place.call(&stranger, member).await;
        assert_eq!(hear_soon(&mut wire).await, Some(no("removed")));
    }

    /// Whoever sees the secret of the other side first could choose their own so
    /// that the digits come out right.
    #[tokio::test]
    async fn a_secret_has_to_be_the_one_that_was_sealed() {
        let (place, joins) = (place("sealed"), key("sealed"));
        let control = &place.computers.api.control;
        control.open_pairing();
        let code = control
            .pairing
            .status(crate::remote::devices::now())
            .unwrap()
            .app_code;
        let join = json!({ "join": {
            "v": VERSION, "code": code, "name": "Server", "seal": sealed("joins", "one"),
        }});
        let mut wire = place.call(&joins, join.clone()).await;
        assert!(hear_soon(&mut wire).await.unwrap()["seal"].is_string());
        say(&mut wire, json!({ "secret": "another" }))
            .await
            .unwrap();
        assert_eq!(hear_soon(&mut wire).await, None, "no secret for that");
        assert_eq!(place.request(), Value::Null);

        let mut wire = place.call(&joins, join).await;
        hear_soon(&mut wire).await.unwrap();
        say(&mut wire, json!({ "secret": "one" })).await.unwrap();
        let secret = hear_soon(&mut wire).await.unwrap();
        let keys = [place.computers.key.fingerprint.as_str(), &joins.fingerprint];
        let code = crate::remote::pairing::plain(&code);
        let confirm = digits(&code, keys, [text(&secret, "secret"), "one"]);
        assert_eq!(place.request()["confirm"], confirm);
        // A yes alone makes no Member: it has to be there to hear it.
        let req = place.request()["req"].clone();
        drop(wire);
        let args = json!({ "req": req, "approve": true });
        let _ = place.group.ask("decide", &args);
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert!(place.group.members().is_empty());
        assert_eq!(place.request(), Value::Null);
    }

    #[tokio::test]
    async fn a_member_that_wants_something_of_its_master_is_cut_off() {
        let (place, member) = (place("wants"), key("wants"));
        place
            .group
            .add(&member.fingerprint, "Server", About::this_computer());
        for wants in [
            json!({ "op": "rpc", "rid": 1, "cmd": "group_state", "args": {} }),
            json!({ "open": { "line": "00" } }),
            json!({ "join": {} }),
            json!([]),
        ] {
            let mut wire = place.member(&member).await;
            say(&mut wire, wants.clone()).await.unwrap();
            assert!(is_over(&mut wire).await, "{wants}");
            assert_eq!(place.group.serial_of(&member.node()), Some(0));
        }
        // It calls twice: the later one counts.
        let mut first = place.member(&member).await;
        let before = place.group.serial_of(&member.node());
        let second = place.member(&member).await;
        assert!(is_over(&mut first).await);
        assert_ne!(place.group.serial_of(&member.node()), before);
        assert_ne!(place.group.serial_of(&member.node()), Some(0));
        // And it is told when it is taken out.
        let args = json!({ "node": member.node() });
        place.group.ask("remove", &args).unwrap();
        let mut second = second;
        assert_eq!(
            hear_soon(&mut second).await,
            Some(json!({ "bye": "removed" }))
        );
    }

    #[tokio::test]
    async fn a_line_is_for_the_member_that_it_was_asked_of() {
        let (place, one, two) = (place("line"), key("line-one"), key("line-two"));
        for key in [&one, &two] {
            place
                .group
                .add(&key.fingerprint, "Server", About::this_computer());
        }
        let (mut wire, _two) = (place.member(&one).await, place.member(&two).await);
        let ways: HashMap<_, _> = place.group.ways().into_iter().collect();
        let through = Through {
            page: false,
            view_only: true,
            desktop: false,
            by: "Phone".into(),
        };
        let (to, mut from) = ways[&one.node()].to.open(through, false, Turns::default());
        let open = hear_soon(&mut wire).await.unwrap()["open"].clone();
        assert_eq!(
            (&open["view_only"], &open["page"]),
            (&json!(true), &json!(false))
        );
        let line = json!({ "line": open["line"] });
        let mut other = place.call(&two, line.clone()).await;
        assert!(is_over(&mut other).await);
        let mut its = place.call(&one, line.clone()).await;
        say(&mut its, json!({ "ev": "hello" })).await.unwrap();
        let hello = from.pass_on().await.unwrap();
        assert_eq!(&*hello, r#"{"ev":"hello"}"#);
        to.send((
            Ok(Connected::Text("{\"op\":\"ping\"}".into())),
            Room::Little,
        ))
        .await
        .unwrap();
        assert_eq!(hear_soon(&mut its).await, Some(json!({ "op": "ping" })));
        // Good for one connection.
        let mut again = place.call(&one, line).await;
        assert!(is_over(&mut again).await);
        drop((to, from));
        assert!(is_over(&mut its).await);
        assert!(place.computers.asked.lock().unwrap().is_empty());
    }
}
