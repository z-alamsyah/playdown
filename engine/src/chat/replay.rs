//! Plays the examples of `contract/frozen/chat/`: what goes in is what Playdown
//! 0.41.1 got, and what comes out has to be what it said. `record_chat.mjs`
//! has written them down, and does the same steps in the same order.

use super::agent::claude::{past, CLAUDE};
use super::event::{Piece, Start as How};
use super::flow::{self, OnDisk};
use super::model::{Model, Whole};
use super::seen::From;
use super::talk::{Do, Fork, Talk};
use super::text::SHORT;
use super::{ops, shape};
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};

/// 2026-01-05T09:00:00Z
const START: u64 = 1_767_603_600_000;
const WINDOW: usize = 50;
const SMALL: &str = "data:image/jpeg;base64,(small)";

/// Names that differ from run to run, by when they appeared. Each chat has its
/// own.
struct Names {
    prefix: &'static str,
    known: Vec<(usize, String)>,
}

impl Names {
    fn new(prefix: &'static str) -> Names {
        let known = Vec::new();
        Names { prefix, known }
    }

    fn of(&mut self, chat: usize, real: &str) -> String {
        let is = |(of, name): &(usize, String)| *of == chat && name == real;
        let at = self.known.iter().position(is).unwrap_or_else(|| {
            self.known.push((chat, real.into()));
            self.known.len() - 1
        });
        format!("{}{}", self.prefix, at + 1)
    }

    fn back(&self, name: &str) -> String {
        let at = name.strip_prefix(self.prefix);
        let at = at.and_then(|n| n.parse::<usize>().ok()?.checked_sub(1));
        let real = at.and_then(|at| self.known.get(at));
        real.map_or(name, |(_, real)| real).into()
    }
}

#[derive(Default)]
struct Seen {
    meta: Map<String, Value>,
    asks: Value,
    commands: u64,
    offset: usize,
    n: usize,
    turns: Vec<String>,
}

struct Chat {
    at: usize,
    talk: Talk,
    seen: Seen,
}

struct Play {
    cwd: String,
    now: u64,
    chats: Vec<Chat>,
    keys: Names,
    requests: Names,
    /// What came out and was not compared yet.
    out: VecDeque<(&'static str, Value)>,
    disk: Vec<String>,
    truncated: bool,
    title: Option<String>,
    flow: Option<Value>,
    steps: Option<Value>,
    refuses: Option<String>,
    uploads: usize,
    /// What is in the files that were "saved".
    files: HashMap<PathBuf, String>,
    /// The chat whose Claude was started last.
    running: usize,
}

/// `${x*9000}` is 9000 times `x`.
fn long(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some((before, after)) = rest.split_once("${") {
        out += before;
        let (what, end) = after.split_once('}').expect("it ends");
        match what.split_once('*') {
            Some((c, n)) if c.chars().count() == 1 && n.parse::<usize>().is_ok() => {
                out += &c.repeat(n.parse().unwrap());
            }
            _ => out += &format!("${{{what}}}"),
        }
        rest = end;
    }
    out + rest
}

impl Play {
    fn say(&mut self, who: &'static str, what: Value) {
        self.out.push_back((who, what));
    }

    fn index(id: &str) -> Option<usize> {
        id.strip_prefix('c')?.parse::<usize>().ok()?.checked_sub(1)
    }

    /// What the chats want to have done.
    fn work(&mut self) {
        for at in 0..self.chats.len() {
            loop {
                let todo = std::mem::take(&mut self.chats[at].talk.todo);
                if todo.is_empty() {
                    break;
                }
                for one in todo {
                    self.work_on(at, one);
                }
            }
        }
    }

