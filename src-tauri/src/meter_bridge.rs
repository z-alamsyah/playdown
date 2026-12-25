//! Exact meters from Claude Code's status line (opt-in).
//!
//! Claude Code hands its status line command a JSON status after each reply,
//! with the context window size and, on Pro/Max plans, the 5-hour and weekly
//! limits. That is the only documented local source for those numbers. The
//! `pd-meter` script (shell-integration/pd-meter) wraps the user's own status
//! line command: inside a Playdown terminal it copies the JSON to
//! `<meter dir>/<terminal id>.json`, which this module reads.
//!
//! Playdown never edits Claude Code's settings: it shows the line to add and
//! the user pastes it. No sign-in is read and nothing goes over the network.

use serde::Serialize;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::UNIX_EPOCH;
use tauri::{AppHandle, Manager};

pub(crate) const SCRIPT: &str = include_str!("../shell-integration/pd-meter");
/// A status JSON is a few KB; anything bigger is not one.
const MAX_FILE: u64 = 256 * 1024;

static DIR: OnceLock<Option<PathBuf>> = OnceLock::new();

/// Create the meter folder (owner only) and drop files left by the last run.
pub fn init(app: &AppHandle) {
    DIR.get_or_init(|| {
        let dir = app.path().app_data_dir().ok()?.join("meters");
        std::fs::create_dir_all(&dir).ok()?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700));
        }
        if let Ok(rd) = std::fs::read_dir(&dir) {
            for e in rd.flatten() {
                let _ = std::fs::remove_file(e.path());
            }
        }
        Some(dir)
    });
}

/// The folder new terminals get as PLAYDOWN_METER_DIR.
pub fn dir() -> Option<&'static Path> {
    DIR.get()?.as_deref()
}

/// Terminal ids are UUIDs; anything else never becomes part of a path.
fn valid_id(id: &str) -> bool {
    id.len() == 36
        && id.char_indices().all(|(i, c)| {
            if matches!(i, 8 | 13 | 18 | 23) {
                c == '-'
            } else {
                c.is_ascii_hexdigit()
            }
        })
}

/// A closed terminal's file goes with it.
pub fn forget(id: &str) {
    if let (true, Some(d)) = (valid_id(id), dir()) {
        let _ = std::fs::remove_file(d.join(format!("{id}.json")));
    }
}

#[derive(Serialize, Debug, PartialEq)]
pub struct Window {
    pub used_percentage: f64,
    pub resets_at: Option<u64>,
}

#[derive(Serialize, Debug, PartialEq)]
pub struct TermMeter {
    pub id: String,
    pub session_id: Option<String>,
    pub model: Option<String>,
    pub context_size: Option<u64>,
    /// Input + cache tokens of the latest reply (the full window, unlike
    /// Claude Code's own percentage, which is against the auto-compact point).
    pub context_used: Option<u64>,
    pub five_hour: Option<Window>,
    pub seven_day: Option<Window>,
    pub cost_usd: Option<f64>,
    /// When the status was written, epoch seconds.
    pub updated_at: u64,
}

fn window(v: &Value) -> Option<Window> {
    let used = v
        .get("used_percentage")?
        .as_f64()
        .filter(|p| p.is_finite())?;
    Some(Window {
        used_percentage: used.clamp(0.0, 100.0),
        resets_at: v.get("resets_at").and_then(Value::as_u64),
    })
}

fn parse(id: &str, raw: &[u8], updated_at: u64) -> Option<TermMeter> {
    let v: Value = serde_json::from_slice(raw).ok()?;
    let s = |p: &str| v.pointer(p).and_then(Value::as_str).map(str::to_owned);
    let n = |p: &str| v.pointer(p).and_then(Value::as_u64);
    Some(TermMeter {
        id: id.to_owned(),
        session_id: s("/session_id"),
        model: s("/model/display_name").or_else(|| s("/model/id")),
        context_size: n("/context_window/context_window_size").filter(|n| *n > 0),
        context_used: n("/context_window/total_input_tokens"),
        five_hour: v.pointer("/rate_limits/five_hour").and_then(window),
        seven_day: v.pointer("/rate_limits/seven_day").and_then(window),
        cost_usd: v
            .pointer("/cost/total_cost_usd")
            .and_then(Value::as_f64)
            .filter(|c| c.is_finite()),
        updated_at,
    })
}

