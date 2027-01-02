//! Plays what a real agent said (`tests/agents/`, written down by `record_acp.py`)
//! to a chat, and has the person do what was done then. What the chat says to the
//! agent has to be what the real one understood, and what is shown what is in
//! the file beside the recording.

use super::*;
use crate::chat::shape;
use crate::chat::talk::{Do, Message, Status, Talk};
use crate::chat::text::SHORT;
use std::path::Path;

const CWD: &str = "/work/project";

fn written(pieces: &[Piece]) -> Value {
    let text = pieces.iter().map(|piece| match piece {
        Piece::Text(text) => text.clone(),
        Piece::File(path) => format!("<{}>", path.display()),
    });
    serde_json::from_str(&text.collect::<String>()).expect("one line of JSON")
}

/// A chat, and an agent that only says what it is told to.
struct Play {
    talk: Talk,
    now: u64,
    /// What was written to the agent.
    sent: Vec<Value>,
    /// How it was started the last time.
    start: Option<Start>,
    /// Everything else that was to be done.
    done: Vec<Do>,
}

impl Play {
    fn new() -> Play {
        let mut talk = Talk::new(&OPENCODE, CWD, 0);
        talk.rests_after = u64::MAX / 2;
        Play {
            talk,
            now: 0,
            sent: Vec::new(),
            start: None,
            done: Vec::new(),
        }
    }

    fn work(&mut self) {
        while !self.talk.todo.is_empty() {
            for what in std::mem::take(&mut self.talk.todo) {
                match what {
                    Do::Start(start) => {
                        self.start = Some(start);
                        self.talk.started(self.now);
                    }
                    Do::Write(pieces) => self.sent.push(written(&pieces)),
                    other => self.done.push(other),
                }
            }
        }
        self.talk.settle(self.now);
    }

    fn with(&mut self, act: impl FnOnce(&mut Talk, u64)) {
        act(&mut self.talk, self.now);
        self.work();
    }

    fn says(&mut self, line: Value) {
        self.with(|talk, now| talk.line(&line.to_string(), now));
    }

    /// Nothing is said until then.
    fn until(&mut self, now: u64) {
        while let Some(at) = self.talk.next().filter(|at| *at <= now) {
            self.now = at;
            self.with(Talk::tick);
        }
        self.now = now;
    }

    /// The number of our newest request with this name.
    fn asked(&self, method: &str) -> u64 {
        let mut sent = self.sent.iter().rev();
        let line = sent.find(|line| line["method"] == method);
        line.unwrap_or_else(|| panic!("no {method}"))["id"]
            .as_u64()
            .unwrap()
    }

    fn answers(&mut self, method: &str, result: Value) {
        let id = self.asked(method);
        self.says(json!({ "jsonrpc": "2.0", "id": id, "result": result }));
    }

    fn refuses(&mut self, method: &str, code: i64, why: &str) {
        let id = self.asked(method);
        let error = json!({ "code": code, "message": why });
        self.says(json!({ "jsonrpc": "2.0", "id": id, "error": error }));
    }

    fn update(&mut self, update: Value) {
        let params = json!({ "sessionId": "s1", "update": update });
        self.says(json!({ "jsonrpc": "2.0", "method": "session/update", "params": params }));
    }

    fn text(&mut self, text: &str) {
        let content = json!({ "type": "text", "text": text });
        self.update(json!({ "sessionUpdate": "agent_message_chunk", "content": content }));
    }

    /// It can do everything, and has begun.
    fn begun(mut self) -> Play {
        self.with(Talk::is_seen);
        // It gets nothing from us that it does not have itself.
        let can =
            json!({ "fs": { "readTextFile": false, "writeTextFile": false }, "terminal": false });
        assert_eq!(self.sent[0]["params"]["clientCapabilities"], can);
        self.answers("initialize", able());
        let option = |category: &str, now: &str, all: &[&str]| {
            let all: Vec<Value> = all
                .iter()
                .map(|v| json!({ "value": v, "name": v.to_uppercase() }))
                .collect();
            json!({ "id": format!("c-{category}"), "category": category, "currentValue": now, "options": all })
        };
        let options = json!([
            option("model", "a/one", &["a/one", "a/two"]),
            option("mode", "build", &["build", "plan"]),
            option("thought_level", "default", &["low", "high", "default"]),
        ]);
        self.answers(
            "session/new",
            json!({ "sessionId": "s1", "configOptions": options }),
        );
        self
    }

