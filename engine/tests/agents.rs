//! Chats with an agent other than Claude Code: a made-up OpenCode (`acp.py`), as a
//! client sees it, and what stays of it.
#![cfg(feature = "demo")]

mod common;

use common::chat::{with_opencode, Work};
use common::*;
use serde_json::{json, Value};
use std::time::Duration;

const REST: &str = "PLAYDOWN_ENGINE_REST_MS";

fn place(name: &str) -> Place {
    let place = Work::place(name);
    with_opencode(&place);
    place
}

/// All that runs of the agent: it, and what it has started.
fn of_it(work: &Work) -> Vec<String> {
    let program = work.place.person().join("programs/opencode");
    running(program.to_str().unwrap())
}

/// Open one, and wait until the agent has said what it offers.
fn opened(work: &mut Work, mut args: Value) -> String {
    args["agent"] = "opencode".into();
    let id = work.chat(args);
    let of = id.clone();
    work.until("what it offers", |work| {
        let chat = &work.chats[&of];
        chat.meta["models"] != json!([]) && chat.rests()
    });
    id
}

#[test]
fn a_chat_with_another_agent_is_as_any_other() {
    let mut work = Work::start(place("agent"));
    let all = json!([
        { "id": "claude", "name": "Claude", "found": true, "version": "2.1.92" },
        { "id": "opencode", "name": "OpenCode", "found": true, "version": "1.4.3" },
    ]);
    assert_eq!(work.ask("agents_list", json!({})), all);

    // It runs when someone looks at it, not before.
    let id = work.id(
        "chat_open",
        json!({ "agent": "opencode", "mode": "plan", "model": "made/other" }),
    );
    let of = id.clone();
    work.until("its row", |work| !work.row(&of).is_null());
    assert_eq!(of_it(&work), [""; 0]);
    work.shows(&id);
    work.until("what it offers", |work| {
        let chat = &work.chats[&of];
        chat.meta["models"] != json!([]) && chat.meta["mode"] == "plan" && chat.rests()
    });
    let (row, chat) = (work.row(&id).clone(), &work.chats[&id]);
    assert_eq!(
        (&row["kind"], &row["label"]),
        (&json!("claude-ui"), &json!("OpenCode"))
    );
    assert_eq!(
        (
            &chat.meta["model"],
            &chat.meta["modelName"],
            &chat.meta["fork"],
            &chat.meta["err"]
        ),
        (
            &json!("made/other"),
            &json!("Made / Other"),
            &json!(false),
            &Value::Null
        )
    );
    assert_eq!(
        chat.meta["levels"],
        json!([["high", "High"], ["max", "Max"]])
    );
    let who = json!({ "id": "opencode", "name": "OpenCode" });
    assert_eq!(work.infos[&id]["agent"], who);

    // It has what a terminal of the person has.
    assert_eq!(work.talks(&id, "say PD_TEST"), "PD_TEST=from the shell");
    assert_eq!(work.talks(&id, "write 7000").len(), 7000);
    let detail = work.ask("session_detail", json!({ "id": id }));
    let about = &detail["agent"];
    assert_eq!(
        (&about["id"], &about["model"], &about["mode"]),
        (&json!("opencode"), &json!("Made / Other"), &json!("plan"))
    );
    assert!(detail.get("claude").is_none(), "{detail}");

    // It asks, and is stopped.
    for (answer, last) in [("ui_allow", "It printed: 7"), ("ui_deny", "")] {
        work.says(&id, "run echo $((3+4))");
        work.until("a question", |work| {
            work.chats[&of]
                .asks
                .as_array()
                .is_some_and(|asks| asks.len() == 1)
        });
        assert_eq!(work.row(&id)["status"], "blocked");
        let ask = work.chats[&id].asks[0]["r"].clone();
        work.desktop
            .say(json!({ "op": answer, "id": id, "req": ask }));
        work.until("its end", |work| {
            work.chats[&of].rests() && work.chats[&of].asks == json!([])
        });
        if !last.is_empty() {
            assert_eq!(work.chats[&id].last(), last);
        }
    }
    work.says(&id, "wait");
    work.until("that it works", |work| !work.chats[&of].rests());
    work.desktop.say(json!({ "op": "ui_interrupt", "id": id }));
    work.until("that it was stopped", |work| work.chats[&of].rests());
    let count = work.chats[&id].turns.len();

    // And it is there again, in the next engine.
    let mut work = work.again();
    let lost = work.ask("sessions_lost", json!({}));
    assert_eq!(lost["sessions"][0]["name"], "OpenCode");
    work.ask("sessions_reopen", json!({ "ids": [id] }));
    work.shows(&id);
    work.until("what was said", |work| {
        work.chats[&of].turns.len() == count && work.chats[&of].rests()
    });
    assert_eq!(work.row(&id)["label"], "OpenCode");
    assert_eq!(work.talks(&id, "again"), "You said: again");
    assert_eq!(work.chats[&id].turns.len(), count + 1);
}

