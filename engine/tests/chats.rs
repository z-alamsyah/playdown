//! Chats with a made-up Claude Code (`claude.py`), as a client sees them.
#![cfg(feature = "demo")]

mod common;

use common::chat::{with_claude, Chat};
use common::*;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// An engine with a folder open in it, and a client.
struct Work {
    desktop: Desktop,
    ws: Value,
    rows: Vec<Value>,
    infos: BTreeMap<String, Value>,
    chats: BTreeMap<String, Chat>,
    // Dropped last: it stops the engine.
    place: Place,
}

impl Work {
    fn new(name: &str) -> Work {
        Work::start(Work::place(name))
    }

    fn place(name: &str) -> Place {
        let place = Place::new(name);
        with_claude(&place);
        fs::create_dir(place.person().join("work")).unwrap();
        place
    }

    fn start(place: Place) -> Work {
        Work::start_with(place, &[])
    }

    fn start_with(place: Place, vars: &[(&str, &str)]) -> Work {
        let mut start = place.command("start");
        start.env("SHELL", "/bin/sh").envs(vars.iter().copied());
        assert!(start.output().unwrap().status.success());
        let mut desktop = Desktop::open(&place);
        let folder = place.person().join("work");
        let ws = desktop.ask("workspace_open", json!({ "path": folder }))["ws"].clone();
        Work {
            desktop,
            ws,
            rows: Vec::new(),
            infos: BTreeMap::new(),
            chats: BTreeMap::new(),
            place,
        }
    }

    /// The same place, after the engine was stopped and started.
    fn again(self) -> Work {
        let Work { place, desktop, .. } = self;
        drop(desktop);
        place.ok("stop");
        Work::start(place)
    }

    fn folder(&self) -> PathBuf {
        fs::canonicalize(self.place.person().join("work")).unwrap()
    }

    fn hear(&mut self) -> Value {
        let event = self.desktop.next().expect("a message");
        let id = event["id"].as_str().unwrap_or_default().to_string();
        match event["ev"].as_str().unwrap_or_default() {
            "sessions" => self.rows = event["sessions"].as_array().unwrap().clone(),
            "session_info" => drop(self.infos.insert(id, event.clone())),
            "ui" => self.chats.entry(id).or_default().take(&event),
            _ => {}
        }
        event
    }

    fn until(&mut self, what: &str, is: impl Fn(&Work) -> bool) {
        let end = Instant::now() + Duration::from_secs(20);
        while !is(self) {
            assert!(Instant::now() < end, "waited in vain: {what}");
            self.hear();
        }
    }

    fn answer(&mut self, cmd: &str, args: Value) -> Result<Value, String> {
        let ask = json!({ "op": "rpc", "rid": cmd, "cmd": cmd, "args": args });
        self.desktop.say(ask);
        loop {
            let event = self.hear();
            if event["ev"] == "rpc_result" {
                assert_eq!(event["rid"], cmd);
                return match event["ok"] == true {
                    true => Ok(event["result"].clone()),
                    false => Err(event["error"].as_str().unwrap().into()),
                };
            }
        }
    }

    fn ask(&mut self, cmd: &str, args: Value) -> Value {
        self.answer(cmd, args.clone())
            .unwrap_or_else(|why| panic!("{cmd} {args}: {why}"))
    }

    fn id(&mut self, cmd: &str, args: Value) -> String {
        self.ask(cmd, args)["id"].as_str().unwrap().into()
    }

    /// Open one, and show it.
    fn chat(&mut self, args: Value) -> String {
        let id = self.id("chat_open", args);
        self.shows(&id);
        id
    }

    fn shows(&mut self, id: &str) {
        self.chats.remove(id);
        self.desktop.say(json!({ "op": "ui_attach", "id": id }));
        let of = id.to_string();
        self.until("the chat", |work| work.chats.contains_key(&of));
    }

    fn says(&mut self, id: &str, text: &str) {
        self.desktop
            .say(json!({ "op": "ui_send", "id": id, "text": text }));
    }