    fn rows(&self) -> Vec<Vec<Value>> {
        let chat = &self.talk.chat;
        let row = |row| shape::row(chat, row, &SHORT, self.now, 0);
        let turns = chat.turns.iter();
        turns
            .map(|turn| turn.rows.iter().map(row).collect())
            .collect()
    }

    /// All that is seen of it.
    fn seen(&self) -> Value {
        let chat = &self.talk.chat;
        let turns = chat.turns.iter().zip(self.rows()).map(|(turn, rows)| {
            let (mut head, _) = shape::head(chat, turn, &SHORT);
            head.insert("r".into(), rows.into());
            Value::from(head)
        });
        let mut meta = shape::meta(&self.talk, self.now);
        // Those are there for every chat, and are the same each time.
        for key in ["wfs", "bg", "ultra", "ultraOk", "cwd", "t0"] {
            meta.as_object_mut().unwrap().remove(key);
        }
        json!({
            "title": self.talk.title,
            "meta": meta,
            "commands": shape::commands(chat),
            "turns": turns.collect::<Vec<_>>(),
        })
    }
}

fn able() -> Value {
    json!({
        "protocolVersion": 1,
        "agentCapabilities": {
            "loadSession": true,
            "promptCapabilities": { "image": true },
            "sessionCapabilities": { "resume": {}, "list": {} },
        },
    })
}

/// What is the same whoever says it.
fn meant(line: &Value) -> Value {
    let mut line = line.clone();
    if line["method"].is_string() {
        line["id"].take();
    }
    for key in ["clientInfo", "clientCapabilities"] {
        line["params"][key].take();
    }
    line
}

fn play(name: &str) -> (Play, Vec<Value>) {
    let place = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/agents/opencode");
    let all = std::fs::read_to_string(place.join(format!("{name}.ndjson"))).unwrap();
    let all = all
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).unwrap());
    let all: Vec<Value> = all.collect();
    let mut play = Play::new();
    let (mut asks, mut told) = (Vec::new(), Vec::new());
    // The number of each request then, and now.
    let mut numbers: HashMap<u64, u64> = HashMap::new();
    let answers_come = |id: u64| {
        all.iter()
            .any(|l| l["from"] == "agent" && l["line"]["id"] == id)
    };
    for said in &all {
        play.until(said["ms"].as_u64().unwrap());
        let (line, params) = (&said["line"], &said["line"]["params"]);
        let method = text(&line["method"]);
        if said["from"] == "agent" {
            let mut line = line.clone();
            if method.is_empty() {
                // `None`: we did not ask for that.
                let Some(now) = numbers.get(&line["id"].as_u64().unwrap()) else {
                    continue;
                };
                line["id"] = (*now).into();
            }
            play.says(line);
            if let Some(ask) = play
                .talk
                .asks
                .last()
                .filter(|_| method.ends_with("permission"))
            {
                asks.push(shape::ask(ask, &SHORT));
            }
            continue;
        }
        if method == "session/list" {
            // That is for a list, not for a chat.
            continue;
        }
        told.push(meant(line));
        match method {
            "initialize" => play.with(Talk::is_seen),
            "session/load" => {
                // Once more, as one that is opened again.
                play = Play::new();
                let id = text(&params["sessionId"]).to_string();
                play.talk.resume(id);
                play.with(Talk::is_seen);
                let hello = all
                    .iter()
                    .find(|l| l["line"]["id"] == 1 && l["from"] == "agent");
                play.says(hello.unwrap()["line"].clone());
                told.truncate(1);
                told.push(meant(line));
            }
            "session/set_config_option" => {
                let value = params["value"].as_str();
                let before = play.sent.len();
                play.with(|talk, now| match text(&params["configId"]) {
                    "model" => talk.set_model(value, now),
                    "mode" => talk.set_mode(value.unwrap(), now),
                    _ => talk.set_effort(value, now),
                });
                if play.sent.len() == before {
                    // It does not offer that, so it is not asked.
                    assert_eq!(value, Some("nonsense"));
                    assert!(play.talk.error.take().unwrap().contains("nonsense"));
                    told.pop();
                    continue;
                }
            }
            "session/prompt" => {
                let words = text(&params["prompt"][0]["text"]).to_string();
                play.with(|talk, now| talk.send(Message::new(words), now));
            }
            "session/cancel" => play.with(Talk::stop),
            "" => {
                let option = text(&line["result"]["outcome"]["optionId"]);
                if let Some(ask) = play.talk.asks.first().map(|ask| ask.id.clone()) {
                    play.with(|talk, now| {
                        assert!(match option {
                            "reject" => talk.deny(&ask, "", now),
                            _ => talk.allow(&ask, option == "always", None, None, now),
                        });
                    });
                }
            }
            _ => {}
        }
        if let Some(id) = line["id"]
            .as_u64()
            .filter(|id| !method.is_empty() && answers_come(*id))
        {
            numbers.insert(id, play.asked(method));
        }
    }
    play.until(play.now + 60_000);
    let sent: Vec<Value> = play.sent.iter().map(meant).collect();
    assert_eq!(sent, told, "{name}: what the agent is told");
    (play, asks)
}