fn read_meters(dir: &Path, ids: &[String]) -> Vec<TermMeter> {
    ids.iter()
        .filter(|id| valid_id(id))
        .take(64)
        .filter_map(|id| {
            let path = dir.join(format!("{id}.json"));
            let meta = std::fs::metadata(&path).ok()?;
            if !meta.is_file() || meta.len() > MAX_FILE {
                return None;
            }
            let at = meta
                .modified()
                .ok()?
                .duration_since(UNIX_EPOCH)
                .ok()?
                .as_secs();
            parse(id, &std::fs::read(&path).ok()?, at)
        })
        .collect()
}

/// The newest status-line report that holds a plan limit, of any terminal
/// (a device asking `limits` knows no terminal ids).
pub fn freshest_plan() -> Option<TermMeter> {
    let dir = dir()?;
    let ids: Vec<String> = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter_map(|e| e.file_name().to_str()?.strip_suffix(".json").map(str::to_owned))
        .filter(|id| valid_id(id))
        .take(256)
        .collect();
    freshest_of(read_meters_all(dir, &ids))
}

/// Like `read_meters`, without its cap of 64 (ids come from the folder itself).
fn read_meters_all(dir: &Path, ids: &[String]) -> Vec<TermMeter> {
    ids.chunks(64).flat_map(|c| read_meters(dir, c)).collect()
}

fn freshest_of(all: Vec<TermMeter>) -> Option<TermMeter> {
    all.into_iter().filter(|m| m.five_hour.is_some() || m.seven_day.is_some()).max_by_key(|m| m.updated_at)
}

/// Status line data for these terminals, where the bridge wrote any.
#[tauri::command]
pub async fn agent_meters(ids: Vec<String>) -> Vec<TermMeter> {
    let Some(dir) = dir() else {
        return Vec::new();
    };
    tauri::async_runtime::spawn_blocking(move || read_meters(dir, &ids))
        .await
        .unwrap_or_default()
}


pub(crate) fn sh_quote(s: &str) -> String {
    if !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || "/._-+:@%".contains(c))
    {
        s.to_owned()
    } else {
        format!("'{}'", s.replace('\'', r"'\''"))
    }
}

/// The status line command that runs the script, then the user's own one.
pub(crate) fn wrapped(current: Option<&str>, script: &str) -> String {
    let script = sh_quote(script);
    match current.map(str::trim).filter(|c| !c.is_empty()) {
        None => script,
        Some(c) if c.contains("pd-meter") => c.to_owned(),
        // Pipes, redirects and the like must stay one command for sh.
        Some(c) if c.chars().any(|ch| "|;&<>$`()\n*?!{}".contains(ch)) => {
            format!("{script} sh -c {}", sh_quote(c))
        }
        Some(c) => format!("{script} {c}"),
    }
}

