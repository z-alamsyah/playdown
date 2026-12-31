//! The person's own bot, with a made-up Telegram.
#![cfg(feature = "demo")]

mod common;

use common::chat::with_claude;
use common::telegram::{Telegram, CHAT, TOKEN};
use common::{b64, Desktop, Place};
use serde_json::{json, Value};

/// An engine with a folder open in it, and the person's Telegram.
struct Work {
    desktop: Desktop,
    telegram: Telegram,
    place: Place,
}

impl Work {
    fn new(name: &str) -> Work {
        let place = Place::new(name);
        with_claude(&place);
        let folder = place.person().join("work");
        std::fs::create_dir(&folder).unwrap();
        let telegram = Telegram::new();
        let mut work = Work {
            desktop: start(&place, &telegram),
            telegram,
            place,
        };
        work.desktop
            .ask("workspace_open", json!({ "path": folder }));
        work
    }

    /// One whose bot is at work.
    fn with_bot(name: &str) -> Work {
        let mut work = Work::new(name);
        work.set("telegramChat", &CHAT.to_string());
        work.set("telegramToken", TOKEN);
        work.is("ready");
        let first = work.telegram.message();
        assert!(first["text"]
            .as_str()
            .unwrap()
            .starts_with("Playdown on <b>"));
        work
    }

    fn set(&mut self, key: &str, value: &str) {
        let set = json!({ "key": key, "value": value });
        self.desktop.ask("settings_set", set);
    }

    /// The next line about the bot that says this.
    fn is(&mut self, state: &str) -> Value {
        loop {
            let line = self.desktop.event("remote").unwrap()["line"].take();
            if line["event"] == "telegram" && line["state"] == state {
                return line;
            }
        }
    }

    fn chat(&mut self) -> String {
        let id = self.desktop.ask("chat_open", json!({}));
        id["id"].as_str().unwrap().into()
    }

    fn says(&mut self, chat: &str, text: &str) {
        let say = json!({ "op": "ui_send", "id": chat, "text": text });
        self.desktop.say(say);
    }
}

fn start(place: &Place, telegram: &Telegram) -> Desktop {
    let mut start = place.command("start");
    start.env("SHELL", "/bin/sh");
    start.env("PLAYDOWN_ENGINE_TELEGRAM", &telegram.at);
    assert!(start.output().unwrap().status.success());
    Desktop::connect(place)
}

fn text(message: &Value) -> &str {
    message["text"].as_str().unwrap()
}

#[test]
fn it_says_what_is_wrong_until_it_is_right() {
    let mut work = Work::new("tg-setup");
    let state = work.desktop.ask("remote_state", json!({}));
    let off = json!({ "event": "telegram", "state": "off" });
    assert!(state["lines"].as_array().unwrap().contains(&off));

    work.set("telegramToken", "123:wrong");
    assert_eq!(
        work.is("error")["error"],
        "Telegram does not know this bot."
    );
    work.set("telegramToken", TOKEN);
    assert_eq!(work.is("error")["error"], "There is no chat yet.");
    // Whoever writes to it hears what to enter.
    let said = work.telegram.says("/start");
    assert!(said.contains("<code>42</code>"), "{said}");
    work.set("telegramChat", "7");
    let wrong = work.is("error");
    assert_eq!(wrong["error"], "The bot cannot write to this chat.");
    work.set("telegramChat", "42");
    assert_eq!(work.is("ready")["bot"], "made_up_bot");
    let first = work.telegram.message();
    assert!(text(&first).contains("writes here from now on"), "{first}");

    // Not at every start.
    work.place.ok("stop");
    work.desktop = start(&work.place, &work.telegram);
    assert!(work.place.ok("telegram").contains("Telegram: @made_up_bot"));
    work.telegram.call("setMyCommands");
    work.telegram.is_quiet();

    let off = work.place.ok("telegram off");
    assert_eq!(off.trim(), "Telegram: off");
    work.is("off");
    let kept = std::fs::read_to_string(work.place.0.join("settings.json")).unwrap();
    assert!(!kept.contains(TOKEN), "{kept}");
    let log = work.place.ok("logs");
    assert!(log.contains("[telegram] ") && !log.contains(TOKEN), "{log}");
    // Nobody hears of anything any more.
    let chat = work.chat();
    work.says(&chat, "Hello");
    work.telegram.is_quiet();
}