#[test]
fn what_was_said_before_is_listed_and_goes_on() {
    let mut work = Work::start(place("agent-past"));
    let past = |work: &mut Work, more: Value| {
        let mut args = json!({ "agent": "opencode" });
        args.as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        work.ask("chat_past", args)
    };
    assert_eq!(past(&mut work, json!({})), json!({ "items": [] }));
    for text in ["one", "two", "three"] {
        let id = opened(&mut work, json!({}));
        work.talks(&id, text);
        work.desktop.say(json!({ "op": "close", "id": id }));
    }
    let first = past(&mut work, json!({}));
    let titles = |said: &Value| {
        let items = said["items"].as_array().unwrap().iter();
        items.map(|one| one["title"].clone()).collect::<Vec<_>>()
    };
    assert_eq!(titles(&first), ["one", "two"]);
    let one = &first["items"][0];
    assert_eq!(
        (&one["at"], &one["cwd"]),
        (&json!(1_767_603_600_000_u64), &json!(work.folder()))
    );
    let second = past(&mut work, json!({ "cursor": first["next"] }));
    assert_eq!(
        (titles(&second), second.get("next")),
        (vec![json!("three")], None)
    );
    until("the agent to end", || of_it(&work).is_empty());

    let args = json!({ "agent": "opencode", "resume": one["id"], "cwd": one["cwd"] });
    let id = opened(&mut work, args.clone());
    let of = id.clone();
    work.until("what was said", |work| work.chats[&of].turns.len() == 1);
    assert_eq!(work.chats[&id].last(), "You said: one");
    assert_eq!(work.id("chat_open", args), id, "the one that is open");
    assert_eq!(work.talks(&id, "more"), "You said: more");

    // Only the agent knows that it does not have one.
    let gone = work.chat(json!({ "agent": "opencode", "resume": "ses_gone" }));
    let of = gone.clone();
    work.until("why not", |work| work.chats[&of].meta["err"].is_string());
    assert_eq!(work.chats[&gone].meta["err"], "Session not found: ses_gone");
    for (cmd, args, why) in [
        ("chat_open", json!({ "agent": "nobody" }), "no such agent"),
        (
            "chat_open",
            json!({ "agent": "opencode", "resume": "a b" }),
            "no such session",
        ),
        ("chat_open", json!({ "agent": 1 }), "bad arguments"),
        ("chat_past", json!({ "agent": "claude" }), "bad arguments"),
        (
            "chat_past",
            json!({ "agent": "opencode", "cwd": "/nowhere" }),
            "no such folder",
        ),
        (
            "session_fork",
            json!({ "id": id }),
            "this agent cannot fork",
        ),
    ] {
        assert_eq!(work.answer(cmd, args).unwrap_err(), why);
    }

    // The same conversation in a terminal.
    let session = work.session(&id);
    let terminal = work.id("chat_as_terminal", json!({ "id": id }));
    work.desktop.say(json!({ "op": "attach", "id": terminal }));
    let wanted = format!("opencode --session {session}");
    let mut screen = Vec::new();
    until("its command", || {
        let event = work.hear();
        if matches!(event["ev"].as_str(), Some("scrollback" | "output")) {
            screen.extend(unb64(event["data"].as_str().unwrap()).bytes());
        }
        String::from_utf8_lossy(&screen).contains(&wanted)
    });
}

