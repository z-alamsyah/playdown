//! Chats with a made-up Claude Code (`claude.py`), and one of them as a client has it.

use super::Place;
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::PermissionsExt;

const CLAUDE: &str = include_str!("../claude.py");

/// Give the person of a place the made-up Claude Code, found the way that a real
/// one is: by the startup file of their shell.
pub fn with_claude(place: &Place) {
    let programs = place.person().join("programs");
    fs::create_dir_all(&programs).unwrap();
    fs::write(programs.join("claude"), CLAUDE).unwrap();
    let may_run = fs::Permissions::from_mode(0o755);
    fs::set_permissions(programs.join("claude"), may_run).unwrap();
    let said = "export PATH=\"$HOME/programs:$PATH\" PD_TEST='from the shell'\n";
    fs::write(place.person().join(".profile"), said).unwrap();
}

/// A chat as one client has it.
#[derive(Default)]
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
