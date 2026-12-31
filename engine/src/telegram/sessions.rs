//! The sessions as the bot has them: a client of this engine, in this process.

use crate::group::Through;
use crate::outbox::Waiting;
use crate::remote::web::{client, inside, AppState, Line, Who};
use crate::ws::{Heard, Room};
use axum::extract::ws::Message;
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::time::Duration;
use tokio::sync::mpsc;
use tokio::time::{sleep, timeout_at, Instant};

/// How long a session may take to say what it shows.
const SHOWN_WITHIN: Duration = Duration::from_secs(5);
/// A program that has the whole screen draws it again when it is asked.
const DRAWN_WITHIN: Duration = Duration::from_millis(700);
const SHOWN_MOST: usize = 1 << 20;
/// How long a message for Claude may take to be refused.
const REFUSED_WITHIN: Duration = Duration::from_secs(1);
/// Larger than most: a program places its text by row and column.
const SCREEN: (u16, u16) = (60, 240);

/// One of them, as it was at some time.
#[derive(Debug, Clone, PartialEq)]
pub struct Session {
    /// The computer of the group that it is on. `None`: this one.
    node: Option<String>,
    id: String,
    pub name: String,
    pub is_chat: bool,
    pub status: String,
    since: u64,
    /// What a chat waits for.
    pub ask: Value,
}

impl Session {
    fn read(node: Option<&str>, row: &Value) -> Option<Session> {
        let text = |key: &str| row[key].as_str();
        let name = text("custom").or(text("title")).or(text("label"));
        Some(Session {
            node: node.map(str::to_string),
            id: text("id")?.into(),
            name: name.unwrap_or("A session").into(),
            is_chat: row["kind"] == "claude-ui",
            status: text("status").unwrap_or("idle").into(),
            since: row["since"].as_u64().unwrap_or_default(),
            ask: row["pv"].clone(),
        })
    }

    pub fn waits(&self) -> bool {
        self.status == "blocked"
    }

    fn is(&self, other: &Session) -> bool {
        (&self.node, &self.id) == (&other.node, &other.id)
    }

    /// Nothing has happened in between.
    fn is_as(&self, before: &Session) -> bool {
        self.is(before)
            && (&self.status, self.since) == (&before.status, before.since)
            && self.ask["r"] == before.ask["r"]
    }

    /// The person wants to know, when it was like `before`.
    fn is_news_after(&self, before: Option<&Session>) -> bool {
        match self.status.as_str() {
            "blocked" => before.is_none_or(|before| !self.is_as(before)),
            // That it worked in between can have been too short to be seen.
            "done" => before.is_some_and(|before| !self.is_as(before)),
            _ => false,
        }
    }
}

struct Known {
    session: Session,
    to_tell: bool,
}

struct Computer {
    name: String,
    is_online: bool,
    only_looks: bool,
}

pub struct Sessions {
    state: AppState,
    to: mpsc::Sender<Heard>,
    from: Waiting,
    /// In the order of the lists that they come in.
    known: Vec<Known>,
    /// The other ones of the group.
    computers: HashMap<String, Computer>,
    /// Whose list was here: what is new in it from then on is news.
    seen: HashSet<Option<String>>,
    sent: u64,
}

fn connect(state: &AppState) -> Line {
    let (ours, its) = inside();
    let who = Who::Through(Through {
        page: false,
        view_only: false,
        desktop: false,
        by: "Telegram".into(),
    });
    tokio::spawn(client(its, state.clone(), who, "", true, true));
    let watch = json!({ "op": "rpc", "rid": 0, "cmd": "nodes_watch", "args": { "on": true } });
    // There is room: it is the first.
    let _ = ours.0.try_send(message(&watch));
    ours
}

fn message(what: &Value) -> Heard {
    (Ok(Message::Text(what.to_string().into())), Room::Little)
}

impl Sessions {
    pub fn new(state: AppState) -> Sessions {
        let (to, from) = connect(&state);
        Sessions {
            state,
            to,
            from,
            known: Vec::new(),
            computers: HashMap::new(),
            seen: HashSet::new(),
            sent: 0,
        }
    }

    /// Wait for something to happen. Giving up waiting loses nothing.
    pub async fn news(&mut self) {
        self.next().await;
    }

