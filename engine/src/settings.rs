//! `settings.json`: the settings the engine keeps, for every client
//! (CONTRACT.md, K6.6). What only concerns a window, such as the theme, is
//! Desktop's own.

use crate::remote::devices::write_private;
use serde_json::{json, Map, Value};
use std::path::PathBuf;
use std::sync::Mutex;

/// Who may change a setting.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum By {
    /// Every client with full access.
    Full,
    /// Only the computer itself: it is about who may come in.
    Socket,
    /// Not with `settings_set`: `engine_mode` changes it.
    Mode,
    /// Another command does, which also says what it is: no client knows of it.
    Hidden,
}

/// One setting: its name, who may change it, its value when nobody chose one,
/// and what a value has to be. `None` from `clean`: not a value for it.
struct Kind {
    key: &'static str,
    by: By,
    default: fn() -> Value,
    clean: fn(&Value) -> Option<Value>,
}

const KINDS: &[Kind] = &[
    Kind {
        key: "agentCommand",
        by: By::Full,
        default: || json!(AGENT),
        clean: |v| {
            let text = line(v, 1000)?;
            Some(json!(if text.is_empty() { AGENT } else { text }))
        },
    },
    Kind {
        key: "agentFolders",
        by: By::Full,
        default: || json!({ "claude": [], "codex": [] }),
        clean: |v| {
            let given = v.as_object().filter(|o| o.len() == 2)?;
            let claude = list(given.get("claude")?, 20, folder)?;
            let codex = list(given.get("codex")?, 20, folder)?;
            Some(json!({ "claude": claude, "codex": codex }))
        },
    },
    Kind {
        key: "keep",
        by: By::Mode,
        default: || json!(false),
        clean: yes_or_no,
    },
    Kind {
        key: "keepAwake",
        by: By::Hidden,
        default: || json!({ "mode": "off", "display": false }),
        clean: |v| crate::awake::is_choice(v).then(|| v.clone()),
    },
    Kind {
        key: "login",
        by: By::Mode,
        default: || json!(false),
        clean: yes_or_no,
    },
    Kind {
        key: "meterProviders",
        by: By::Full,
        default: || json!([]),
        clean: |v| list(v, 50, provider).map(Value::from),
    },
    Kind {
        key: "remoteAccess",
        by: By::Socket,
        default: || json!(false),
        clean: yes_or_no,
    },
    Kind {
        key: "remoteHttps",
        by: By::Socket,
        default: || json!(false),
        clean: yes_or_no,
    },
    Kind {
        key: "shellIntegration",
        by: By::Full,
        default: || json!(true),
        clean: yes_or_no,
    },
    Kind {
        key: "telegramChat",
        by: By::Socket,
        default: || json!(""),
        clean: |v| {
            let text = line(v, 32)?;
            let digits = text.strip_prefix('-').unwrap_or(text);
            let ok = text.is_empty()
                || (!digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()));
            ok.then(|| json!(text))
        },
    },
    Kind {
        key: "telegramToken",
        by: By::Socket,
        default: || json!(""),
        clean: |v| {
            let text = line(v, 200)?;
            let ok = |b: u8| b.is_ascii_alphanumeric() || b":_-".contains(&b);
            text.bytes().all(ok).then(|| json!(text))
        },
    },
];

/// Never sent to anyone: a client is told whether there is one.
const SECRET: &[&str] = &["telegramToken"];

/// What a new agent terminal runs when nobody chose anything else.
const AGENT: &str = "claude";

fn yes_or_no(v: &Value) -> Option<Value> {
    v.is_boolean().then(|| v.clone())
}

/// One line of text.
fn line(v: &Value, most: usize) -> Option<&str> {
    let text = v.as_str()?.trim();
    (text.len() <= most && !text.chars().any(char::is_control)).then_some(text)
}

fn folder(text: &str) -> bool {
    text.starts_with('/') && text.len() <= 1024
}

fn provider(text: &str) -> bool {
    let ok = |b: u8| b.is_ascii_alphanumeric() || b"-_.".contains(&b);
    !text.is_empty() && text.len() <= 40 && text.bytes().all(ok)
}

