//! Chats with a made-up Claude Code (`claude.py`), and one of them as a client has it.

use super::{Desktop, Place};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::time::{Duration, Instant};

const CLAUDE: &str = include_str!("../claude.py");
const OPENCODE: &str = include_str!("../acp.py");

/// Give the person of a place the made-up Claude Code, found the way that a real
/// one is: by the startup file of their shell.
pub fn with_claude(place: &Place) {
    with(place, "claude", CLAUDE);
}

/// The same with an agent that speaks ACP.
pub fn with_opencode(place: &Place) {
    with(place, "opencode", OPENCODE);
}

fn with(place: &Place, name: &str, program: &str) {
    let programs = place.person().join("programs");
    fs::create_dir_all(&programs).unwrap();
    fs::write(programs.join(name), program).unwrap();
    let may_run = fs::Permissions::from_mode(0o755);
    fs::set_permissions(programs.join(name), may_run).unwrap();
    let said = "export PATH=\"$HOME/programs:$PATH\" PD_TEST='from the shell'\n";
    fs::write(place.person().join(".profile"), said).unwrap();
}

/// A chat as one client has it.
#[derive(Debug, Default)]
pub struct Chat {
    pub meta: BTreeMap<String, Value>,
    pub turns: BTreeMap<u64, Value>,
    pub asks: Value,
}

impl Chat {
    pub fn take(&mut self, event: &Value) {
        for (key, value) in event["meta"].as_object().into_iter().flatten() {
            self.meta.insert(key.clone(), value.clone());
        }
        if event.get("pending").is_some() {
            self.asks = event["pending"].clone();
        }
        let from = event["from"].as_u64().unwrap_or(0);
        if event["turns"].is_array() {
            self.turns.split_off(&from);
        }
        for (at, turn) in event["turns"].as_array().into_iter().flatten().enumerate() {
            self.turns.insert(from + at as u64, turn.clone());
        }
    }

    /// What Claude has said last.
    pub fn last(&self) -> &str {
        let rows = |turn: &Value| turn["rows"].as_array().cloned().unwrap_or_default();
        let last = self.turns.values().last();
        let text = last.and_then(|turn| {
            let mut rows = rows(turn).into_iter().rev();
            rows.find_map(|row| row["x"].as_str().map(str::to_string))
        });
        text.map_or("", |text| text.leak())
    }

    pub fn rests(&self) -> bool {
        self.meta
            .get("st")
            .is_none_or(|st| st == "idle" || st == "done")
            && self
                .turns
                .values()
                .last()
                .is_none_or(|turn| turn["d"] == true)
    }
}

/// An engine with a folder open in it, and a client.
pub struct Work {
    pub desktop: Desktop,
    pub ws: Value,
    pub rows: Vec<Value>,
    pub infos: BTreeMap<String, Value>,
    pub chats: BTreeMap<String, Chat>,
    // Dropped last: it stops the engine.
    pub place: Place,
}

impl Work {
    pub fn new(name: &str) -> Work {
        Work::start(Work::place(name))
    }

    pub fn place(name: &str) -> Place {
        let place = Place::new(name);
        with_claude(&place);
        fs::create_dir(place.person().join("work")).unwrap();
        place
    }

    pub fn start(place: Place) -> Work {
        Work::start_with(place, &[])
    }

    pub fn start_with(place: Place, vars: &[(&str, &str)]) -> Work {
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
    pub fn again(self) -> Work {
        let Work { place, desktop, .. } = self;
        drop(desktop);
        place.ok("stop");
        Work::start(place)
    }

    pub fn folder(&self) -> PathBuf {
        fs::canonicalize(self.place.person().join("work")).unwrap()
    }

    pub fn hear(&mut self) -> Value {
        let next = self.desktop.next();
        let event = next.unwrap_or_else(|| panic!("no message: {:?}", self.chats));
        let id = event["id"].as_str().unwrap_or_default().to_string();
        match event["ev"].as_str().unwrap_or_default() {
            "sessions" => self.rows = event["sessions"].as_array().unwrap().clone(),
            "session_info" => drop(self.infos.insert(id, event.clone())),
            "ui" => self.chats.entry(id).or_default().take(&event),
            _ => {}
        }
        event
    }

    pub fn until(&mut self, what: &str, is: impl Fn(&Work) -> bool) {
        let end = Instant::now() + Duration::from_secs(20);
        while !is(self) {
            assert!(Instant::now() < end, "waited in vain: {what}");
            self.hear();
        }
    }

    pub fn answer(&mut self, cmd: &str, args: Value) -> Result<Value, String> {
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

    pub fn ask(&mut self, cmd: &str, args: Value) -> Value {
        self.answer(cmd, args.clone())
            .unwrap_or_else(|why| panic!("{cmd} {args}: {why}"))
    }

    pub fn id(&mut self, cmd: &str, args: Value) -> String {
        self.ask(cmd, args)["id"].as_str().unwrap().into()
    }

    /// Open one, and show it.
    pub fn chat(&mut self, args: Value) -> String {
        let id = self.id("chat_open", args);
        self.shows(&id);
        id
    }

    pub fn shows(&mut self, id: &str) {
        self.chats.remove(id);
        self.desktop.say(json!({ "op": "ui_attach", "id": id }));
        let of = id.to_string();
        self.until("the chat", |work| work.chats.contains_key(&of));
    }

    pub fn says(&mut self, id: &str, text: &str) {
        self.desktop
            .say(json!({ "op": "ui_send", "id": id, "text": text }));
    }

    /// Say something, and wait for the answer.
    pub fn talks(&mut self, id: &str, text: &str) -> &str {
        let before = self.chats[id].turns.len();
        self.says(id, text);
        let of = id.to_string();
        self.until(text, |work| {
            work.chats[&of].turns.len() > before && work.chats[&of].rests()
        });
        self.chats[id].last()
    }

    pub fn row(&self, id: &str) -> &Value {
        let row = self.rows.iter().find(|row| row["id"] == id);
        row.unwrap_or(&Value::Null)
    }

    pub fn ids(&self) -> Vec<&str> {
        self.rows
            .iter()
            .map(|row| row["id"].as_str().unwrap())
            .collect()
    }

    pub fn session(&self, id: &str) -> String {
        self.chats[id].meta["sid"].as_str().unwrap().into()
    }
}