#[test]
fn what_a_real_agent_says_is_shown() {
    let place = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/agents/opencode");
    let mut new = Vec::new();
    for name in [
        "plain",
        "tools",
        "permits",
        "todos",
        "stop",
        "stop_asked",
        "subagent",
        "settings",
        "load",
    ] {
        let (play, asks) = play(name);
        let mut seen = play.seen();
        seen["asked"] = asks.into();
        assert_eq!(play.talk.strange, 0, "{name}");
        assert!(!play.talk.chat.busy, "{name}");
        let file = place.join(format!("{name}.json"));
        match std::fs::read_to_string(&file) {
            Ok(known) => {
                let known: Value = serde_json::from_str(&known).unwrap();
                assert_eq!(seen, known, "{name}");
            }
            Err(_) => {
                let text = serde_json::to_string_pretty(&seen).unwrap() + "\n";
                std::fs::write(&file, text).unwrap();
                new.push(name);
            }
        }
    }
    assert!(new.is_empty(), "written, look at them: {new:?}");
}

#[test]
fn a_real_list_of_conversations_is_read() {
    let place = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/agents/opencode");
    let all = std::fs::read_to_string(place.join("load.ndjson")).unwrap();
    let mut all = all
        .lines()
        .map(|l| serde_json::from_str::<Value>(l).unwrap()["line"].clone());
    let list = all
        .find(|line| line["result"]["sessions"].is_array())
        .unwrap();
    let mut acp = Acp::new(&OPENCODE, CWD);
    acp.begins(&Start {
        lists: Some(String::new()),
        ..Start::default()
    });
    let hello = json!({ "jsonrpc": "2.0", "id": 1, "result": able() });
    let asked = acp.heard(&hello.to_string()).unwrap();
    let asked = written(&asked.write[0]);
    assert_eq!(
        (&asked["method"], &asked["params"]),
        (&json!("session/list"), &json!({ "cwd": CWD }))
    );
    let list = json!({ "jsonrpc": "2.0", "id": 2, "result": list["result"] });
    let said = acp.heard(&list.to_string()).unwrap().said;
    let [Said::Past(past, Some(_))] = &said[..] else {
        panic!("{said:?}");
    };
    assert_eq!(
        past[..],
        [Past {
            id: "ses_d29034facffevLLqgdY11Sqp4O".into(),
            title: Some("notes.txt step-by-step edits".into()),
            at: Some(1_798_903_232_615),
            cwd: CWD.into(),
        }]
    );
}

// ---- what no recording has -------------------------------------------------------------

fn last(play: &Play) -> &Value {
    play.sent.last().unwrap()
}

fn sends(play: &mut Play, words: &str) {
    play.with(|talk, now| talk.send(Message::new(words.into()), now));
}

fn notes(play: &Play) -> Vec<String> {
    let rows = play.rows().concat();
    let notes = rows.iter().filter(|row| row["t"] == "note");
    notes.map(|row| text(&row["x"]).to_string()).collect()
}