    /// What comes that is not one of the lists.
    async fn next(&mut self) -> Option<Value> {
        let Some(said) = self.from.recv().await else {
            // It was too slow. What there is comes again.
            sleep(Duration::from_secs(1)).await;
            (self.to, self.from) = connect(&self.state);
            return None;
        };
        let Message::Text(line) = said else {
            return None;
        };
        let event: Value = serde_json::from_str(&line).ok()?;
        match event["ev"].as_str()? {
            "sessions" => self.take(event["node"].as_str(), &event["sessions"]),
            "nodes" => self.take_computers(&event["nodes"]),
            _ => return Some(event),
        }
        None
    }

    fn take(&mut self, node: Option<&str>, rows: &Value) {
        let node = node.map(str::to_string);
        let is_first = self.seen.insert(node.clone());
        let (mut before, others): (Vec<_>, Vec<_>) =
            (self.known.drain(..)).partition(|known| known.session.node == node);
        self.known = others;
        for row in rows.as_array().into_iter().flatten() {
            let Some(session) = Session::read(node.as_deref(), row) else {
                continue;
            };
            let at = before.iter().position(|known| known.session.is(&session));
            let before = at.map(|at| before.swap_remove(at));
            let same = before.as_ref().filter(|b| session.is_as(&b.session));
            let to_tell = match same {
                Some(known) => known.to_tell,
                None => !is_first && session.is_news_after(before.as_ref().map(|b| &b.session)),
            };
            self.known.push(Known { session, to_tell });
        }
        // Those of this computer first.
        self.known
            .sort_by(|a, b| a.session.node.cmp(&b.session.node));
    }

    fn take_computers(&mut self, rows: &Value) {
        let rows = rows.as_array().into_iter().flatten();
        let others = rows.filter(|row| row["self"] != true).filter_map(|row| {
            let name = row["name"].as_str().unwrap_or("another computer");
            let computer = Computer {
                name: name.into(),
                is_online: row["status"] == "online",
                only_looks: row["view_only"] == true,
            };
            Some((row["node"].as_str()?.to_string(), computer))
        });
        self.computers = others.collect();
        let there = |node: &Option<String>| match node {
            Some(node) => self.computers.contains_key(node),
            None => true,
        };
        self.known.retain(|known| there(&known.session.node));
        self.seen.retain(there);
    }

    /// The name of the computer that it is on, if that is another one.
    pub fn computer(&self, session: &Session) -> Option<&str> {
        let computer = self.computers.get(session.node.as_ref()?)?;
        Some(&computer.name)
    }

    /// Nothing can be done in it from here.
    pub fn only_looks(&self, session: &Session) -> bool {
        let node = session.node.as_ref();
        node.is_some_and(|node| self.computers.get(node).is_none_or(|c| c.only_looks))
    }

    fn is_online(&self, session: &Session) -> bool {
        let node = session.node.as_ref();
        node.is_none_or(|node| self.computers.get(node).is_some_and(|c| c.is_online))
    }

    pub fn open(&self) -> Vec<Session> {
        let all = self.known.iter().map(|known| &known.session);
        all.filter(|session| self.is_online(session))
            .cloned()
            .collect()
    }

    /// The same session as it is now.
    pub fn now(&self, session: &Session) -> Option<Session> {
        self.open().into_iter().find(|now| now.is(session))
    }

    /// It still waits for the same.
    pub fn still(&self, session: &Session) -> bool {
        self.now(session).is_some_and(|now| now.is_as(session))
    }

    /// The first that the person has not heard of.
    pub fn to_tell(&self) -> Option<Session> {
        let first = self.known.iter().find(|known| known.to_tell);
        first.map(|known| known.session.clone())
    }

    /// The person has heard of this, or never will.
    pub fn told(&mut self, session: &Session) {
        for known in &mut self.known {
            known.to_tell &= !known.session.is_as(session);
        }
    }

    async fn say(&self, to: &Session, mut what: Value) {
        what["id"] = json!(to.id);
        if let Some(node) = &to.node {
            what["node"] = json!(node);
        }
        let _ = self.to.send(message(&what)).await;
    }

    pub async fn types(&self, session: &Session, keys: &str) {
        let data = B64.encode(keys);
        self.say(session, json!({ "op": "input", "data": data }))
            .await;
    }

    /// Yes or no to what a chat waits for.
    pub async fn answer(&self, session: &Session, yes: bool) {
        let op = if yes { "ui_allow" } else { "ui_deny" };
        let what = json!({ "op": op, "req": session.ask["r"] });
        self.say(session, what).await;
    }

