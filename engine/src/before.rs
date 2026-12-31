//! What the Playdown before 2.0 knew, taken over once: the settings that are the
//! engine's now, the paired devices, the bookmarks of the Web tab, and where
//! skills came from. Its own files stay as they are.
//!
//! Only by the engine that takes its place, in `~/.playdown/engine`. One beside
//! it begins with nothing. The voice models and quota-axi are in `~/.playdown`
//! for both of them.

use crate::home::{self, Home};
use crate::remote::devices::write_private;
use crate::{log, settings};
use serde_json::{json, Map, Value};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

const APP: &str = "id.alamsyah.playdown";
/// None of the files is near this.
const MOST: u64 = 8 << 20;
/// The port of the companion when nobody chose another one, and the engine's.
const PORT: &str = "7423";

/// At the start of an engine that never ran in this folder.
pub fn take_over(home: &Home, person: &Path) {
    if home.dir() != person.join(home::IN_PLACE) || home.state().exists() {
        return;
    }
    let old = read(&desktops(person).join("settings.json")).unwrap_or_default();
    let args = Args::of(old["remoteArgs"].as_str().unwrap_or_default());
    let theirs = person.join(".playdown");
    let mut took = Vec::new();
    // Each of them by itself: what is there already is from a start that did
    // not get further than this, or from the person.
    let mut keep = |what: &'static str, path: PathBuf, value: Option<Value>| {
        let Some(value) = value.filter(|_| !path.exists()) else {
            return;
        };
        let text = serde_json::to_string_pretty(&value).unwrap_or_default() + "\n";
        match write_private(&path, &text) {
            Ok(()) => took.push(what),
            Err(e) => log::line(&format!("[before] could not write {}: {e}", path.display())),
        }
    };
    let devices = read(&theirs.join("remote-devices.json"));
    keep(
        "devices",
        home.devices(),
        devices.and_then(|list| allowed(list, args.view_only)),
    );
    for (what, name) in [
        ("bookmarks", "web-bookmarks.json"),
        ("skills", "skills.json"),
    ] {
        keep(what, home.dir().join(name), read(&theirs.join(name)));
    }
    let chosen = settings::good(chosen(&old, &args));
    let chosen = Some(Value::from(chosen)).filter(|all| *all != json!({}));
    keep("settings", home.settings(), chosen);
    if !took.is_empty() {
        let took = took.join(", ");
        log::line(&format!("[before] from the Playdown before 2.0: {took}"));
    }
    if let Some(port) = args.port.filter(|port| port != PORT) {
        log::line(&format!(
            "[before] that one was at port {port}, this one is at {PORT}: devices have to be paired again"
        ));
    }
}

/// Where the desktop of before keeps its own.
fn desktops(person: &Path) -> PathBuf {
    if cfg!(target_os = "macos") {
        return person.join("Library/Application Support").join(APP);
    }
    let data = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from);
    let data = data.filter(|dir| dir.is_absolute());
    data.unwrap_or_else(|| person.join(".local/share"))
        .join(APP)
}

/// `None`: it is not there, or cannot be read, which is said.
fn read(path: &Path) -> Option<Value> {
    let why = match std::fs::metadata(path) {
        Err(e) if e.kind() == ErrorKind::NotFound => return None,
        Err(e) => e.to_string(),
        Ok(meta) if meta.len() > MOST => "it is too large".into(),
        Ok(_) => match std::fs::read(path).map(|bytes| serde_json::from_slice(&bytes)) {
            Ok(Ok(value)) => return Some(value),
            Ok(Err(_)) => "it is damaged".into(),
            Err(e) => e.to_string(),
        },
    };
    log::line(&format!("[before] {} left out: {why}", path.display()));
    None
}

/// What the person had the companion run with, in one line of text.
#[derive(Debug, Default, PartialEq)]
struct Args {
    port: Option<String>,
    https: bool,
    view_only: bool,
    telegram: Option<String>,
    chat: Option<String>,
}

impl Args {
    fn of(line: &str) -> Args {
        let mut args = Args::default();
        let mut words = line.split_whitespace().map(String::from);
        while let Some(word) = words.next() {
            match &*word {
                "--port" => args.port = words.next(),
                "--https" => args.https = true,
                "--view-only" => args.view_only = true,
                "--telegram" => args.telegram = words.next(),
                "--telegram-chat" => args.chat = words.next(),
                _ => {}
            }
        }
        args
    }
}

/// The devices, as this engine keeps them. When nobody could do more than look,
/// they still cannot.
fn allowed(mut list: Value, view_only: bool) -> Option<Value> {
    if list["v"] != 1 {
        log::line("[before] the devices are from a later version, and left out");
        return None;
    }
    let devices = list.get_mut("devices")?.as_array_mut()?;
    for device in devices.iter_mut().filter_map(Value::as_object_mut) {
        if view_only {
            device.insert("access".into(), json!("view"));
        }
    }
    Some(list)
}