#[test]
fn why_it_does_not_start_is_said() {
    // The person has written something, and it is not sent.
    let mut play = Play::new();
    sends(&mut play, "one");
    play.answers("initialize", able());
    play.refuses("session/new", -32000, "Authentication required");
    let why = "OpenCode is not signed in. Run `opencode auth login` in a terminal, then try again.";
    assert_eq!(play.talk.error.as_deref(), Some(why));
    assert_eq!(notes(&play), [format!("Could not send: {why}")]);
    assert_eq!(play.done, [Do::Rest], "its process is ended");
    assert!(!play.talk.is_starting() && play.talk.status() == Status::Idle);
    // It is not started again by someone who looks, but with the next message.
    play.with(Talk::is_seen);
    assert!(!play.talk.is_starting());
    sends(&mut play, "two");
    assert!(play.talk.is_starting());
    play.answers("initialize", json!({ "protocolVersion": 2 }));
    assert!(play
        .talk
        .error
        .as_deref()
        .unwrap()
        .contains("another language"));

    // Nobody has written anything: the chat itself stays empty.
    let mut play = Play::new();
    play.with(Talk::is_seen);
    play.with(|talk, now| talk.ended(Some(1), "no config\n", now));
    assert_eq!(
        play.talk.error.as_deref(),
        Some("OpenCode stopped (exit 1).\nno config")
    );
    assert!(play.talk.chat.turns.is_empty());

    // It says nothing.
    let mut play = Play::new();
    play.with(Talk::is_seen);
    play.until(29_999);
    assert!(play.done.is_empty());
    play.until(30_000);
    assert_eq!(play.done, [Do::End]);
    play.with(|talk, now| talk.ended(None, "waits\n", now));
    let why = "OpenCode took too long to start.\nwaits";
    assert_eq!(play.talk.error.as_deref(), Some(why));
}

#[test]
fn a_message_waits_for_what_was_said_before() {
    let mut play = Play::new();
    play.talk.resume("s1".into());
    // Nobody has looked at it yet.
    sends(&mut play, "three");
    assert_eq!(play.talk.is_taken(), Some("starting"));
    play.answers("initialize", able());
    assert_eq!(last(&play)["method"], "session/load");
    for (whose, words) in [
        ("user", "one"),
        ("agent", "t"),
        ("agent", "wo"),
        ("user", "four"),
    ] {
        let content = json!({ "type": "text", "text": words });
        let kind = format!("{whose}_message_chunk");
        play.update(json!({ "sessionUpdate": kind, "messageId": whose, "content": content }));
    }
    assert!(!play.talk.chat.busy);
    play.answers("session/load", Value::Null);
    let turns = play.talk.chat.turns.iter();
    let said: Vec<_> = turns
        .map(|t| (t.person.as_ref().unwrap().text.as_str(), t.done))
        .collect();
    assert_eq!(said, [("one", true), ("four", true), ("three", false)]);
    assert_eq!(play.rows()[0], [json!({ "t": "text", "x": "two" })]);
    assert_eq!(last(&play)["params"]["prompt"][0]["text"], "three");

    // One that cannot say it again goes on without.
    let mut play = Play::new();
    play.talk.resume("s1".into());
    play.with(Talk::is_seen);
    let mut able = able();
    able["agentCapabilities"]["loadSession"] = false.into();
    play.answers("initialize", able.clone());
    assert_eq!(last(&play)["method"], "session/resume");
    // And one that cannot even do that says so.
    let mut play = Play::new();
    play.talk.resume("s1".into());
    play.with(Talk::is_seen);
    able["agentCapabilities"]["sessionCapabilities"].take();
    play.answers("initialize", able);
    assert!(play.talk.error.as_deref().unwrap().contains("cannot go on"));
}

