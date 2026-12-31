//! The Member's end: joining a group, and then calling the Master for as long as
//! this computer belongs to it.

use super::*;
use crate::api::Api;
use crate::group::{About, Called, Group, Master, Through, Wanted};
use crate::key::Key;
use crate::remote::devices::clean_name;
use crate::remote::web::{client, fetched, inside, AppState, Who, ANSWER_WITHIN};
use std::sync::Arc;
use std::time::Instant;
use tokio::net::TcpStream;
use tokio::task::{JoinHandle, JoinSet};

/// How long an address may take to answer.
const REACHED_WITHIN: Duration = Duration::from_secs(8);
/// How long it waits before it calls again, and how long at most.
const AGAIN_AFTER: Duration = Duration::from_secs(1);
const AGAIN_AT_MOST: Duration = Duration::from_secs(30);
/// Clients of the Master at once.
const LINES: usize = 64;

#[derive(Clone)]
pub struct Caller {
    pub key: Arc<Key>,
    pub api: Arc<Api>,
    pub group: Arc<Group>,
    /// What a client of the Master gets here.
    pub state: AppState,
}

/// Why a call to a Master came to nothing.
enum No {
    Unreachable,
    /// Someone else is there, or this very computer.
    Other(&'static str),
}

/// How a connection to the Master ended.
enum End {
    /// It is called again. `true`: it was there before.
    Lost(bool),
    /// This computer is no Member any more.
    Over,
}

impl Caller {
    /// Join when someone asks for it, and be a Member while this computer is
    /// one, until the task is aborted.
    pub fn keep(self, mut wants: mpsc::UnboundedReceiver<Wanted>) -> JoinHandle<()> {
        tokio::spawn(async move {
            let mut changed = self.group.watch();
            let (mut joining, mut calls) = (JoinSet::new(), JoinSet::new());
            loop {
                // Not while it joins: the Master does not know it yet.
                if calls.is_empty() && joining.is_empty() && self.group.belongs_to().is_some() {
                    calls.spawn(self.clone().call());
                }
                tokio::select! {
                    Some(wanted) = wants.recv() => {
                        joining.shutdown().await;
                        joining.spawn(self.clone().join(wanted));
                    }
                    Ok(()) = changed.changed() => {}
                    Some(_) = calls.join_next() => {}
                    Some(_) = joining.join_next() => {}
                }
            }
        })
    }

    /// The first of these addresses where the right one answers. `key`: its
    /// fingerprint, if that is known.
    async fn reach(
        &self,
        addrs: &[String],
        key: Option<&str>,
    ) -> Result<(Wire, String, String), No> {
        let mut no = No::Unreachable;
        for addr in addrs {
            let reach = async {
                let stream = TcpStream::connect(crate::port::with_port(addr)).await?;
                stream.set_nodelay(true)?;
                self.key.connect(stream).await
            };
            let Ok(Ok((tls, its))) = tokio::time::timeout(REACHED_WITHIN, reach).await else {
                continue;
            };
            if its == self.key.fingerprint {
                no = No::Other("self");
            } else if key.is_some_and(|key| key != its) {
                no = No::Other("fingerprint");
            } else {
                return Ok((wire(tls, Role::Client).await, its, addr.clone()));
            }
        }
        Err(no)
    }

    async fn join(self, wanted: Wanted) {
        let serial = wanted.serial;
        let mut changed = self.group.watch();
        let given_up =
            async { while !self.group.gave_up(serial) && changed.changed().await.is_ok() {} };
        let failed = tokio::select! {
            how = self.ask_to_join(&wanted) => how.err(),
            // The connection is dropped: the Master sees that.
            () = given_up => None,
        };
        if let Some(why) = failed {
            self.group.join_failed(serial, &why);
        }
    }