    /// Say something, and wait for the answer.
    fn talks(&mut self, id: &str, text: &str) -> &str {
        let before = self.chats[id].turns.len();
        self.says(id, text);
        let of = id.to_string();
        self.until(text, |work| {
            work.chats[&of].turns.len() > before && work.chats[&of].rests()
        });
        self.chats[id].last()
    }

    fn row(&self, id: &str) -> &Value {
        let row = self.rows.iter().find(|row| row["id"] == id);
        row.unwrap_or(&Value::Null)
    }

    fn ids(&self) -> Vec<&str> {
        self.rows
            .iter()
            .map(|row| row["id"].as_str().unwrap())
            .collect()
    }

    fn session(&self, id: &str) -> String {
        self.chats[id].meta["sid"].as_str().unwrap().into()
    }
}

#[test]
fn a_chat_is_opened_answered_and_goes_on_after_a_restart() {
    let mut work = Work::new("chat");
    let ws = work.ws.clone();
    let status = work.ask("claude_status", json!({}));
    let known = json!({ "found": true, "version": "2.1.92", "signed_in": true, "plan": "max" });
    assert_eq!(status, known);
    let id = work.chat(json!({ "ws": ws, "mode": "plan" }));
    let of = id.clone();
    work.until("its row", |work| !work.row(&of).is_null());
    let row = work.row(&id).clone();
    assert_eq!(
        (&row["kind"], &row["label"], &row["status"], &row["ws"]),
        (&json!("claude-ui"), &json!("Claude"), &json!("idle"), &ws)
    );
    // It has what a terminal of the person has.
    assert_eq!(work.talks(&id, "say PD_TEST"), "PD_TEST=from the shell");
    let session = work.session(&id);
    let of = id.clone();
    work.until("its status", |work| {
        work.row(&of)["status"] == "done"
            && work
                .infos
                .get(&of)
                .is_some_and(|i| i["context_left"].is_f64())
    });
    assert_eq!(work.row(&id)["title"], "say PD_TEST");
    assert_eq!(work.infos[&id]["model"], "Opus 5.5");
    let detail = work.ask("session_detail", json!({ "id": id }));
    assert_eq!(
        (&detail["kind"], &detail["name"]),
        (&json!("chat"), &json!("say PD_TEST"))
    );
    let about = &detail["claude"];
    assert_eq!(
        (&about["session_id"], &about["mode"]),
        (&json!(session), &json!("plan"))
    );
    assert_eq!(
        (&about["model"], &about["context_size"]),
        (&json!("Opus 5.5"), &json!(200_000))
    );
    // Claude Code itself, which runs on between turns.
    assert!(detail["now"]["mem"].as_u64() > Some(1 << 20), "{detail}");

    // The same conversation once more is the same chat.
    let again = work.id("chat_open", json!({ "resume": session }));
    assert_eq!(again, id);
    work.desktop
        .say(json!({ "op": "rename", "id": id, "name": "Mine" }));
    let of = id.clone();
    work.until("its name", |work| work.row(&of)["custom"] == "Mine");

    let empty = work.id("chat_open", json!({}));
    let mut work = work.again();
    let lost = work.ask("sessions_lost", json!({}));
    let row = json!({ "id": id, "kind": "chat", "name": "Mine", "ws": ws, "cwd": work.folder(), "session_id": session });
    assert_eq!(
        lost,
        json!({ "crashed": false, "sessions": [row] }),
        "not {empty}, which has nothing in it"
    );
    work.ask("sessions_reopen", json!({ "ids": [id] }));
    work.shows(&id);
    assert_eq!(work.chats[&id].last(), "PD_TEST=from the shell");
    assert_eq!(work.talks(&id, "Hello again"), "You said: Hello again");
    assert_eq!(work.session(&id), session);
    let of = id.clone();
    work.until("its row", |work| work.row(&of)["custom"] == "Mine");
}