/// A list of texts, each of them `good` and there once.
fn list(v: &Value, most: usize, good: fn(&str) -> bool) -> Option<Vec<String>> {
    let mut out: Vec<String> = Vec::new();
    for one in v.as_array()? {
        let one = line(one, 1024).filter(|one| good(one))?;
        if !out.iter().any(|known| known == one) {
            out.push(one.to_string());
        }
    }
    (out.len() <= most).then_some(out)
}

fn kind(key: &str) -> Option<&'static Kind> {
    KINDS.iter().find(|kind| kind.key == key)
}

/// `None`: a client is told that there is no such setting.
pub fn who_changes(key: &str) -> Option<By> {
    kind(key).map(|kind| kind.by).filter(|by| *by != By::Hidden)
}

/// As a client may see it.
fn shown(key: &str, value: Value) -> Value {
    if SECRET.contains(&key) {
        json!(value.as_str().is_some_and(|text| !text.is_empty()))
    } else {
        value
    }
}

/// What of these is a setting, and another one than when nobody chose.
pub fn good(chosen: Map<String, Value>) -> Map<String, Value> {
    let good = chosen.into_iter().filter_map(|(key, value)| {
        let kind = kind(&key)?;
        let value = (kind.clean)(&value).filter(|value| *value != (kind.default)())?;
        Some((key, value))
    });
    good.collect()
}

pub struct Settings {
    path: PathBuf,
    /// What the file has: only what someone chose, and also what this version
    /// does not know (a later one wrote it), so that it is still there after.
    chosen: Mutex<Map<String, Value>>,
}

impl Settings {
    /// A file that cannot be read is put aside, not written over.
    pub fn load(path: PathBuf) -> Settings {
        let chosen = match std::fs::read(&path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Map::new(),
            read => match read
                .ok()
                .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            {
                Some(Value::Object(chosen)) => chosen,
                _ => {
                    let aside = path.with_extension("json.unreadable");
                    let moved = std::fs::rename(&path, &aside).is_ok();
                    crate::log::line(&format!(
                        "[settings] {} could not be read; it was {}moved to {}",
                        path.display(),
                        if moved { "" } else { "not " },
                        aside.display()
                    ));
                    Map::new()
                }
            },
        };
        Settings {
            path,
            chosen: Mutex::new(chosen),
        }
    }

    /// The value in use, a secret included.
    pub fn get(&self, key: &str) -> Value {
        let Some(kind) = kind(key) else {
            return Value::Null;
        };
        let chosen = self.chosen.lock().unwrap();
        // Changed by hand into something that is no value for it: not used.
        chosen
            .get(key)
            .and_then(kind.clean)
            .unwrap_or_else(kind.default)
    }

    pub fn is_on(&self, key: &str) -> bool {
        self.get(key) == true
    }

    /// All of them, as a client may see them.
    pub fn all(&self) -> Value {
        KINDS
            .iter()
            .filter(|kind| kind.by != By::Hidden)
            .map(|kind| (kind.key.to_string(), shown(kind.key, self.get(kind.key))))
            .collect::<Map<_, _>>()
            .into()
    }