    /// To Claude in a chat, or typed into a terminal, with Enter. `Err`: why not.
    pub async fn send(&mut self, session: &Session, text: &str) -> Result<(), &'static str> {
        if !session.is_chat {
            // One line: each end of one would be an Enter.
            let words = text.split(|c: char| c.is_whitespace() || c.is_control());
            let words: Vec<&str> = words.filter(|word| !word.is_empty()).collect();
            self.types(session, &format!("{}\r", words.join(" "))).await;
            return Ok(());
        }
        self.sent += 1;
        let cid = format!("telegram-{:x}-{}", rand::random::<u32>(), self.sent);
        let what = json!({ "op": "ui_send", "text": text, "cid": cid, "queue": true });
        self.say(session, what).await;
        let until = Instant::now() + REFUSED_WITHIN;
        while let Ok(said) = timeout_at(until, self.next()).await {
            let ack = said.filter(|said| said["ev"] == "ui_ack" && said["cid"] == cid);
            match ack
                .as_ref()
                .map(|ack| ack["why"].as_str().unwrap_or_default())
            {
                None => {}
                Some("queued") => return Err("another message waits there already"),
                Some("offline") => return Err("its computer is offline"),
                Some(_) => return Err("it takes no message now"),
            }
        }
        Ok(())
    }

    /// The last lines that a terminal shows.
    pub async fn screen(&mut self, session: &Session, lines: usize) -> Option<String> {
        self.say(session, json!({ "op": "attach" })).await;
        let mut until = Instant::now() + SHOWN_WITHIN;
        let mut shown: Option<Vec<u8>> = None;
        while let Ok(said) = timeout_at(until, self.next()).await {
            let Some(said) = said.filter(|said| is_from(said, session)) else {
                continue;
            };
            let data = || B64.decode(said["data"].as_str()?).ok();
            match (said["ev"].as_str(), &mut shown) {
                (Some("scrollback"), _) => {
                    shown = data();
                    if said["redraw"] != true {
                        break;
                    }
                    until = Instant::now() + DRAWN_WITHIN;
                }
                (Some("output"), Some(shown)) if shown.len() < SHOWN_MOST => {
                    shown.extend(data().unwrap_or_default());
                }
                _ => {}
            }
        }
        self.say(session, json!({ "op": "detach" })).await;
        let shown = shown?;
        let draw = tokio::task::spawn_blocking(move || last_lines(&shown, lines));
        draw.await.ok().filter(|text| !text.is_empty())
    }

    /// What Claude has said last in a chat.
    pub async fn last_answer(&mut self, session: &Session) -> Option<String> {
        self.say(session, json!({ "op": "ui_attach", "v": 2, "have": [] }))
            .await;
        let until = Instant::now() + SHOWN_WITHIN;
        let mut answer = None;
        while let Ok(said) = timeout_at(until, self.next()).await {
            let page = said.filter(|said| said["ev"] == "ui" && is_from(said, session));
            if let Some(page) = page {
                answer = last_text(&page);
                break;
            }
        }
        self.say(session, json!({ "op": "ui_detach" })).await;
        answer
    }
}

fn is_from(said: &Value, session: &Session) -> bool {
    said["id"] == session.id.as_str() && said["node"].as_str() == session.node.as_deref()
}

fn last_text(page: &Value) -> Option<String> {
    let turns = page["turns"].as_array()?.iter();
    let rows = turns.flat_map(|turn| turn["rows"].as_array().into_iter().flatten());
    let texts = rows.filter(|row| row["t"] == "text");
    let text = texts.filter_map(|row| row["x"].as_str()).next_back()?;
    Some(text.trim().to_string()).filter(|text| !text.is_empty())
}

/// Programs draw their screen piece by piece, wherever it changes: only what it
/// looks like then can be read. Of that the last lines with something on them.
fn last_lines(output: &[u8], most: usize) -> String {
    let mut screen = vt100::Parser::new(SCREEN.0, SCREEN.1, 0);
    screen.process(output);
    let all = screen.screen().contents();
    let lines: Vec<&str> = all.lines().map(without_frame).collect();
    let mut lines: Vec<&str> = lines.into_iter().filter(|line| !line.is_empty()).collect();
    lines.split_off(lines.len().saturating_sub(most)).join("\n")
}