#[test]
fn it_asks_before_it_runs_something_and_can_be_stopped() {
    let mut work = Work::new("ask");
    let id = work.chat(json!({}));
    let of = id.clone();
    work.says(&id, "run echo $((40 + 2))");
    work.until("a question", |work| work.row(&of)["status"] == "blocked");
    assert_eq!(work.row(&id)["pv"]["cmd"], "echo $((40 + 2))");
    let first = work.row(&id)["pv"]["r"].clone();
    // Nobody is asked whether a terminal has something to do meanwhile.
    let why = work
        .answer("chat_as_terminal", json!({ "id": id }))
        .unwrap_err();
    assert_eq!(why, "Claude is working");
    work.desktop
        .say(json!({ "op": "ui_allow", "id": id, "req": first }));
    work.until("the answer", |work| {
        work.chats[&of].last() == "It ran." && work.chats[&of].rests()
    });
    let ran = work.chats[&id].turns[&0]["rows"][0].clone();
    assert_eq!(
        (&ran["n"], &ran["out"]),
        (&json!("Bash"), &json!("42")),
        "{ran}"
    );
    work.until("its row", |work| work.row(&of)["status"] == "done");
    let whole = json!({ "id": id, "ix": 0, "path": [0], "part": "out" });
    assert_eq!(work.ask("ui_row", whole)["text"], "42");

    // What it has started ends with the turn, and with the chat.
    let file = work.folder().join("pid");
    for close in [false, true] {
        let _ = fs::remove_file(&file);
        work.says(&id, "run echo $$ > pid; exec sleep 300");
        work.until("a question", |work| work.row(&of)["status"] == "blocked");
        let ask = work.row(&id)["pv"]["r"].clone();
        work.desktop
            .say(json!({ "op": "ui_allow", "id": id, "req": ask }));
        let mut pid = 0;
        until("the command", || {
            let said = fs::read_to_string(&file).unwrap_or_default();
            pid = said.trim().parse().unwrap_or(0);
            pid > 0
        });
        let op = if close { "close" } else { "interrupt" };
        work.desktop.say(json!({ "op": op, "id": id }));
        assert!(gone_within(pid, Duration::from_secs(8)), "{op}");
        if !close {
            work.until("its end", |work| work.row(&of)["status"] == "done");
        }
    }
    work.until("no row", |work| work.row(&of).is_null());
    let why = work
        .answer("session_detail", json!({ "id": id }))
        .unwrap_err();
    assert_eq!(why, "no such session");
}

/// It takes some hundred MB while it only waits.
#[test]
fn claude_code_ends_when_there_is_nothing_to_do_and_goes_on_with_a_message() {
    let place = Work::place("rests");
    let mut work = Work::start_with(place, &[("PLAYDOWN_ENGINE_REST_MS", "1500")]);
    let id = work.chat(json!({ "mode": "plan" }));
    assert_eq!(work.talks(&id, "Hello"), "You said: Hello");
    let session = work.session(&id);
    let runs = |work: &mut Work| {
        let detail = work.ask("session_detail", json!({ "id": id }));
        assert_ne!(detail["status"], "working");
        detail["now"]["mem"] != 0
    };
    let ends = |work: &mut Work| {
        let end = Instant::now() + Duration::from_secs(15);
        while runs(work) {
            assert!(Instant::now() < end, "it still runs");
            std::thread::sleep(Duration::from_millis(50));
        }
    };
    assert!(runs(&mut work));
    ends(&mut work);
    // Nobody has to know of it.
    assert_eq!(work.row(&id)["status"], "done");
    assert_eq!(work.chats[&id].last(), "You said: Hello");
    assert!(work.infos[&id].get("failed").is_none());
    assert_eq!(work.talks(&id, "Hello again"), "You said: Hello again");
    assert_eq!(work.session(&id), session);
    assert_eq!(work.chats[&id].meta["mode"], "plan");
    assert_eq!(work.chats[&id].turns.len(), 2);

    // A question waits for as long as it takes.
    let of = id.clone();
    work.says(&id, "run echo $((40 + 2))");
    work.until("a question", |work| work.row(&of)["status"] == "blocked");
    std::thread::sleep(Duration::from_secs(3));
    let ask = work.row(&id)["pv"]["r"].clone();
    work.desktop
        .say(json!({ "op": "ui_allow", "id": id, "req": ask }));
    work.until("the answer", |work| work.chats[&of].last() == "It ran.");
    ends(&mut work);
}