#[test]
fn it_rests_and_goes_on_as_it_was() {
    let mut play = Play::new().begun();
    play.talk.rests_after = 1_000;
    sends(&mut play, "one");
    play.with(|talk, now| talk.set_mode("plan", now));
    play.with(|talk, now| talk.set_effort(Some("high"), now));
    play.text("yes");
    play.answers("session/prompt", json!({ "stopReason": "end_turn" }));
    play.now = 10;
    play.with(|_, _| {});
    play.until(1_010);
    assert_eq!(play.done, [Do::Knows, Do::MayRest]);
    // Something that it has started still runs.
    play.with(|talk, now| assert!(!talk.may_end(false, now)));
    assert!(play.talk.runs());
    play.until(2_010);
    play.with(|talk, now| assert!(talk.may_end(true, now)));
    assert!(!play.talk.runs() && play.talk.error.is_none());
    // What was said is still here, so it is not asked for.
    play.sent.clear();
    play.with(Talk::is_seen);
    assert!(play.sent.is_empty());
    sends(&mut play, "two");
    play.answers("initialize", able());
    assert_eq!(last(&play)["method"], "session/resume");
    assert_eq!(last(&play)["params"]["sessionId"], "s1");
    let mode = json!({ "availableModes": [{ "id": "build", "name": "B" }, { "id": "plan", "name": "P" }], "currentModeId": "build" });
    play.answers("session/resume", json!({ "modes": mode }));
    // An agent that only has modes, as they were at first.
    assert_eq!(last(&play)["method"], "session/set_mode");
    assert_eq!(
        last(&play)["params"],
        json!({ "sessionId": "s1", "modeId": "plan" })
    );
    assert!(play.talk.is_starting());
    play.answers("session/set_mode", json!({}));
    assert_eq!(last(&play)["params"]["prompt"][0]["text"], "two");
    assert_eq!(
        play.talk.error.as_deref(),
        Some("Could not switch effort: OpenCode does not have \"high\"")
    );
}

#[test]
fn what_is_chosen_is_what_the_agent_has() {
    let mut play = Play::new();
    play.talk.want_model = Some("a/two".into());
    play = play.begun();
    // It was opened with a model.
    assert_eq!(last(&play)["params"]["value"], "a/two");
    play.with(|talk, now| talk.set_effort(Some("low"), now));
    play.refuses("session/set_config_option", -32602, "no such model");
    assert_eq!(
        play.talk.error.as_deref(),
        Some("Could not switch model: no such model")
    );
    assert_eq!(play.talk.want_model.as_deref(), Some("a/one"));
    // What was chosen meanwhile comes before the first message.
    assert_eq!(last(&play)["params"]["value"], "low");
    assert!(play.talk.runs());
    let chat = &play.talk.chat;
    assert_eq!(
        (chat.mode.as_str(), chat.levels.len(), chat.modes.len()),
        ("build", 2, 2)
    );
    assert!(chat.takes_model("a/two") && !chat.takes_model("opus"));
    // Nobody chooses: that is a level of its own here.
    play.with(|talk, now| talk.set_effort(None, now));
    assert_eq!(last(&play)["params"]["value"], "default");
    assert_eq!(play.talk.chat.effort, None);
    play.update(json!({ "sessionUpdate": "current_mode_update", "currentModeId": "plan" }));
    assert_eq!(play.talk.chat.mode, "plan");

    // It may choose something else by itself. The next one begins with that.
    play.answers("session/set_config_option", json!({}));
    let all = json!([{ "value": "b/new", "name": "New" }, { "value": "b/high", "name": "High" }]);
    play.update(
        json!({ "sessionUpdate": "config_option_update", "configOptions": [
        { "id": "m", "category": "model", "currentValue": "b/new", "options": all },
        { "id": "e", "category": "thought_level", "currentValue": "b/high", "options": all },
        { "id": "s", "category": "mode", "currentValue": "b/new", "options": all },
    ] }),
    );
    let meta = &play.seen()["meta"];
    assert_eq!(
        [
            &meta["model"],
            &meta["modelName"],
            &meta["effort"],
            &meta["mode"]
        ],
        ["b/new", "New", "b/high", "b/new"]
    );
    play.talk.rests_after = 1_000;
    sends(&mut play, "one");
    play.answers("session/prompt", json!({ "stopReason": "end_turn" }));
    play.until(1_000);
    play.with(|talk, now| assert!(talk.may_end(true, now)));
    sends(&mut play, "two");
    let start = play.start.as_ref().unwrap();
    assert_eq!(
        (
            start.model.as_deref(),
            start.mode.as_deref(),
            start.effort.as_deref()
        ),
        (Some("b/new"), Some("b/new"), Some("b/high"))
    );
}

fn wants(play: &mut Play, id: u64, options: &[(&str, &str)]) {
    let options = options.iter();
    let options =
        options.map(|(kind, name)| json!({ "optionId": kind, "kind": kind, "name": name }));
    let call = json!({ "toolCallId": format!("t{id}"), "kind": "execute", "title": "ls", "rawInput": { "command": "ls -l" } });
    let params =
        json!({ "sessionId": "other", "toolCall": call, "options": options.collect::<Vec<_>>() });
    play.says(json!({ "jsonrpc": "2.0", "id": id, "method": "session/request_permission", "params": params }));
}