    fn work_on(&mut self, at: usize, what: Do) {
        let now = self.now;
        match what {
            Do::Start(How {
                resume,
                fork_at,
                model,
                mode,
                ..
            }) => {
                if let Some(why) = self.refuses.take() {
                    return self.chats[at].talk.did_not_start(&why, now);
                }
                self.running = at;
                self.say(
                    "claude start",
                    json!({ "resume": resume, "forkAt": fork_at, "model": model, "permissionMode": mode }),
                );
                self.chats[at].talk.started(now);
            }
            Do::Write(pieces) => {
                let line = pieces.into_iter().map(|piece| match piece {
                    Piece::Text(text) => text,
                    Piece::File(path) => self.files[&path].clone(),
                });
                let line: String = line.collect();
                let mut line: Value = serde_json::from_str(&line).expect("it is JSON");
                // Playdown before 2.0 did not ask for it.
                if line["request"]["subtype"] == "generate_session_title" {
                    return;
                }
                if let ("control_request", Some(id)) =
                    (line["type"].as_str().unwrap(), line["request_id"].as_str())
                {
                    line["request_id"] = self.requests.of(at, id).into();
                }
                self.say("claude", line);
            }
            Do::Rest | Do::MayRest | Do::Knows | Do::End => {
                unreachable!("Playdown before 2.0 did not do that")
            }
            Do::ReadTitle => {
                let title = self.title.clone();
                self.chats[at].talk.has_title(title, now);
            }
            Do::ReadFlow { call, .. } => {
                let said = self.flow.clone().unwrap_or_default();
                let steps = said["steps"].as_array().into_iter().flatten().map(|of| {
                    let steps = of["steps"].as_array().into_iter().flatten();
                    let steps = steps.map(|step| step["text"].as_str().unwrap().into());
                    (of["agentId"].as_str().unwrap().into(), steps.collect())
                });
                let disk = OnDisk {
                    journal: said["journal"].as_array().cloned().unwrap_or_default(),
                    about: said["meta"].as_object().cloned().unwrap_or_default(),
                    summary: Some(said["summary"].clone()).filter(|s| !s.is_null()),
                    steps: steps.collect(),
                };
                self.chats[at].talk.has_flow(&call, &disk);
            }
        }
    }

    fn wait(&mut self, ms: u64) {
        let end = self.now + ms;
        loop {
            let next = self.chats.iter().filter_map(|chat| chat.talk.next()).min();
            let Some(next) = next.filter(|at| *at <= end) else {
                break;
            };
            self.now = next;
            for chat in &mut self.chats {
                chat.talk.tick(next);
            }
            self.work();
        }
        self.now = end;
    }

    fn open(&mut self, req: &Value) {
        let mut talk = Talk::new(&CLAUDE, &self.cwd, self.now);
        let title = req["title"].as_str().map(str::to_string);
        let mut reads = false;
        if req["fork"].is_object() {
            let of = req["fork"]["id"].as_str().unwrap();
            let key = req["fork"]["k"].as_str().map(|k| self.keys.back(k));
            let from = Play::index(of).and_then(|at| self.chats.get(at));
            let plan = match (from, key) {
                (Some(from), Some(key)) => from.talk.fork_before(&key),
                _ => Err("gone"),
            };
            let fork: Option<Fork> = match plan {
                Ok(fork) => fork,
                Err(why) => {
                    let ack = ops::not_sent(of, req["cid"].as_str(), why);
                    ack.into_iter().for_each(|ack| self.say("phone", ack));
                    return;
                }
            };
            let of = from.and_then(|from| from.talk.title.clone());
            let name = format!("Fork: {}", of.as_deref().unwrap_or("Claude"));
            talk.title = Some(super::text::head(&name, 60).into());
            if let Some(fork) = fork {
                talk.fork(fork);
                reads = true;
            }
        } else if let Some(session) = req["resume"].as_str() {
            talk.title = title;
            talk.resume(session.into());
            reads = true;
        }
        let mut chat = Chat {
            at: self.chats.len(),
            talk,
            seen: Seen::default(),
        };
        // A new chat is as new.txt says: only what differs is written down.
        chat.look(self.now, &mut self.keys, true);
        chat.seen.meta.remove("sid");
        if reads {
            let lines: Vec<_> = self.disk.iter().map(|l| past::line(l.as_bytes())).collect();
            let order = past::in_order(&lines);
            let read = |at: usize| Some(self.disk[at].clone());
            past::load(&mut chat.talk, &order, self.truncated, read);
        }
        self.chats.push(chat);
    }