#[test]
#[cfg(target_os = "macos")]
fn the_computer_is_awake_while_an_agent_works() {
    let mut work = Work::new("awake");
    let state = |mode: Value, held: bool| json!({ "mode": mode, "held": held, "display": false, "until": null });
    assert_eq!(
        work.ask("keep_awake_get", json!({})),
        state(json!("off"), false)
    );
    let wants = json!({ "mode": "agents" });
    assert_eq!(
        work.ask("keep_awake_set", wants),
        state(json!("agents"), false)
    );
    let id = work.chat(json!({}));
    work.says(&id, "wait");
    while work.hear()["state"] != state(json!("agents"), true) {}
    let listed = std::process::Command::new("/usr/bin/pmset")
        .args(["-g", "assertions"])
        .output()
        .unwrap();
    let engine = format!("pid {}(", work.place.pid());
    let listed = String::from_utf8_lossy(&listed.stdout).into_owned();
    let mut own = listed.lines().filter(|line| line.contains(&engine));
    assert!(own.any(|line| line.contains("Playdown: keep awake")));
    let why = work.answer("keep_awake_set", json!({ "mode": "on" }));
    assert_eq!(why.unwrap_err(), "bad arguments");
    // The choice is there after a restart, and is no setting of a client.
    let mut work = work.again();
    assert_eq!(
        work.ask("keep_awake_get", json!({})),
        state(json!("agents"), false)
    );
    assert!(work
        .ask("settings_get", json!({}))
        .get("keepAwake")
        .is_none());
    let hidden = json!({ "key": "keepAwake", "value": { "mode": "off", "display": true } });
    let why = work.answer("settings_set", hidden);
    assert_eq!(why.unwrap_err(), "no such setting");
}

#[test]
fn a_message_waits_for_the_end_of_the_turn_if_it_may() {
    let mut work = Work::new("queue");
    let id = work.chat(json!({}));
    let of = id.clone();
    work.says(&id, "run sleep 1");
    work.until("a question", |work| work.row(&of)["status"] == "blocked");
    let ask = work.row(&id)["pv"]["r"].clone();
    let send = |text: &str, cid: &str, queue: bool| {
        let mut send = json!({ "op": "ui_send", "id": of, "text": text, "cid": cid });
        if queue {
            send["queue"] = json!(true);
        }
        send
    };
    let no = |work: &mut Work| loop {
        let event = work.hear();
        if event["ev"] == "ui_ack" {
            return (event["cid"].clone(), event["why"].clone());
        }
    };
    work.desktop.say(send("now", "m-1", false));
    assert_eq!(no(&mut work), (json!("m-1"), json!("busy")));
    work.desktop.say(send("later", "m-2", true));
    work.until("that it waits", |work| {
        work.infos
            .get(&of)
            .is_some_and(|info| info["queued"] == json!({ "text": "later", "cid": "m-2" }))
    });
    work.desktop.say(send("later still", "m-3", true));
    assert_eq!(no(&mut work), (json!("m-3"), json!("queued")));
    // Taken back, and sent once more.
    let back = work.ask("chat_unqueue", json!({ "id": id }));
    assert_eq!(back, json!({ "text": "later", "cid": "m-2" }));
    let why = work
        .answer("chat_unqueue", json!({ "id": id }))
        .unwrap_err();
    assert_eq!(why, "no message waits");
    work.desktop.say(send("later", "m-2", true));
    work.desktop
        .say(json!({ "op": "ui_allow", "id": id, "req": ask }));
    work.until("its answer", |work| {
        work.chats[&of].last() == "You said: later"
    });
    work.until("that none waits", |work| {
        work.infos[&of].get("queued").is_none()
    });
    assert_eq!(work.chats[&id].turns[&1]["cid"], "m-2");

    // After a stop it is the person's again, until they take it back.
    work.until("its end", |work| work.chats[&of].rests());
    work.says(&id, "wait");
    work.until("the turn", |work| work.chats[&of].last() == "I wait.");
    work.desktop.say(send("then this", "m-4", true));
    work.until("that it waits", |work| {
        work.infos[&of].get("queued").is_some()
    });
    work.desktop.say(json!({ "op": "ui_interrupt", "id": id }));
    work.until("that it is held", |work| {
        work.infos[&of]["queued"]["held"] == true
    });
    work.until("its end", |work| work.chats[&of].rests());
    assert_eq!(
        work.ask("chat_unqueue", json!({ "id": id }))["text"],
        "then this"
    );
}