const ONCE: (&str, &str) = ("allow_once", "Once");
const ALWAYS: (&str, &str) = ("allow_always", "From now on");
const NO: (&str, &str) = ("reject_once", "No");

#[test]
fn nothing_is_allowed_that_was_not_asked_for() {
    let mut play = Play::new().begun();
    sends(&mut play, "one");
    let outcome = |play: &Play| last(play)["result"]["outcome"]["optionId"].clone();
    let allow = |play: &mut Play, always| {
        let id = play.talk.asks[0].id.clone();
        play.with(|talk, now| assert!(talk.allow(&id, always, None, None, now)));
    };
    wants(&mut play, 0, &[ONCE, ALWAYS, NO]);
    assert_eq!(
        play.talk.asks[0].always.as_ref().unwrap().label,
        "From now on"
    );
    allow(&mut play, true);
    assert_eq!(outcome(&play), "allow_always");
    // Without a button for it nobody can have meant it.
    wants(&mut play, 1, &[ONCE, NO]);
    assert_eq!(play.talk.asks[0].always, None);
    allow(&mut play, true);
    assert_eq!(outcome(&play), "allow_once");
    // It can only be allowed for good: the card says so.
    wants(&mut play, 2, &[ALWAYS, NO]);
    assert_eq!(
        shape::ask(&play.talk.asks[0], &SHORT)["d"],
        "ls -l (From now on)"
    );
    allow(&mut play, false);
    assert_eq!(outcome(&play), "allow_always");
    // An answer to one that is over is none.
    play.with(|talk, now| assert!(!talk.allow("acp-1", false, None, None, now)));

    // What nobody understands, and what nobody can keep up with, is refused.
    wants(&mut play, 3, &[NO]);
    assert_eq!(
        last(&play)["result"]["outcome"],
        json!({ "outcome": "cancelled" })
    );
    assert!(play.talk.asks.is_empty());
    for id in 10..43 {
        wants(&mut play, id, &[ONCE, NO]);
    }
    assert_eq!(
        (play.talk.asks.len(), last(&play)["id"].as_u64()),
        (32, Some(42))
    );
    assert_eq!(notes(&play).len(), 2);
    play.says(json!({ "jsonrpc": "2.0", "id": 50, "method": "fs/read_text_file", "params": {} }));
    assert_eq!(last(&play)["error"]["code"], -32601);

    // All of them are answered when it is stopped.
    play.sent.clear();
    play.with(Talk::stop);
    assert_eq!(play.sent[0]["method"], "session/cancel");
    assert!(play.sent[0]["id"].is_null());
    assert_eq!(play.sent.len(), 33);
    assert!(play.sent[1..]
        .iter()
        .all(|line| line["result"]["outcome"]["outcome"] == "cancelled"));
}

#[test]
fn why_it_was_refused_is_the_next_message() {
    let mut play = Play::new().begun();
    sends(&mut play, "one");
    wants(&mut play, 0, &[ONCE, NO]);
    let id = play.talk.asks[0].id.clone();
    play.with(|talk, now| assert!(talk.deny(&id, " use rg ", now)));
    assert_eq!(last(&play)["result"]["outcome"]["optionId"], "reject_once");
    assert_eq!(play.talk.queued().unwrap().message.text, "use rg");
    play.answers("session/prompt", json!({ "stopReason": "cancelled" }));
    assert_eq!(notes(&play), ["Stopped, because that was not allowed."]);
    assert_eq!(last(&play)["params"]["prompt"][0]["text"], "use rg");
}

#[test]
fn how_a_turn_ends_is_shown() {
    let end = |answer: &dyn Fn(&mut Play)| {
        let mut play = Play::new().begun();
        sends(&mut play, "one");
        play.with(|talk, now| talk.queue(Message::new("two".into()), now));
        answer(&mut play);
        (
            notes(&play),
            play.talk.queued().is_some_and(|queued| queued.held),
        )
    };
    let stops = |why: &'static str| {
        end(&move |play| play.answers("session/prompt", json!({ "stopReason": why })))
    };
    assert_eq!(stops("end_turn"), (vec![], false));
    assert_eq!(stops("something new"), (vec![], false));
    for why in ["max_tokens", "max_turn_requests", "refusal", "cancelled"] {
        let (notes, held) = stops(why);
        assert_eq!((notes.len(), held), (1, true), "{why}");
    }
    let (notes, held) = end(&|play| play.refuses("session/prompt", -32603, "no credit"));
    assert_eq!((notes, held), (vec!["no credit".to_string()], true));
}