    async fn ask_to_join(&self, wanted: &Wanted) -> Result<(), String> {
        const GONE: &str = "unreachable";
        let key = wanted.fingerprint.as_deref();
        let (mut wire, its, addr) = match self.reach(&wanted.addrs, key).await {
            Ok(there) => there,
            Err(No::Unreachable) => return Err(GONE.into()),
            Err(No::Other(why)) => return Err(why.into()),
        };
        let mut about = json!({});
        About::this_computer().put_in(&mut about);
        let ours = secret();
        let join = json!({ "join": {
            "v": VERSION,
            "code": wanted.code,
            "name": self.group.called().name,
            "about": about,
            "seal": sealed("joins", &ours),
        }});
        say(&mut wire, join).await.map_err(|()| GONE)?;
        let us = answer(hear_soon(&mut wire).await)?;
        say(&mut wire, json!({ "secret": ours }))
            .await
            .map_err(|()| GONE)?;
        let secret = answer(hear_soon(&mut wire).await)?;
        let secret = text(&secret, "secret");
        if sealed("master", secret) != text(&us, "seal") {
            return Err("fingerprint".into());
        }
        let keys = [its.as_str(), &self.key.fingerprint];
        let confirm = digits(&wanted.code, keys, [secret, &ours]);
        self.group.waits(wanted.serial, text(&us, "name"), &confirm);
        let within = ANSWER_WITHIN + ANSWERS_WITHIN;
        let said = tokio::time::timeout(within, hear(&mut wire)).await;
        let said = answer(said.map_err(|_| "timeout")?)?;
        let mut to = Master {
            name: text(&us, "name").into(),
            key: its,
            addrs: Vec::new(),
        };
        to.learn(&addr, &said["yes"]);
        if self.group.joined(wanted.serial, to) {
            self.api.close_to_devices();
            let _ = say(&mut wire, json!({ "done": true })).await;
            // The Master ends this once it has written down its new Member. A
            // call before that would be from someone it does not know, and it
            // would say that this computer was taken out.
            let _ = hear_soon(&mut wire).await;
        }
        Ok(())
    }

    /// Be there for the Master, until this computer leaves the group.
    async fn call(self) {
        let mut changed = self.group.watch();
        let mut wait = AGAIN_AFTER;
        while let Some(to) = self.group.belongs_to() {
            match self.be_there(&to).await {
                End::Over => return,
                End::Lost(true) => wait = AGAIN_AFTER,
                End::Lost(false) => {}
            }
            self.group.master_is(false);
            let end = tokio::time::Instant::now() + wait;
            while self.group.belongs_to().is_some() {
                tokio::select! {
                    () = tokio::time::sleep_until(end) => break,
                    _ = changed.changed() => {}
                }
            }
            wait = (2 * wait).min(AGAIN_AT_MOST);
        }
    }

    /// What this computer says of itself.
    fn hello(&self, view: bool, called: &Called) -> Value {
        let mut about = json!({});
        About::this_computer().put_in(&mut about);
        // The other computers are the Master's to show, and the bot is its own.
        let not_here = |group: &&&str| !matches!(**group, "nodes" | "telegram");
        let groups = self.api.groups().iter().filter(not_here);
        json!({ "member": {
            "v": VERSION,
            "about": about,
            "called": called.say(),
            "home": self.state.home,
            "groups": groups.collect::<Vec<_>>(),
            "view": view,
        }})
    }

    async fn be_there(&self, to: &Master) -> End {
        let Ok((mut wire, _, addr)) = self.reach(&to.addrs, Some(&to.key)).await else {
            return End::Lost(false);
        };
        let Some(mut view) = self.group.lets_only_look(&to.key) else {
            return End::Over;
        };
        // The last name that the Master was told, or told.
        let mut told = self.group.called();
        if say(&mut wire, self.hello(view, &told)).await.is_err() {
            return End::Lost(false);
        }
        let said = hear_soon(&mut wire).await.unwrap_or_default();
        if said["no"] == "removed" {
            self.group.removed();
            return End::Over;
        }
        let Value::Object(_) = &said["welcome"] else {
            return End::Lost(false);
        };
        self.group.welcome(&addr, &said["welcome"]);
        // With this function every client of the Master is gone, too.
        let mut lines = JoinSet::new();
        let mut changed = self.group.watch();
        let mut look = tokio::time::interval(Awake::LOOK_EVERY);
        let (mut heard, mut awake) = (Instant::now(), Awake::new());
        loop {
            let called = self.group.called();
            // One that is as old is what its system calls it now.
            if called != told && called.at >= told.at {
                told = called;
                if say(&mut wire, json!({ "called": told.say() }))
                    .await
                    .is_err()
                {
                    return End::Lost(true);
                }
            }
            tokio::select! {
                message = wire.next() => {
                    heard = Instant::now();
                    let said: Value = match message {
                        Some(Ok(Message::Text(text))) => serde_json::from_str(&text).unwrap_or_default(),
                        // The answer goes out while the next one is waited for.
                        Some(Ok(Message::Ping(_) | Message::Pong(_))) => continue,
                        _ => return End::Lost(true),
                    };
                    if said["bye"] == "removed" {
                        self.group.removed();
                        return End::Over;
                    }
                    if let Some(called) = Called::read(&said["called"]) {
                        if called.at > told.at {
                            told = called.clone();
                        }
                        self.group.call_this(called);
                    }
                    if said["welcome"].is_object() {
                        self.group.welcome(&addr, &said["welcome"]);
                    }
                    if let (Value::Object(_), true) = (&said["open"], lines.len() < LINES) {
                        let open = &said["open"];
                        let through = Through {
                            page: open["page"] == true,
                            view_only: open["view_only"] == true || view,
                            desktop: open["desktop"] == true,
                            by: clean_name(text(open, "by")),
                        };
                        let to = Master { addrs: vec![addr.clone()], ..to.clone() };
                        lines.spawn(self.clone().line(to, open.clone(), through));
                    }
                }
                Ok(()) = changed.changed() => {
                    let Some(now) = self.group.lets_only_look(&to.key) else {
                        let _ = tokio::time::timeout(ANSWERS_WITHIN, end(wire, json!({ "bye": "left" }))).await;
                        return End::Over;
                    };
                    if now != view {
                        view = now;
                        lines.shutdown().await;
                        if say(&mut wire, self.hello(view, &told)).await.is_err() {
                            return End::Lost(true);
                        }
                    }
                }
                Some(_) = lines.join_next() => {}
                _ = look.tick() => {
                    if awake.has_slept() || heard.elapsed() > GONE_AFTER {
                        return End::Lost(true);
                    }
                }
            }
        }
    }