#[test]
fn a_fork_has_what_came_before() {
    let mut work = Work::new("fork");
    let id = work.chat(json!({}));
    for text in ["one", "two", "three"] {
        work.talks(&id, text);
    }
    let session = work.session(&id);
    let last = work.id("chat_open", json!({}));
    let key = work.chats[&id].turns[&2]["k"].clone();
    let fork = work.id("session_fork", json!({ "id": id, "k": key }));
    work.shows(&fork);
    assert_eq!(
        (work.chats[&fork].turns.len(), work.chats[&fork].last()),
        (2, "You said: two")
    );
    let of = fork.clone();
    work.until("its row", |work| !work.row(&of).is_null());
    assert_eq!(
        work.ids(),
        [&*id, &*fork, &*last],
        "right after the one it comes from"
    );
    assert_eq!(work.row(&fork)["title"], "Fork: one");
    // There is nothing yet that a terminal could go on with.
    let why = work
        .answer("chat_as_terminal", json!({ "id": fork }))
        .unwrap_err();
    assert_eq!(why, "send a message first");
    assert_eq!(work.talks(&fork, "other"), "You said: other");
    assert_ne!(work.session(&fork), session);
    assert_eq!(work.chats[&fork].turns.len(), 3);

    // Of all of it, and of one that is closed.
    let all = work.id("session_fork", json!({ "id": session }));
    work.desktop.say(json!({ "op": "close", "id": id }));
    let of = id.clone();
    work.until("no row", |work| work.row(&of).is_null());
    let past = work.id("session_fork", json!({ "id": session }));
    for fork in [&all, &past] {
        work.shows(fork);
        assert_eq!(work.chats[fork].last(), "You said: three");
    }
    // A fork of a fork that has not begun.
    let next = work.id(
        "session_fork",
        json!({ "id": past, "k": work.chats[&past].turns[&1]["k"] }),
    );
    work.shows(&next);
    assert_eq!(work.chats[&next].last(), "You said: one");
    assert_eq!(work.talks(&next, "again"), "You said: again");
    for (args, why) in [
        (json!({ "id": all, "k": "gone" }), "no such message"),
        (json!({ "id": "gone" }), "no such session"),
        (
            json!({ "id": "00000000-0000-4000-8000-00000000beef" }),
            "no such session",
        ),
    ] {
        assert_eq!(work.answer("session_fork", args).unwrap_err(), why);
    }

    // A phone waits for the new one, or is told that none comes.
    let count = work.rows.len();
    let key = work.chats[&all].turns[&1]["k"].clone();
    work.desktop
        .say(json!({ "op": "ui_open", "fork": { "id": all, "k": key }, "cid": "f-1" }));
    work.until("one more", |work| work.rows.len() > count);
    work.desktop
        .say(json!({ "op": "ui_open", "fork": { "id": all, "k": "k999" }, "cid": "f-2" }));
    loop {
        let event = work.hear();
        if event["ev"] == "ui_ack" {
            let no = json!({ "ev": "ui_ack", "id": all, "cid": "f-2", "ok": false, "why": "gone" });
            break assert_eq!(event, no);
        }
    }
}

#[test]
fn a_chat_gets_a_title_from_claude_after_its_first_answer() {
    let mut work = Work::new("title");
    let id = work.chat(json!({}));
    work.talks(&id, "name fix the login");
    let session = work.session(&id);
    let of = id.clone();
    work.until("its title", |work| {
        work.row(&of)["title"] == "Fix The Login"
    });
    // Claude keeps it: it is there when the chat is not open anymore.
    let mut work = work.again();
    let again = work.id("chat_open", json!({ "resume": session }));
    work.until("its title again", |work| {
        work.row(&again)["title"] == "Fix The Login"
    });
}