pub(crate) fn write_script(path: &Path) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    // Temp + rename: a status line running meanwhile never sees half a file.
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, SCRIPT)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o755))?;
    }
    std::fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "0b5c3a7e-1d2f-4a6b-9c8d-7e6f5a4b3c2d";

    #[test]
    fn ids_must_be_uuids() {
        assert!(valid_id(ID));
        assert!(!valid_id("../../etc/passwd"));
        assert!(!valid_id("0b5c3a7e-1d2f-4a6b-9c8d-7e6f5a4b3c2"));
        assert!(!valid_id("0b5c3a7e/1d2f-4a6b-9c8d-7e6f5a4b3c2d"));
    }

    #[test]
    fn parses_the_documented_status() {
        let raw = br#"{"session_id":"s1","model":{"id":"claude-fable-5-2","display_name":"Fable 5.2"},
            "context_window":{"total_input_tokens":250000,"total_output_tokens":10,"context_window_size":1000000,"used_percentage":null},
            "rate_limits":{"five_hour":{"used_percentage":48,"resets_at":1797358200},"seven_day":{"used_percentage":8.5,"resets_at":1797944400}},
            "cost":{"total_cost_usd":1.25}}"#;
        let m = parse(ID, raw, 7).unwrap();
        assert_eq!(m.session_id.as_deref(), Some("s1"));
        assert_eq!(m.model.as_deref(), Some("Fable 5.2"));
        assert_eq!(
            (m.context_used, m.context_size),
            (Some(250000), Some(1000000))
        );
        assert_eq!(
            m.five_hour,
            Some(Window {
                used_percentage: 48.0,
                resets_at: Some(1797358200)
            })
        );
        assert_eq!(m.seven_day.unwrap().used_percentage, 8.5);
        assert_eq!(m.cost_usd, Some(1.25));
    }

    #[test]
    fn missing_parts_stay_unknown() {
        let m = parse(ID, br#"{"model":{"id":"x"},"context_window":{"context_window_size":0},"rate_limits":{"five_hour":{"used_percentage":null}}}"#, 0).unwrap();
        assert_eq!(m.model.as_deref(), Some("x"));
        assert_eq!(m.context_size, None);
        assert_eq!(m.five_hour, None);
        assert_eq!(m.seven_day, None);
        assert!(parse(ID, b"not json", 0).is_none());
    }

    #[test]
    fn reads_only_valid_small_files() {
        let dir = std::env::temp_dir().join(format!("pd-meters-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(format!("{ID}.json")), br#"{"session_id":"a"}"#).unwrap();
        let big = "0b5c3a7e-1d2f-4a6b-9c8d-000000000000";
        std::fs::write(
            dir.join(format!("{big}.json")),
            vec![b' '; MAX_FILE as usize + 1],
        )
        .unwrap();
        let got = read_meters(
            &dir,
            &[ID.into(), big.into(), "../x".into(), "missing".into()],
        );
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].session_id.as_deref(), Some("a"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn wraps_the_users_status_line() {
        let s = "/Users/me/.playdown/bin/pd-meter";
        assert_eq!(wrapped(None, s), s);
        assert_eq!(wrapped(Some("  "), s), s);
        assert_eq!(
            wrapped(Some(r#"bash "/Users/me/.claude/statusline-command.sh""#), s),
            r#"/Users/me/.playdown/bin/pd-meter bash "/Users/me/.claude/statusline-command.sh""#
        );
        assert_eq!(
            wrapped(Some("cat | jq -r '.model.id'"), s),
            r#"/Users/me/.playdown/bin/pd-meter sh -c 'cat | jq -r '\''.model.id'\'''"#
        );
        let already = "/Users/me/.playdown/bin/pd-meter bash x.sh";
        assert_eq!(wrapped(Some(already), s), already);
        assert_eq!(
            wrapped(None, "/Users/my name/pd-meter"),
            "'/Users/my name/pd-meter'"
        );
    }

    /// The script itself: writes inside Playdown, writes nothing outside,
    /// and passes the status through to the wrapped command.
    #[cfg(unix)]
    #[test]
    fn script_copies_status_and_runs_the_wrapped_command() {
        let base = std::env::temp_dir().join(format!("pd-meter-sh-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let meters = base.join("meter dir");
        std::fs::create_dir_all(&meters).unwrap();
        let script = base.join("pd-meter");
        write_script(&script).unwrap();
        let run = |env: &[(&str, &str)], args: &[&str]| {
            let mut cmd = std::process::Command::new(&script);
            cmd.args(args)
                .env_remove("PLAYDOWN_TERM_ID")
                .env_remove("PLAYDOWN_METER_DIR");
            for (k, v) in env {
                cmd.env(k, v);
            }
            let mut child = cmd
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::piped())
                .spawn()
                .unwrap();
            use std::io::Write;
            child
                .stdin
                .take()
                .unwrap()
                .write_all(br#"{"session_id":"z"}"#)
                .unwrap();
            let out = child.wait_with_output().unwrap();
            assert!(out.status.success());
            String::from_utf8(out.stdout).unwrap()
        };
        let dir = meters.to_str().unwrap();
        let shown = run(
            &[("PLAYDOWN_TERM_ID", ID), ("PLAYDOWN_METER_DIR", dir)],
            &["cat"],
        );
        assert_eq!(shown, r#"{"session_id":"z"}"#);
        let written = std::fs::read_to_string(meters.join(format!("{ID}.json"))).unwrap();
        assert_eq!(written, r#"{"session_id":"z"}"#);
        std::fs::remove_file(meters.join(format!("{ID}.json"))).unwrap();

        assert_eq!(run(&[], &["cat"]), r#"{"session_id":"z"}"#);
        assert_eq!(
            run(
                &[("PLAYDOWN_TERM_ID", "../evil"), ("PLAYDOWN_METER_DIR", dir)],
                &[]
            ),
            ""
        );
        assert_eq!(
            std::fs::read_dir(&meters).unwrap().count(),
            0,
            "nothing written outside Playdown"
        );
        let _ = std::fs::remove_dir_all(&base);
    }
}