#[test]
fn one_that_does_not_stop_is_ended() {
    let mut play = Play::new().begun();
    play.done.clear();
    sends(&mut play, "one");
    play.now = 1_000;
    play.with(Talk::stop);
    play.until(10_999);
    assert!(play.done.is_empty());
    play.until(11_000);
    assert_eq!(play.done, [Do::End]);
    play.with(|talk, now| talk.ended(Some(143), "", now));
    assert_eq!(notes(&play), ["OpenCode did not stop, so it was ended."]);
    // It goes on with the next message.
    sends(&mut play, "two");
    play.answers("initialize", able());
    assert_eq!(last(&play)["method"], "session/resume");

    // With one that does, nobody is ended.
    let mut play = Play::new().begun();
    play.done.clear();
    sends(&mut play, "one");
    play.with(Talk::stop);
    play.answers("session/prompt", json!({ "stopReason": "cancelled" }));
    play.until(60_000);
    assert_eq!(
        (play.done.len(), notes(&play)),
        (0, vec!["Stopped.".to_string()])
    );
}

#[test]
fn what_it_does_by_itself_is_over_when_it_is_quiet() {
    let mut play = Play::new().begun();
    sends(&mut play, "one");
    play.answers("session/prompt", json!({ "stopReason": "end_turn" }));
    play.text("By ");
    assert_eq!(play.talk.status(), Status::Working);
    play.until(4_999);
    play.text("myself");
    play.until(9_998);
    assert!(play.talk.chat.busy);
    play.until(9_999);
    assert_eq!(
        (play.talk.chat.busy, play.talk.shown),
        (false, Status::Done)
    );
    assert_eq!(play.rows()[1], [json!({ "t": "text", "x": "By myself" })]);
    // More of it after that is not lost.
    play.text("again");
    assert_eq!(play.rows()[2], [json!({ "t": "text", "x": "again" })]);
    // A tool may take longer.
    let call = |status: &str| json!({ "sessionUpdate": "tool_call", "toolCallId": "t", "kind": "execute", "title": "make", "status": status });
    play.update(call("in_progress"));
    play.until(60_000);
    assert!(play.talk.chat.busy);
    play.update(call("completed"));
    // A message does not have to wait for it, and has a turn of its own.
    assert_eq!(play.talk.is_taken(), None);
    sends(&mut play, "two");
    assert_eq!(last(&play)["params"]["prompt"][0]["text"], "two");
    play.text("yes");
    assert_eq!(
        play.rows().last().unwrap()[..],
        [json!({ "t": "text", "x": "yes" })]
    );
    assert_eq!(play.talk.is_taken(), Some("busy"));
    play.until(120_000);
    assert!(
        play.talk.chat.busy,
        "a turn that was asked for has no such end"
    );
}

#[test]
fn pictures_go_to_an_agent_that_takes_them() {
    let message = || {
        let picture = |name: &str| crate::chat::model::Picture {
            mime: "image/png".into(),
            whole: crate::chat::model::Whole::File(Path::new("/up").join(name)),
            small: None,
        };
        Message {
            text: "see \"this\"".into(),
            pictures: vec![picture("a.png"), picture("b.png")],
            cid: None,
        }
    };
    let mut play = Play::new().begun();
    play.with(|talk, now| talk.send(message(), now));
    let image = |path: &str| json!({ "type": "image", "mimeType": "image/png", "data": path });
    let words = json!({ "type": "text", "text": "see \"this\"" });
    let all = json!([image("</up/a.png>"), image("</up/b.png>"), words]);
    assert_eq!(
        last(&play)["params"],
        json!({ "sessionId": "s1", "prompt": all })
    );

    let mut play = Play::new();
    play.with(Talk::is_seen);
    play.answers("initialize", json!({ "protocolVersion": 1 }));
    play.answers("session/new", json!({ "sessionId": "s1" }));
    play.with(|talk, now| talk.send(message(), now));
    let words = "see \"this\"\n\nAttached files: /up/a.png, /up/b.png";
    assert_eq!(
        last(&play)["params"]["prompt"],
        json!([{ "type": "text", "text": words }])
    );
}