/// A line without the box that is drawn around it.
fn without_frame(line: &str) -> &str {
    let is_frame = |c: char| matches!(c, '\u{2500}'..='\u{257f}');
    let text = line.trim().trim_matches(is_frame);
    // The space before the text says what belongs together.
    if text.trim().is_empty() {
        ""
    } else {
        text.trim_end()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::remote::bridge;

    fn sessions() -> Sessions {
        // Nothing is written there.
        let dir = std::env::temp_dir().join("pde-unit-telegram");
        let home = crate::home::Home::choose(Some(dir), None, false).unwrap();
        let (state, _) = crate::engine::state(&home, &bridge::without_sessions(), None);
        Sessions::new(state)
    }

    fn row(id: &str, status: &str, since: u64) -> Value {
        json!({ "id": id, "label": "zsh", "status": status, "since": since })
    }

    fn told(all: &mut Sessions) -> Vec<(String, String)> {
        let mut told = Vec::new();
        while let Some(session) = all.to_tell() {
            all.told(&session);
            told.push((session.id, session.status));
        }
        told
    }

    #[tokio::test]
    async fn only_what_happens_from_now_on_is_told_and_once() {
        let mut all = sessions();
        let mut comes = |rows: Value| {
            all.take(None, &rows);
            told(&mut all)
        };
        let is = |id: &str, status: &str| vec![(id.to_string(), status.to_string())];
        assert_eq!(comes(json!([row("t1", "blocked", 1)])), []);
        assert_eq!(comes(json!([row("t1", "blocked", 1)])), []);
        assert_eq!(comes(json!([row("t1", "working", 2)])), []);
        assert_eq!(comes(json!([row("t1", "done", 3)])), is("t1", "done"));
        assert_eq!(comes(json!([row("t1", "done", 3)])), []);
        // It waits again, and for something else.
        assert_eq!(comes(json!([row("t1", "blocked", 4)])), is("t1", "blocked"));
        assert_eq!(comes(json!([row("t1", "blocked", 5)])), is("t1", "blocked"));
        // A new one that waits at once.
        let two = json!([row("t1", "idle", 6), row("t2", "blocked", 7)]);
        assert_eq!(comes(two), is("t2", "blocked"));
        assert_eq!(comes(json!([row("t1", "done", 8)])), is("t1", "done"));
        assert_eq!(comes(json!([row("t1", "done", 9)])), is("t1", "done"));
        assert_eq!(comes(json!([row("t3", "done", 1)])), []);
    }

    #[tokio::test]
    async fn what_was_not_told_in_time_is_not_told_later() {
        let mut all = sessions();
        all.take(None, &json!([row("t1", "working", 1)]));
        all.take(None, &json!([row("t1", "blocked", 2)]));
        let waits = all.to_tell().unwrap();
        assert!(all.still(&waits));
        all.take(None, &json!([row("t1", "working", 3)]));
        assert_eq!(all.to_tell(), None);
        assert!(!all.still(&waits));
    }

    #[tokio::test]
    async fn a_computer_that_comes_back_brings_no_old_news() {
        let mut all = sessions();
        let nodes = |status: &str| {
            json!([{ "node": "me", "self": true, "name": "mac", "status": "online" },
                   { "node": "b", "self": false, "name": "server", "status": status,
                     "view_only": true }])
        };
        all.take_computers(&nodes("online"));
        all.take(Some("b"), &json!([row("t1", "blocked", 1)]));
        assert_eq!(told(&mut all), []);
        let open = all.open();
        assert_eq!(all.computer(&open[0]), Some("server"));
        assert!(all.only_looks(&open[0]));
        all.take_computers(&nodes("offline"));
        assert_eq!(all.open(), []);
        all.take_computers(&nodes("online"));
        all.take(Some("b"), &json!([row("t1", "blocked", 1)]));
        assert_eq!(told(&mut all), []);
        // Another one with the same ID is on this computer.
        all.take(None, &json!([row("t1", "idle", 1)]));
        assert_eq!(all.open().len(), 2);
        all.take_computers(&json!([]));
        assert_eq!(all.open().len(), 1);
    }

    #[test]
    fn a_screen_is_read_as_it_looks_in_the_end() {
        let drawn = "first\r\n\u{256d}\u{2500}\u{2500}\u{256e}\r\n\u{2502} Do it? \u{2502}\r\n\
                     \u{2570}\u{2500}\u{2500}\u{256f}\r\nold\x1b[1G\x1b[2Knew\r\n\r\n";
        assert_eq!(last_lines(drawn.as_bytes(), 2), " Do it?\nnew");
        assert_eq!(last_lines(b"", 5), "");
    }

    #[test]
    fn the_last_text_of_a_chat_is_the_answer() {
        let page = json!({ "turns": [
            { "rows": [{ "t": "text", "x": "First." }] },
            { "rows": [{ "t": "text", "x": " Done. " }, { "t": "tool", "n": "Bash" }] },
            { "rows": [] },
        ]});
        assert_eq!(last_text(&page).as_deref(), Some("Done."));
        assert_eq!(last_text(&json!({ "turns": [] })), None);
    }
}