    /// A client of the Master.
    async fn line(self, to: Master, open: Value, through: Through) {
        let Ok((mut wire, ..)) = self.reach(&to.addrs, Some(&to.key)).await else {
            return;
        };
        let line = json!({ "line": open["line"] });
        if say(&mut wire, line).await.is_err() {
            return;
        }
        if open["fetch"].is_object() {
            let res = fetched(&self.state, &through, &open["fetch"]).await;
            return fetch::answer(wire, res).await;
        }
        let ((to, from), its) = inside();
        let carry = async {
            if open["files"] == true {
                carry(wire, Answers(from), to).await;
            } else {
                carry(wire, from, to).await;
            }
        };
        tokio::join!(
            client(its, self.state, Who::Through(through), "", true, true),
            carry,
        );
    }
}

/// What the Master said, or why it does not go on.
fn answer(said: Option<Value>) -> Result<Value, String> {
    let said = said.ok_or("unreachable")?;
    match said["no"].as_str() {
        Some(why @ ("code" | "denied" | "timeout" | "full" | "busy" | "update")) => Err(why.into()),
        Some(_) => Err("denied".into()),
        None => Ok(said),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::home::{of_a_test, Home};
    use crate::remote::webtab::WebTab;
    use tokio::net::TcpListener;

    fn key(name: &str) -> Arc<Key> {
        let dir = of_a_test(&format!("member-{name}"));
        Arc::new(Key::of(&Home::choose(Some(dir), None, false).unwrap()).unwrap())
    }

    /// A Master that takes its time to write down who joined.
    #[tokio::test]
    async fn a_new_member_calls_when_its_master_knows_it() {
        let api = crate::api::tests::api("member-joins", &["group"]);
        let dir = of_a_test("member-joins");
        let hub = crate::remote::bridge::without_sessions();
        let ours = key("joins");
        let file = dir.join("group.json");
        let (group, wants) = Group::load(ours.fingerprint.clone(), &["group"], file, hub.clone());
        let web = WebTab::new(dir.join("web"), Some(dir.join("no-browser")));
        let state = AppState::new("t".into(), hub, false, api.control.clone(), web, None);
        let caller = Caller {
            key: ours,
            api,
            group: group.clone(),
            state,
        };
        let member = caller.keep(wants);

        let (master, port) = (
            key("master"),
            TcpListener::bind("127.0.0.1:0").await.unwrap(),
        );
        let addr = port.local_addr().unwrap().to_string();
        let called = || async {
            let (tls, _) = master.accept(port.accept().await.unwrap().0).await.unwrap();
            let mut wire = wire(tls, Role::Server).await;
            let first = hear_soon(&mut wire).await.unwrap();
            (wire, first)
        };
        let join = json!({ "addr": addr, "code": "K7Q29XMF" });
        group.ask("join", &join).unwrap();
        let (mut wire, first) = called().await;
        assert!(first["join"].is_object(), "{first}");
        let us = json!({ "name": "Master", "seal": sealed("master", "one") });
        say(&mut wire, us).await.unwrap();
        assert!(hear_soon(&mut wire).await.unwrap()["secret"].is_string());
        say(&mut wire, json!({ "secret": "one" })).await.unwrap();
        let yes = json!({ "yes": { "name": "Master" } });
        say(&mut wire, yes).await.unwrap();
        assert_eq!(hear_soon(&mut wire).await, Some(json!({ "done": true })));
        assert!(group.belongs_to().is_some());
        let early = tokio::time::timeout(Duration::from_millis(300), port.accept()).await;
        assert!(early.is_err(), "it called before it was known");
        drop(wire);
        let (_wire, first) = called().await;
        assert!(first["member"].is_object(), "{first}");
        member.abort();
    }
}