#[test]
fn a_title_in_the_middle_of_a_long_conversation_is_found() {
    let mut work = Work::new("far");
    let id = work.chat(json!({}));
    work.talks(&id, "write 200000");
    work.talks(&id, "name fix the login");
    let of = id.clone();
    let has = |work: &Work, id: &str| work.row(id)["title"] == "Fix The Login";
    work.until("its title", |work| has(work, &of));
    work.talks(&id, "write 300000");
    let session = work.session(&id);

    // The next engine knows only what is in the file.
    let mut work = work.again();
    let cwd = work.folder();
    work.desktop.say(json!({ "op": "ui_history", "cwd": cwd }));
    let past = work.desktop.event("ui_history").unwrap();
    assert_eq!(past["sessions"][0]["t"], "Fix The Login");
    let again = work.id("chat_open", json!({ "resume": session }));
    work.until("its title again", |work| has(work, &again));
}

#[test]
fn a_conversation_keeps_its_name_when_it_is_closed() {
    let mut work = Work::new("names");
    let past = |work: &mut Work, find: Option<&str>| {
        let cwd = work.folder();
        let ask = json!({ "op": "ui_history", "cwd": cwd, "find": find });
        work.desktop.say(ask);
        let said = work.desktop.event("ui_history").unwrap();
        let rows = said["sessions"].as_array().unwrap().iter();
        rows.map(|row| (row["id"].clone(), row["t"].clone()))
            .collect::<Vec<_>>()
    };
    let name = |work: &mut Work, id: &str, name: &str| {
        let rename = json!({ "op": "rename", "id": id, "name": name });
        work.desktop.say(rename);
        let id = id.to_string();
        let wanted = if name.is_empty() {
            Value::Null
        } else {
            json!(name)
        };
        work.until("its name", |work| work.row(&id)["custom"] == wanted);
    };
    let close = |work: &mut Work, id: &str| {
        work.desktop.say(json!({ "op": "close", "id": id }));
        let id = id.to_string();
        work.until("it to be closed", |work| work.row(&id).is_null());
    };
    // Named before there is a conversation.
    let id = work.chat(json!({}));
    let of = id.clone();
    work.until("its row", |work| !work.row(&of).is_null());
    name(&mut work, &id, "Mine");
    work.talks(&id, "Hello");
    let session = json!(work.session(&id));
    let mine = (session.clone(), json!("Mine"));
    until("the name of the conversation", || {
        past(&mut work, None) == [mine.clone()]
    });
    close(&mut work, &id);
    assert_eq!(past(&mut work, Some("mine")), std::slice::from_ref(&mine));

    // Also in the next engine, wherever it goes on.
    let mut work = work.again();
    assert_eq!(past(&mut work, None), [mine]);
    let fork = work.id("session_fork", json!({ "id": session }));
    let of = fork.clone();
    work.until("the fork", |work| work.row(&of)["title"] == "Fork: Mine");
    close(&mut work, &fork);
    let phone = json!({ "op": "ui_open", "resume": session, "terminal": true, "title": "Hello" });
    work.desktop.say(phone);
    work.until("the terminal", |work| work.ids().len() == 1);
    let id = work.ids()[0].to_string();
    assert_eq!(work.row(&id)["custom"], "Mine");
    until("Claude Code in it", || {
        work.ask("term_claude", json!({ "id": id }))["session_id"] == session
    });
    name(&mut work, &id, "Ours");
    let ours = (session.clone(), json!("Ours"));
    until("the new name of the conversation", || {
        past(&mut work, None) == [ours.clone()]
    });
    close(&mut work, &id);
    let id = work.id("chat_open", json!({ "resume": session }));
    let of = id.clone();
    work.until("the chat", |work| work.row(&of)["custom"] == "Ours");

    name(&mut work, &id, "");
    close(&mut work, &id);
    assert_eq!(past(&mut work, None), [(session, json!("Hello"))]);
}