    fn phone(&mut self, mut req: Value) {
        let op = req["op"].as_str().unwrap().to_string();
        if op == "ui_open" {
            return self.open(&req);
        }
        let id = req["id"].as_str().unwrap_or_default().to_string();
        let now = self.now;
        if let Some(key) = req["k"].as_str().map(|key| self.keys.back(key)) {
            req["k"] = key.into();
        }
        let Some(chat) = Play::index(&id).and_then(|at| self.chats.get_mut(at)) else {
            let cid = ops::cid_of(&req["cid"]).ok().flatten();
            let ack = ops::not_sent(&id, cid.filter(|_| op == "ui_send"), "gone");
            return ack.into_iter().for_each(|ack| self.say("phone", ack));
        };
        let at = chat.at;
        let talk = &mut chat.talk;
        let said = match op.as_str() {
            "ui_send" => match ops::sends(talk, &id, &mut req) {
                Err(answer) => answer,
                Ok(sending) => {
                    let mut saved = Vec::new();
                    for file in &sending.files {
                        let folder = if ops::is_picture(&file.mime) {
                            format!("/work/pictures/{}", self.files.len())
                        } else {
                            self.uploads += 1;
                            format!("/work/uploads/playdown-uploads/{}", self.uploads)
                        };
                        let path = Path::new(&folder).join(&file.name);
                        // It is kept as it is, and sent in base64 again.
                        let data = B64.encode(B64.decode(&file.data).unwrap());
                        self.files.insert(path.clone(), data);
                        saved.push(Some(path));
                    }
                    ops::send(talk, &id, sending, saved, now)
                }
            },
            "ui_page" => ops::page(talk, &req).map(|page| {
                // A page is sent once, so its pictures are made first.
                for ix in page.from..page.until {
                    let at = ix as usize - talk.chat.gone.len();
                    small(&mut talk.chat, at);
                }
                let from = From {
                    model: &talk.chat,
                    limits: &SHORT,
                    now,
                };
                let turn = |ix| Some((from, talk.chat.turn(ix)?));
                let said = page.said(&id, talk.chat.len(), false, turn);
                let mut said: Value = serde_json::from_str(&said.line).unwrap();
                for turn in said["turns"].as_array_mut().unwrap() {
                    *turn = plain(turn.take(), at, &mut self.keys);
                }
                said
            }),
            "ui_pic" => {
                let turns = &talk.chat.turns;
                let turn = turns.iter().find(|turn| req["k"] == shape::key(turn.key));
                let person = turn.and_then(|turn| turn.person.as_ref());
                let nth = req["n"].as_u64().unwrap() as usize;
                let picture = person.and_then(|person| person.pictures.get(nth));
                picture.map(|picture| {
                    let Whole::File(path) = &picture.whole else {
                        panic!("it is in a file");
                    };
                    let key = self.keys.of(at, req["k"].as_str().unwrap());
                    json!({ "ev": "ui_pic", "id": id, "k": key, "n": nth, "mime": picture.mime, "data": self.files[path] })
                })
            }
            "ui_steps" => {
                let (tool, agent) = (&req["tool"], &req["agent"]);
                let mut flows = talk.chat.flows();
                let flow = flows.find(|(call, _)| *tool == call.id);
                let agent = flow.and_then(|(_, flow)| {
                    let is = |a: &&flow::Agent| a.id.as_deref() == agent.as_str();
                    flow.agents.iter().find(is)
                });
                agent.map(|agent| {
                    let steps = self.steps.clone().unwrap();
                    let of = steps["steps"].as_array().unwrap().iter();
                    let texts: Vec<&Value> = of.map(|step| &step["text"]).collect();
                    json!({ "ev": "ui_steps", "id": id, "tool": tool, "agent": agent.id, "count": steps["count"], "steps": texts })
                })
            }
            op => ops::take(talk, &id, op, &req, now),
        };
        // Claude Code hears of it first.
        self.work();
        said.into_iter().for_each(|said| self.say("phone", said));
    }

    fn claude(&mut self, text: &str) {
        let now = self.now;
        let talk = &mut self.chats[self.running].talk;
        match text.strip_prefix("exit ") {
            Some(how) => {
                let how: Value = serde_json::from_str(how).unwrap();
                let code = how["code"].as_i64().map(|code| code as i32);
                talk.ended(code, how["stderr"].as_str().unwrap(), now);
            }
            None => match serde_json::from_str::<Value>(text) {
                Ok(mut line) if line["type"] == "control_response" => {
                    let id = line["response"]["request_id"].as_str().unwrap();
                    line["response"]["request_id"] = self.requests.back(id).into();
                    talk.line(&line.to_string(), now);
                }
                _ => talk.line(text, now),
            },
        }
    }