    /// Change one. `Some`: it is another value now, as a client may see it.
    pub fn set(&self, key: &str, value: &Value) -> Result<Option<Value>, String> {
        let kind = kind(key).ok_or("no such setting")?;
        let value = (kind.clean)(value).ok_or("not a value for this setting")?;
        if self.get(key) == value {
            return Ok(None);
        }
        let mut chosen = self.chosen.lock().unwrap();
        let mut next = chosen.clone();
        next.insert(key.to_string(), value.clone());
        let mut text = serde_json::to_string_pretty(&next).unwrap_or_default();
        text.push('\n');
        // What was not saved is not in use either: nobody finds out only after
        // a restart that it was never kept.
        write_private(&self.path, &text)
            .map_err(|e| format!("could not write {}: {e}", self.path.display()))?;
        *chosen = next;
        Ok(Some(shown(key, value)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn place(name: &str) -> PathBuf {
        crate::home::of_a_test(&format!("settings-{name}")).join("settings.json")
    }

    #[test]
    fn a_choice_is_kept_and_everything_else_is_as_it_comes() {
        let path = place("kept");
        let settings = Settings::load(path.clone());
        assert_eq!(settings.get("agentCommand"), "claude");
        assert_eq!(
            settings.set("agentCommand", &json!("  claude --verbose ")),
            Ok(Some(json!("claude --verbose")))
        );
        assert_eq!(
            settings.set("agentCommand", &json!("claude --verbose")),
            Ok(None),
            "nothing changed"
        );
        let again = Settings::load(path.clone());
        assert_eq!(again.get("agentCommand"), "claude --verbose");
        assert_eq!(again.get("shellIntegration"), true);
        assert_eq!(
            std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
        // Only what was chosen is in the file, so a default can still change.
        let text = std::fs::read_to_string(&path).unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&text).unwrap(),
            json!({ "agentCommand": "claude --verbose" })
        );
        assert_eq!(
            again.set("agentCommand", &json!("")),
            Ok(Some(json!("claude")))
        );
    }

    #[test]
    fn a_secret_is_never_shown() {
        let settings = Settings::load(place("secret"));
        assert_eq!(settings.all()["telegramToken"], false);
        assert_eq!(settings.all().get("keepAwake"), None);
        assert_eq!(who_changes("keepAwake"), None);
        assert_eq!(
            settings.set("telegramToken", &json!("123:made-up")),
            Ok(Some(json!(true)))
        );
        assert_eq!(settings.get("telegramToken"), "123:made-up");
        let all = settings.all();
        assert_eq!(all["telegramToken"], true);
        assert!(!all.to_string().contains("made-up"));
        assert_eq!(
            settings.set("telegramToken", &json!("")),
            Ok(Some(json!(false)))
        );
    }

    #[test]
    fn what_is_no_value_for_it_is_refused() {
        let settings = Settings::load(place("refused"));
        for (key, value) in [
            ("shellIntegration", json!("yes")),
            ("shellIntegration", json!(null)),
            ("agentCommand", json!("claude\nrm -rf x")),
            ("agentFolders", json!({ "claude": ["/a"] })),
            ("agentFolders", json!({ "claude": ["work"], "codex": [] })),
            ("meterProviders", json!(["codex", 5])),
            ("meterProviders", json!(["../codex"])),
            ("telegramChat", json!("me")),
            ("telegramChat", json!("-")),
            ("telegramToken", json!("a b")),
            ("theme", json!("dark")),
        ] {
            assert!(settings.set(key, &value).is_err(), "{key} {value}");
        }
        assert_eq!(
            settings.set("meterProviders", &json!(["codex", "cursor", "codex"])),
            Ok(Some(json!(["codex", "cursor"])))
        );
        assert_eq!(
            settings.set("telegramChat", &json!("-100123")),
            Ok(Some(json!("-100123")))
        );
    }

    #[test]
    fn a_file_of_a_later_version_or_a_broken_one_loses_nothing() {
        let path = place("later");
        std::fs::write(&path, r#"{"later":[1],"shellIntegration":"odd"}"#).unwrap();
        let settings = Settings::load(path.clone());
        assert_eq!(settings.get("shellIntegration"), true);
        settings.set("remoteAccess", &json!(true)).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(
            text.contains("\"later\"") && text.contains("\"odd\""),
            "{text}"
        );

        std::fs::write(&path, "{ not json").unwrap();
        let settings = Settings::load(path.clone());
        assert_eq!(settings.get("remoteAccess"), false);
        assert_eq!(
            std::fs::read_to_string(path.with_extension("json.unreadable")).unwrap(),
            "{ not json"
        );
    }

    #[test]
    fn a_change_that_cannot_be_saved_is_not_in_use() {
        let path = place("unsaved");
        let settings = Settings::load(path.clone());
        let dir = path.parent().unwrap();
        std::fs::remove_dir(dir).unwrap();
        std::fs::write(dir, "in the way").unwrap();
        assert!(settings
            .set("remoteAccess", &json!(true))
            .unwrap_err()
            .contains("could not write"));
        assert_eq!(settings.get("remoteAccess"), false);
        std::fs::remove_file(dir).unwrap();
    }
}