#[test]
fn an_agent_that_is_not_there_is_not_opened() {
    let mut work = Work::start_with(Work::place("agent-none"), &[("PATH", "/usr/bin:/bin")]);
    let all = work.ask("agents_list", json!({}));
    if all[1]["found"] == true {
        // This computer has a real one in one of the usual places.
        return;
    }
    assert_eq!(
        all[1],
        json!({ "id": "opencode", "name": "OpenCode", "found": false })
    );
    for cmd in ["chat_open", "chat_past"] {
        let why = work
            .answer(cmd, json!({ "agent": "opencode" }))
            .unwrap_err();
        assert_eq!(why, "agent not found");
    }
}

#[test]
fn nothing_of_it_stays() {
    for how in ["closed", "broken", "stopped", "killed"] {
        let mut work = Work::start(place(&format!("agent-{how}")));
        let id = opened(&mut work, json!({}));
        let of = id.clone();
        work.talks(&id, "Hello");
        work.says(&id, if how == "broken" { "crash" } else { "wait" });
        if how != "broken" {
            work.until("that it works", |work| work.row(&of)["status"] == "working");
            assert!(of_it(&work).len() >= 2, "{:?}", of_it(&work));
        }
        match how {
            "closed" => work.desktop.say(json!({ "op": "close", "id": id })),
            "broken" => {
                work.until("that it broke", |work| {
                    work.infos
                        .get(&of)
                        .is_some_and(|info| info["failed"] == true)
                });
                let why = "OpenCode stopped (exit 1).\nsomething broke";
                work.until("why", |work| work.chats[&of].last() == why);
            }
            "stopped" => {
                work.place.ok("stop");
                assert_eq!(of_it(&work), [""; 0], "before `stop` came back");
            }
            _ => drop(unsafe { libc::kill(work.place.pid(), libc::SIGKILL) }),
        }
        until("all of it to end", || of_it(&work).is_empty());
        if matches!(how, "closed" | "broken") {
            assert_eq!(zombies_of(work.place.pid()), [""; 0]);
        }
        if how == "broken" {
            // The next message starts it again.
            assert_eq!(work.talks(&id, "Hello again"), "You said: Hello again");
        }
    }
}

#[test]
fn it_rests_unless_something_that_it_started_still_runs() {
    let mut work = Work::start_with(place("agent-rest"), &[(REST, "700")]);
    let id = opened(&mut work, json!({}));
    work.talks(&id, "Hello");
    until("it to rest", || of_it(&work).is_empty());
    // Also when it has started more that is its own.
    let of = id.clone();
    work.says(&id, "run echo 7");
    work.until("a question", |work| work.row(&of)["status"] == "blocked");
    let ask = work.row(&id)["pv"]["r"].clone();
    work.desktop
        .say(json!({ "op": "ui_allow", "id": id, "req": ask }));
    work.until("its end", |work| work.chats[&of].last() == "It printed: 7");
    assert_eq!(of_it(&work).len(), 3, "{:?}", of_it(&work));
    until("it to rest again", || of_it(&work).is_empty());

    let mark = format!("{}/server", work.folder().display());
    work.talks(&id, &format!("serve {mark}"));
    std::thread::sleep(Duration::from_millis(1800));
    assert_eq!(running(&mark).len(), 1);
    assert!(!of_it(&work).is_empty());
    work.desktop.say(json!({ "op": "close", "id": id }));
    until("all of it to end", || {
        of_it(&work).is_empty() && running(&mark).is_empty()
    });
}