#[test]
fn a_chat_asks_and_is_answered_from_telegram() {
    let mut work = Work::with_bot("tg-chat");
    let chat = work.chat();
    work.says(&chat, "run echo $((40 + 2)) password=hunter2hunter2");
    let asks = work.telegram.message();
    let said = text(&asks);
    assert!(said.contains("</b> needs you\n"), "{said}");
    assert!(
        said.contains("<pre>echo $((40 + 2)) password=****</pre>"),
        "{said}"
    );
    // It does not come twice, nor later: only when it was not sent.
    work.telegram.is_quiet();
    assert_eq!(work.telegram.presses(&asks, "Allow"), "Sent: Allow");
    let done = work.telegram.message();
    assert!(text(&done).ends_with("</b> is done"), "{done}");
    let old = work.telegram.presses(&asks, "Allow");
    assert_eq!(old, "It does not wait for this any more.");

    let list = work.telegram.says("/status@made_up_bot");
    assert!(
        list.starts_with("1. <b>") && list.ends_with("</b>: done"),
        "{list}"
    );
    let last = work.telegram.says("/tail 1");
    assert!(last.ends_with("\n<pre>It ran.</pre>"), "{last}");
    let sent = work.telegram.says("/send 1 Two\nlines <here>");
    assert!(sent.starts_with("Sent to <b>"), "{sent}");
    assert!(text(&work.telegram.message()).ends_with("is done"));
    let last = work.telegram.says("/tail 1");
    let said = "<pre>You said: Two\nlines &lt;here&gt;</pre>";
    assert!(last.ends_with(said), "{last}");

    // What was asked long ago is not done, and what others ask neither.
    work.telegram.writes_in(CHAT, "/send 1 Hello", 1000);
    let late = work.telegram.message();
    assert!(text(&late).contains("16 minutes late"), "{late}");
    work.telegram.writes_in(7, "/send 1 Hello", 0);
    work.telegram.is_quiet();
    let which = work.telegram.says("/tail 2");
    assert!(which.starts_with("Which session?"), "{which}");
    work.desktop.say(json!({ "op": "close", "id": chat }));
    common::until("it to be closed", || {
        work.telegram.says("/tail 1").contains("not open any more")
    });
}

#[test]
fn a_terminal_shows_what_it_waits_for_and_gets_the_key() {
    let mut work = Work::with_bot("tg-term");
    let term = work.desktop.ask("term_open", json!({}))["id"].clone();
    let types = "clear; printf 'Go on? '; sleep 1; printf '\\007'; read x; echo \"got $x\"\r";
    // Telegram has too much to do: it is sent again.
    work.telegram
        .refuses("sendMessage", 429, json!({ "retry_after": 1 }));
    let types = json!({ "op": "input", "id": term, "data": b64(types) });
    work.desktop.say(types);
    let asks = work.telegram.message();
    let said = text(&asks);
    assert!(said.contains("needs you\n<pre>"), "{said}");
    assert!(said.contains("Go on?"), "{said}");
    assert_eq!(work.telegram.presses(&asks, "2"), "Sent: 2");
    let twice = work.telegram.presses(&asks, "1");
    assert_eq!(twice, "It does not wait for this any more.");
    assert!(work.telegram.says("/send 1 yes").starts_with("Sent to"));
    let mut shown = String::new();
    for _ in 0..20 {
        shown = work.telegram.says("/tail 1");
        if shown.contains("got 2yes") {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    panic!("{shown}");
}