#[test]
fn a_plan_is_one_list_until_something_comes_after_it() {
    let mut play = Play::new().begun();
    sends(&mut play, "one");
    let plan = |play: &mut Play, now: &str| {
        let entries = json!([{ "content": "Look", "priority": "high", "status": now }]);
        play.update(json!({ "sessionUpdate": "plan", "entries": entries }));
    };
    plan(&mut play, "pending");
    plan(&mut play, "in_progress");
    play.text("so");
    plan(&mut play, "completed");
    let rows = play.rows().concat();
    let list = |now: &str| json!({ "t": "tool", "n": "TodoWrite", "v": "Update todos", "d": "1 item", "s": "ok", "todos": [[now, "Look"]] });
    let words = json!({ "t": "text", "x": "so" });
    assert_eq!(rows, [list("in_progress"), words, list("completed")]);
}

#[test]
fn messages_without_a_name_end_where_a_tool_begins() {
    let mut play = Play::new().begun();
    sends(&mut play, "one");
    play.text("a");
    play.text("b");
    let call = json!({ "sessionUpdate": "tool_call", "toolCallId": "t", "title": "Look up", "kind": "fetch", "rawInput": { "url": "https://x.y" } });
    play.update(call);
    let found = json!([{ "type": "content", "content": { "type": "text", "text": "found" } }]);
    play.update(json!({ "sessionUpdate": "tool_call_update", "toolCallId": "t", "status": "failed", "content": found }));
    play.text("c");
    let rows = play.rows().concat();
    assert_eq!(rows[0], json!({ "t": "text", "x": "ab" }));
    let call = json!({ "t": "tool", "n": "WebFetch", "v": "Fetch", "d": "https://x.y", "s": "err", "out": "found" });
    assert_eq!(rows[1..], [call, json!({ "t": "text", "x": "c" })]);
}

#[test]
fn what_it_should_never_say_does_no_harm() {
    let mut play = Play::new().begun();
    sends(&mut play, "one");
    let update = |what: Value| json!({ "method": "session/update", "params": { "sessionId": "s1", "update": what } });
    for line in [
        json!({ "method": "session/update" }),
        json!({ "id": 99, "result": {} }),
        update(Value::Null),
        update(json!({ "sessionUpdate": "tool_call" })),
        update(
            json!({ "sessionUpdate": "tool_call_update", "toolCallId": "new", "content": 3, "locations": {}, "rawInput": [] }),
        ),
        update(
            json!({ "sessionUpdate": "agent_message_chunk", "content": { "type": "image", "data": "x" } }),
        ),
        update(json!({ "sessionUpdate": "plan", "entries": "x" })),
        update(json!({ "sessionUpdate": "usage_update", "used": -1, "size": "x", "cost": 3 })),
        update(
            json!({ "sessionUpdate": "config_option_update", "configOptions": [{ "category": "model" }, 3] }),
        ),
        update(json!({ "sessionUpdate": "what_comes_next" })),
        json!({ "jsonrpc": "2.0", "id": 7, "method": "session/request_permission" }),
    ] {
        play.says(line);
    }
    play.with(|talk, now| talk.line("npm warn", now));
    assert_eq!(play.talk.strange, 1);
    // Another conversation of the same agent is none of this chat.
    let other = json!({ "sessionUpdate": "agent_message_chunk", "content": { "type": "text", "text": "no" } });
    play.says(
        json!({ "method": "session/update", "params": { "sessionId": "s2", "update": other } }),
    );
    play.text("yes");
    let rows = play.rows().concat();
    assert_eq!(rows.last().unwrap(), &json!({ "t": "text", "x": "yes" }));
    assert!(!rows.contains(&json!({ "t": "text", "x": "no" })));
    // And calls that never end are not kept for ever.
    for n in 0..1_000 {
        play.update(json!({ "sessionUpdate": "tool_call", "toolCallId": format!("x{n}") }));
    }
    assert!(play.talk.chat.busy);
}