#[test]
fn a_terminal_becomes_a_chat_and_a_chat_a_terminal() {
    let mut work = Work::new("switch");
    let first = work.id("term_open", json!({}));
    let id = work.id("term_open", json!({}));
    let last = work.id("term_open", json!({}));
    let types = |work: &mut Work, id: &str, line: &str| {
        work.desktop
            .say(json!({ "op": "input", "id": id, "data": b64(&format!("{line}\r")) }));
    };
    assert_eq!(work.ask("term_claude", json!({ "id": id })), Value::Null);
    let why = work
        .answer("term_claude_take", json!({ "id": id }))
        .unwrap_err();
    assert_eq!(why, "no Claude session in this terminal");

    types(&mut work, &id, "claude");
    let is = |work: &mut Work, id: &str, busy: bool| {
        let end = Instant::now() + Duration::from_secs(20);
        loop {
            let found = work.ask("term_claude", json!({ "id": id }));
            if found["busy"] == busy {
                return found;
            }
            assert!(Instant::now() < end, "still {found}");
            std::thread::sleep(Duration::from_millis(50));
        }
    };
    let found = is(&mut work, &id, false);
    assert_eq!(found["cwd"], json!(work.folder()));
    types(&mut work, &id, "Hello");
    types(&mut work, &id, "wait");
    is(&mut work, &id, true);
    let why = work
        .answer("term_claude_take", json!({ "id": id }))
        .unwrap_err();
    assert_eq!(why, "Claude is working");
    types(&mut work, &id, "rest");
    is(&mut work, &id, false);

    work.desktop
        .say(json!({ "op": "rename", "id": id, "name": "Mine" }));
    let chat = work.id("term_claude_take", json!({ "id": id }));
    work.shows(&chat);
    assert_eq!(work.chats[&chat].last(), "You said: Hello");
    assert_eq!(json!(work.session(&chat)), found["session_id"]);
    let of = chat.clone();
    work.until("its row", |work| !work.row(&of).is_null());
    assert_eq!(work.ids(), [&*first, &*chat, &*last]);
    assert_eq!(work.row(&chat)["custom"], "Mine");
    let left = fs::read_dir(work.place.person().join(".claude/sessions"))
        .unwrap()
        .count();
    assert_eq!(left, 0, "it has ended by itself");
    assert_eq!(work.talks(&chat, "From here"), "You said: From here");

    let back = work.id("chat_as_terminal", json!({ "id": chat }));
    let again = is(&mut work, &back, false);
    assert_eq!(again["session_id"], found["session_id"]);
    let of = back.clone();
    work.until("its row", |work| work.row(&of)["custom"] == "Mine");
    assert_eq!(work.ids(), [&*first, &*back, &*last]);
    assert_eq!(work.row(&back)["agent"], true);
    for (cmd, id, why) in [
        ("chat_as_terminal", &*back, "not a chat"),
        ("chat_as_terminal", "gone", "no such session"),
        ("term_claude", &*chat, "no such session"),
    ] {
        assert_eq!(work.answer(cmd, json!({ "id": id })).unwrap_err(), why);
    }
}

#[test]
fn one_that_does_not_start_or_breaks_says_so() {
    let mut work = Work::new("wrong");
    let id = work.chat(json!({}));
    let of = id.clone();
    work.says(&id, "crash");
    work.until("that it failed", |work| {
        work.infos
            .get(&of)
            .is_some_and(|info| info["failed"] == true)
    });
    work.until("why", |work| {
        work.chats[&of].last().contains("something broke")
    });
    // The next message starts it again.
    assert_eq!(work.talks(&id, "Hello"), "You said: Hello");
    work.until("that it is over", |work| {
        work.infos[&of].get("failed").is_none()
    });

    for (args, why) in [
        (json!({ "ws": "gone" }), "no such workspace"),
        (json!({ "cwd": "/nowhere/at/all" }), "no such folder"),
        (
            json!({ "resume": "00000000-0000-4000-8000-00000000beef" }),
            "no such session",
        ),
        (json!({ "resume": "../x" }), "no such session"),
        (json!({ "mode": "careless" }), "bad arguments"),
        (json!({ "model": "a b" }), "bad arguments"),
        (json!({ "effort": 3 }), "bad arguments"),
    ] {
        assert_eq!(work.answer("chat_open", args).unwrap_err(), why);
    }
    // A phone has no answer but the chat itself.
    let gone = "00000000-0000-4000-8000-00000000beef";
    let count = work.rows.len();
    work.desktop
        .say(json!({ "op": "ui_open", "resume": gone, "title": "Past" }));
    work.until("one more", |work| {
        work.rows.iter().any(|row| row["title"] == "Past")
    });
    assert_eq!(work.rows.len(), count + 1);
}