    fn takes(&mut self, who: &str, text: &str) {
        match who {
            "phone" => self.phone(serde_json::from_str(text).unwrap()),
            "claude" => self.claude(text),
            "clock" => self.wait(text.parse().unwrap()),
            "disk" if text == "truncated" => self.truncated = true,
            "disk" => self.disk.push(text.into()),
            "title" => self.title = serde_json::from_str(text).unwrap(),
            "workflow" => self.flow = serde_json::from_str(text).unwrap(),
            "steps" => self.steps = serde_json::from_str(text).unwrap(),
            "start" => self.refuses = serde_json::from_str(text).unwrap(),
            other => panic!("{other} → is not known"),
        }
        self.work();
    }
}

/// The small pictures of a turn are made.
fn small(chat: &mut Model, at: usize) {
    let person = chat.turns.get_mut(at).and_then(|turn| turn.person.as_mut());
    for picture in person.into_iter().flat_map(|person| &mut person.pictures) {
        picture.small = Some(SMALL.into());
    }
}

/// Without `ix` and `h`, and with the names of the example.
fn plain(mut turn: Value, chat: usize, keys: &mut Names) -> Value {
    let of = turn.as_object_mut().unwrap();
    of.remove("ix");
    of.remove("h");
    of["k"] = keys.of(chat, of["k"].as_str().unwrap()).into();
    turn
}

impl Chat {
    /// What changed since the last time, or `all`.
    fn look(&mut self, now: u64, keys: &mut Names, all: bool) -> Value {
        let talk = &mut self.talk;
        if all {
            self.seen = Seen::default();
        }
        let n = talk.chat.turns.len();
        let offset = n.saturating_sub(WINDOW);
        let from = From {
            model: &talk.chat,
            limits: &SHORT,
            now,
        };
        let turns = talk.chat.turns.iter().enumerate().skip(offset);
        let turns = turns.map(|(ix, turn)| {
            let seen = from.look(ix as u64, turn, None);
            from.json_of(turn, &seen, 0)
        });
        let turns: Vec<String> = turns.collect();
        // Looking at them is what has them made.
        (offset..n).for_each(|at| small(&mut talk.chat, at));
        let Value::Object(meta) = shape::meta(talk, now) else {
            panic!("it is an object");
        };
        let asks = talk.asks.iter().map(|ask| shape::ask(ask, &SHORT));
        let asks: Value = asks.collect();
        let seen = &mut self.seen;
        let mut out = Map::new();
        let new = meta
            .iter()
            .filter(|(key, value)| seen.meta.get(*key) != Some(value));
        let new: Map<String, Value> = new.map(|(k, v)| (k.clone(), v.clone())).collect();
        if !new.is_empty() {
            out.insert("meta".into(), new.into());
        }
        let gone: Vec<&String> = seen
            .meta
            .keys()
            .filter(|key| !meta.contains_key(*key))
            .collect();
        if !gone.is_empty() {
            out.insert("gone".into(), json!(gone));
        }
        if asks != seen.asks && !(seen.asks.is_null() && asks == json!([])) {
            out.insert("pending".into(), asks.clone());
        }
        if talk.chat.commands_version != seen.commands || all && !talk.chat.commands.is_empty() {
            out.insert("cmds".into(), shape::commands(&talk.chat));
        }
        if offset != seen.offset {
            out.insert("offset".into(), offset.into());
        }
        if n != seen.n {
            out.insert("n".into(), n.into());
        }
        let same = seen
            .turns
            .iter()
            .zip(&turns)
            .take_while(|(a, b)| a == b)
            .count();
        let from = if offset == seen.offset { same } else { 0 };
        if from < turns.len() {
            let new = turns[from..]
                .iter()
                .map(|turn| serde_json::from_str(turn).unwrap());
            let new: Vec<Value> = new.map(|turn| plain(turn, self.at, keys)).collect();
            out.insert("from".into(), (from).into());
            out.insert("turns".into(), new.into());
        }
        *seen = Seen {
            meta,
            asks,
            commands: talk.chat.commands_version,
            offset,
            n,
            turns,
        };
        out.into()
    }