/// The settings that both of them have.
fn chosen(old: &Value, args: &Args) -> Map<String, Value> {
    let on = |key: &str| old[key] == true;
    let texts = |list: &Value| -> Vec<Value> {
        let all = list.as_array().into_iter().flatten();
        all.filter(|one| one.is_string()).cloned().collect()
    };
    let mut new = Map::new();
    for key in ["agentCommand", "shellIntegration"] {
        new.insert(key.into(), old[key].clone());
    }
    let folders = &old["agentFolders"];
    let folders = json!({ "claude": texts(&folders["claude"]), "codex": texts(&folders["codex"]) });
    new.insert("agentFolders".into(), folders);
    // Codex alone had a switch, before there were others.
    let providers = match &old["meterProviders"] {
        Value::Null if on("codexMeter") => vec![json!("codex")],
        list => texts(list),
    };
    new.insert("meterProviders".into(), providers.into());
    // One switch since 0.14, two before.
    let remote = ["remoteAccess", "remoteBridge", "remotePhone"];
    let remote = match &old["remoteAccess"] {
        Value::Bool(on) => *on,
        _ => remote.iter().any(|key| on(key)),
    };
    new.insert("remoteAccess".into(), remote.into());
    new.insert(
        "remoteHttps".into(),
        (on("remoteHttps") || args.https).into(),
    );
    // The bot of before could be made to look only. This one cannot.
    if let Some(token) = args.telegram.as_ref().filter(|_| !args.view_only) {
        new.insert("telegramToken".into(), json!(token));
        new.insert("telegramChat".into(), json!(args.chat));
    }
    new
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_companion_ran_with_is_understood() {
        assert_eq!(Args::of(""), Args::default());
        let line = " --port 7500 --view-only --no-redact --telegram 1:a --telegram-chat -5 --https";
        let args = Args {
            port: Some("7500".into()),
            https: true,
            view_only: true,
            telegram: Some("1:a".into()),
            chat: Some("-5".into()),
        };
        assert_eq!(Args::of(line), args);
        assert_eq!(Args::of("--telegram").telegram, None);
    }

    fn taken(old: Value) -> Value {
        let args = Args::of(old["remoteArgs"].as_str().unwrap_or_default());
        settings::good(chosen(&old, &args)).into()
    }

    #[test]
    fn only_what_someone_chose_becomes_a_setting() {
        assert_eq!(taken(Value::Null), json!({}));
        let nothing = json!({
            "agentCommand": "claude", "agentFolders": { "claude": [] }, "meterProviders": [],
            "remoteAccess": false, "remoteBridge": true, "shellIntegration": true, "theme": "dark",
        });
        assert_eq!(taken(nothing), json!({}));
        let all = json!({
            "agentCommand": " claude --verbose ",
            "agentFolders": { "claude": ["/a", 5], "codex": ["/b"] },
            "meterProviders": ["claude", null, "codex"],
            "remoteAccess": true,
            "remoteArgs": "--telegram 1:made-up --telegram-chat -5",
            "remoteHttps": true,
            "shellIntegration": false,
        });
        let kept = json!({
            "agentCommand": "claude --verbose",
            "agentFolders": { "claude": ["/a"], "codex": ["/b"] },
            "meterProviders": ["claude", "codex"],
            "remoteAccess": true,
            "remoteHttps": true,
            "shellIntegration": false,
            "telegramChat": "-5",
            "telegramToken": "1:made-up",
        });
        assert_eq!(taken(all), kept);
        // The ways of older versions, and what is no value for it.
        let older = json!({ "codexMeter": true, "remotePhone": true, "agentCommand": ["x"] });
        let kept = json!({ "meterProviders": ["codex"], "remoteAccess": true });
        assert_eq!(taken(older), kept);
        let looks = json!({ "remoteArgs": "--view-only --telegram 1:made-up" });
        assert_eq!(taken(looks), json!({}), "a bot that could only look");
    }

    #[test]
    fn who_could_only_look_still_cannot_do_more() {
        let list = json!({ "v": 1, "devices": [{ "id": "a", "access": "full" }, { "id": "b" }] });
        assert_eq!(allowed(list.clone(), false), Some(list.clone()));
        let looks = allowed(list, true).unwrap();
        assert_eq!(looks["devices"][0]["access"], "view");
        assert_eq!(looks["devices"][1]["access"], "view");
        assert_eq!(allowed(json!({ "v": 2, "devices": [] }), false), None);
        assert_eq!(allowed(json!([]), false), None);
    }
}