    fn row(&self) -> Value {
        let talk = &self.talk;
        let mut row = json!({ "status": talk.shown.name() });
        if let Some(title) = &talk.title {
            row["title"] = title.as_str().into();
        }
        if let Some(ask) = talk.asks.first() {
            row["pv"] = shape::ask_in_short(ask);
        }
        if let Some(flow) = shape::flow_in_short(&talk.chat) {
            row["wf"] = flow;
        }
        row
    }
}

/// Where two values differ, so that a mistake in a long one is found.
fn differs(at: &str, is: &Value, should: &Value, found: &mut Vec<String>) {
    match (is, should) {
        (Value::Object(is), Value::Object(should)) => {
            let keys: HashSet<&String> = is.keys().chain(should.keys()).collect();
            for key in keys {
                let of =
                    |map: &Map<String, Value>| map.get(key).cloned().unwrap_or("(none)".into());
                differs(&format!("{at}.{key}"), &of(is), &of(should), found);
            }
        }
        (Value::Array(is), Value::Array(should)) if is.len() == should.len() => {
            for (n, (is, should)) in is.iter().zip(should).enumerate() {
                differs(&format!("{at}[{n}]"), is, should, found);
            }
        }
        // 0 and 0.0
        (Value::Number(a), Value::Number(b)) if a.as_f64() == b.as_f64() => {}
        (is, should) if is != should => {
            let cut = |v: &Value| super::text::clip(&v.to_string(), 400);
            found.push(format!(
                "{at}\n      is     {}\n      should {}",
                cut(is),
                cut(should)
            ));
        }
        _ => {}
    }
}

/// What is not as in 0.41.1, and meant to be: a chat names all files that came
/// with a message since Playdown can attach those of its own computer (#62).
const SINCE: [(&str, &str, &str); 2] = [
    ("resume.txt", "chat.turns[3].fl", r#"["a.csv","other.txt"]"#),
    ("resume.txt", "chat.turns[2].fl", r#"["a.csv","other.txt"]"#),
];

fn play(path: &Path) -> Vec<String> {
    let text = std::fs::read_to_string(path).unwrap();
    let mut lines: Vec<(usize, String)> = Vec::new();
    for (n, line) in text.lines().enumerate() {
        match line.strip_prefix("    ") {
            Some(more) => lines.last_mut().unwrap().1 += more,
            None => lines.push((n + 1, line.into())),
        }
    }
    let folder = lines
        .iter()
        .find_map(|(_, line)| line.strip_prefix("# folder: "));
    let mut play = Play {
        cwd: folder.unwrap_or("/work/shop").into(),
        now: START,
        chats: Vec::new(),
        keys: Names::new("t"),
        requests: Names::new("pd-"),
        out: VecDeque::new(),
        disk: Vec::new(),
        truncated: false,
        title: None,
        flow: None,
        steps: None,
        refuses: None,
        uploads: 0,
        files: HashMap::new(),
        running: 0,
    };
    let mut wrong = Vec::new();
    for (n, line) in &lines {
        let (who, way, text) = {
            let mut parts = line.splitn(3, ' ');
            let mut next = || parts.next().unwrap_or_default();
            (next(), next(), next())
        };
        let mut check = |is: Value, should: &str| {
            let should: Value = serde_json::from_str(&long(should)).unwrap();
            let mut found = Vec::new();
            differs("", &is, &should, &mut found);
            wrong.extend(
                found
                    .into_iter()
                    .map(|what| format!("  line {n}: {who}{what}")),
            );
        };
        match way {
            "→" => {
                play.takes(who, &long(text));
                continue;
            }
            "←" => {}
            _ => continue,
        }
        match who {
            "chat" => {
                let (all, text) = match text.strip_prefix("all ") {
                    Some(text) => (true, text),
                    None => (false, text),
                };
                let chat = play.chats.last_mut().unwrap();
                check(chat.look(play.now, &mut play.keys, all), text);
            }
            "row" => check(play.chats.last().unwrap().row(), text),
            _ => {
                let (who, text) = match text.strip_prefix("start ") {
                    Some(text) => ("claude start", text),
                    None => (who, text),
                };
                match play.out.pop_front() {
                    Some((is, what)) if is == who => check(what, text),
                    other => check(json!(format!("{other:?}")), text),
                }
            }
        }
    }
    wrong.extend(
        play.out
            .iter()
            .map(|(who, what)| format!("  not expected: {who} {what}")),
    );
    wrong
}

#[test]
fn chats_are_what_they_were() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../contract/frozen/chat");
    let files = std::fs::read_dir(folder)
        .unwrap()
        .map(|file| file.unwrap().path());
    let mut files: Vec<PathBuf> = files
        .filter(|f| f.extension().is_some_and(|e| e == "txt"))
        .collect();
    files.sort();
    assert_eq!(files.len(), 16);
    let mut wrong = String::new();
    for file in &files {
        let name = file.file_name().unwrap().to_string_lossy().into_owned();
        let mut found = play(file);
        for (_, at, is) in SINCE.iter().filter(|(of, ..)| *of == name) {
            let meant = |what: &String| what.contains(&format!("{at}\n      is     {is}\n"));
            let place = found.iter().position(meant);
            found.remove(place.expect("it differs there"));
        }
        if !found.is_empty() {
            wrong += &format!("\n{name}: {}\n{}\n", found.len(), found.join("\n"));
        }
    }
    assert!(wrong.is_empty(), "{wrong}");
}
