//! Plan limits for a device (`limits`, a read rpc): Claude Code's 5-hour and
//! weekly windows, and Codex's, in one small answer a phone can show without
//! knowing where the numbers come from.
//!
//! Two sources, both already used by Meters on this computer:
//! - Claude Code's status line through `pd-meter` (meter_bridge.rs): exact and
//!   local, but only while a terminal runs Claude Code with it set up;
//! - quota-axi (quota.rs), for the providers the person connected in Settings
//!   (`meterProviders`): asks each vendor, so it is read at most once a minute
//!   here and never makes a device wait more than a few seconds.
//!
//! Codex's login is told from its own login file, without asking OpenAI.

use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// A quota-axi reading younger than this is answered from memory.
const QUOTA_REUSE: Duration = Duration::from_secs(60);
/// How long a device waits for a quota-axi reading before it is answered
/// without one (the reading still lands in memory for the next ask).
const QUOTA_WAIT: Duration = Duration::from_secs(8);

/// The last quota-axi reading: when, for which providers, the rows (as JSON).
static QUOTA: Mutex<Option<(Instant, Vec<String>, Value)>> = Mutex::new(None);
/// A reading is running (one at a time).
static READING: Mutex<bool> = Mutex::new(false);

/// `used_percentage` (0..100, one decimal) and `resets_at` (epoch seconds or
/// null): the shape of `agent_meters`' `five_hour` / `seven_day`.
fn window(used: f64, resets_at: Option<i64>) -> Value {
    json!({ "used_percentage": (used.clamp(0.0, 100.0) * 10.0).round() / 10.0, "resets_at": resets_at })
}

/// A quota-axi window (`used`/`left` are shares 0..1) in the device's shape.
fn quota_window(w: &Value) -> Option<Value> {
    let used = w["used"]
        .as_f64()
        .or_else(|| w["left"].as_f64().map(|l| 1.0 - l))?;
    Some(window(used * 100.0, w["resets_at"].as_i64()))
}

/// The 5-hour (quota-axi kind `session`) and weekly window of one quota-axi
/// row (the provider's default account), plus when it was read.
fn from_quota_row(row: &Value) -> Value {
    let wins = row["windows"].as_array().cloned().unwrap_or_default();
    let of = |kind: &str| {
        wins.iter()
            .find(|w| w["kind"] == kind)
            .and_then(quota_window)
    };
    let mut v = json!({ "five_hour": of("session"), "seven_day": of("weekly"), "src": "quota" });
    if let Some(at) = row["refreshed_at"].as_i64() {
        v["at"] = at.into();
    }
    if let Some(p) = row["plan"].as_str() {
        v["plan"] = p.into();
    }
    v
}

/// Is that quota-axi row a login that works? `None` when it cannot tell.
fn row_logged_in(row: &Value) -> Option<bool> {
    if row["not_set_up"] == true || row["status"] == "auth_required" || row["auth"] == "unusable" {
        return Some(false);
    }
    match row["status"].as_str() {
        Some("fresh" | "stale" | "rate_limited") => Some(true),
        _ => None,
    }
}

/// The default-account row of `id` in a quota-axi reading.
fn quota_row<'a>(rows: &'a Value, id: &str) -> Option<&'a Value> {
    rows.as_array()?
        .iter()
        .find(|r| r["id"] == id && r["folder"].is_null())
}

/// Desktop settings (the Tauri store file `settings.json` in the app data
/// folder): which providers Meters reads through quota-axi.
fn meter_providers(settings: Option<&Path>) -> Vec<String> {
    let Some(text) = settings.and_then(|p| std::fs::read_to_string(p).ok()) else {
        return Vec::new();
    };
    let v: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    let mut ids: Vec<String> = v["meterProviders"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str())
                .filter(|x| matches!(*x, "claude" | "codex"))
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    // Before quota-axi, Codex had its own switch (settings.svelte.ts).
    if !v["meterProviders"].is_array() && v["codexMeter"] == true {
        ids.push("codex".into());
    }
    ids.sort();
    ids.dedup();
    ids
}

fn settings_file() -> Option<PathBuf> {
    // The meter folder is `<app data>/meters` (meter_bridge::init).
    Some(crate::meter_bridge::dir()?.parent()?.join("settings.json"))
}

/// Codex's login folder: `CODEX_HOME`, else `~/.codex`.
fn codex_home() -> Option<PathBuf> {
    match std::env::var_os("CODEX_HOME").filter(|v| !v.is_empty()) {
        Some(h) => Some(PathBuf::from(h)),
        None => Some(crate::proc::home()?.join(".codex")),
    }
}

/// A Codex login file is there (not checked with OpenAI).
fn codex_login_file(home: Option<&Path>) -> bool {
    home.map(|h| h.join("auth.json"))
        .and_then(|p| std::fs::metadata(p).ok())
        .is_some_and(|m| m.is_file() && m.len() > 2)
}

/// What the answer is made of, so it can be put together (and tested)
/// without the outside world.
pub struct Sources {
    /// The freshest status-line report with a limit in it (`TermMeter` as JSON).
    pub status_line: Option<Value>,
    /// The latest quota-axi rows (`QuotaRow` list as JSON), when any.
    pub quota: Option<Value>,
    /// Providers connected in Settings ▸ Meters.
    pub providers: Vec<String>,
    pub codex_installed: bool,
    pub codex_login_file: bool,
    pub claude_installed: bool,
}

/// `{ claude: {...} | null, codex?: {...} }` (BRIDGE_PROTOCOL.md, `limits`).
pub fn answer(s: &Sources) -> Value {
    let quota_claude = s
        .quota
        .as_ref()
        .filter(|_| s.providers.iter().any(|p| p == "claude"))
        .and_then(|q| quota_row(q, "claude"))
        .map(from_quota_row)
        .filter(|v| !v["five_hour"].is_null() || !v["seven_day"].is_null());
    let line = s.status_line.as_ref().map(|m| {
        let w = |k: &str| m[k].as_object().map(|o| window(o["used_percentage"].as_f64().unwrap_or(0.0), o["resets_at"].as_i64()));
        json!({ "five_hour": w("five_hour"), "seven_day": w("seven_day"), "src": "status_line", "at": m["updated_at"] })
    });
    // The newer of the two.
    let claude = match (line, quota_claude) {
        (Some(l), Some(q)) => Some(
            if q["at"].as_i64().unwrap_or(0) > l["at"].as_i64().unwrap_or(0) {
                q
            } else {
                l
            },
        ),
        (l, q) => l.or(q),
    };
    let mut out = json!({ "claude": claude });
    if s.claude_installed && out["claude"].is_null() {
        out["claude"] = json!({ "five_hour": null, "seven_day": null, "src": null });
    }
    let codex_row = s
        .quota
        .as_ref()
        .filter(|_| s.providers.iter().any(|p| p == "codex"))
        .and_then(|q| quota_row(q, "codex"));
    if s.codex_installed || s.codex_login_file || codex_row.is_some() {
        let mut c = match codex_row {
            Some(r) => from_quota_row(r),
            None => json!({ "five_hour": null, "seven_day": null, "src": null }),
        };
        let logged = codex_row.and_then(row_logged_in).or(if s.codex_login_file {
            Some(true)
        } else if s.codex_installed {
            Some(false)
        } else {
            None
        });
        c["logged_in"] = json!(logged);
        c["installed"] = s.codex_installed.into();
        c["metered"] = s.providers.iter().any(|p| p == "codex").into();
        out["codex"] = c;
    }
    out
}

/// The quota-axi reading for these providers: from memory when young enough,
/// else read now (waiting at most `QUOTA_WAIT`).
async fn quota_rows(providers: &[String]) -> Option<Value> {
    if providers.is_empty() {
        return None;
    }
    let cached = QUOTA
        .lock()
        .unwrap()
        .as_ref()
        .filter(|(_, ids, _)| ids == providers)
        .map(|(at, _, v)| (*at, v.clone()));
    if let Some((at, v)) = &cached {
        if at.elapsed() < QUOTA_REUSE {
            return Some(v.clone());
        }
    }
    {
        let mut busy = READING.lock().unwrap();
        if *busy {
            return cached.map(|(_, v)| v);
        }
        *busy = true;
    }
    let ids = providers.to_vec();
    let job = tauri::async_runtime::spawn(async move {
        let res = crate::quota::quota_read(ids.clone(), None).await;
        let v = res.ok().and_then(|rows| serde_json::to_value(rows).ok());
        if let Some(v) = &v {
            *QUOTA.lock().unwrap() = Some((Instant::now(), ids, v.clone()));
        }
        *READING.lock().unwrap() = false;
        v
    });
    match tokio::time::timeout(QUOTA_WAIT, job).await {
        Ok(Ok(Some(v))) => Some(v),
        // Failed, or still reading: what was known before, if anything.
        _ => cached.map(|(_, v)| v),
    }
}

/// The `limits` rpc.
pub async fn limits() -> Result<Value, String> {
    let providers = meter_providers(settings_file().as_deref());
    let status_line = tauri::async_runtime::spawn_blocking(crate::meter_bridge::freshest_plan)
        .await
        .ok()
        .flatten()
        .and_then(|m| serde_json::to_value(m).ok());
    let quota = quota_rows(&providers).await;
    let home = codex_home();
    Ok(answer(&Sources {
        status_line,
        quota,
        codex_installed: crate::proc::find_tool("codex").is_some(),
        codex_login_file: codex_login_file(home.as_deref()),
        claude_installed: crate::proc::find_tool("claude").is_some(),
        providers,
    }))
}

/// `agent_login`: the command a terminal runs to log in to that provider.
pub fn login_command(provider: &str) -> Result<&'static str, String> {
    let (cmd, tool, name) = match provider {
        "claude" => ("claude auth login", "claude", "Claude Code"),
        "codex" => ("codex login", "codex", "Codex"),
        _ => return Err(format!("unknown provider: {provider}")),
    };
    if crate::proc::find_tool(tool).is_none() {
        return Err(format!("{name} is not installed on this computer"));
    }
    Ok(cmd)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn none() -> Sources {
        Sources {
            status_line: None,
            quota: None,
            providers: Vec::new(),
            codex_installed: false,
            codex_login_file: false,
            claude_installed: false,
        }
    }

    fn row(id: &str, status: &str, at: i64, wins: Value) -> Value {
        json!({ "key": id, "id": id, "name": id, "status": status, "refreshed_at": at, "windows": wins, "folder": null, "not_set_up": false, "plan": "max" })
    }

    #[test]
    fn nothing_known_says_so() {
        assert_eq!(answer(&none()), json!({ "claude": null }));
        let mut s = none();
        s.claude_installed = true;
        assert_eq!(
            answer(&s),
            json!({ "claude": { "five_hour": null, "seven_day": null, "src": null } })
        );
    }

    #[test]
    fn the_status_line_gives_claude_s_windows() {
        let mut s = none();
        s.status_line = Some(
            json!({ "id": "x", "five_hour": { "used_percentage": 72.04, "resets_at": 1_800_000_000 }, "seven_day": { "used_percentage": 41.0, "resets_at": null }, "updated_at": 1_799_999_000 }),
        );
        let a = answer(&s);
        assert_eq!(
            a["claude"]["five_hour"],
            json!({ "used_percentage": 72.0, "resets_at": 1_800_000_000 })
        );
        assert_eq!(
            a["claude"]["seven_day"],
            json!({ "used_percentage": 41.0, "resets_at": null })
        );
        assert_eq!(
            (a["claude"]["src"].as_str(), a["claude"]["at"].as_i64()),
            (Some("status_line"), Some(1_799_999_000))
        );
        assert!(
            a.get("codex").is_none(),
            "no Codex on this computer: no Codex line"
        );
    }

    #[test]
    fn quota_axi_counts_only_for_connected_providers_and_the_newer_source_wins() {
        let wins = json!([
            { "id": "five_hour", "label": "Session", "kind": "session", "used": 0.5, "left": 0.5, "resets_at": 1_800_000_100 },
            { "id": "seven_day", "label": "Weekly", "kind": "weekly", "used": null, "left": 0.25, "resets_at": 1_800_500_000 },
        ]);
        let mut s = none();
        s.quota = Some(json!([
            row("claude", "fresh", 1_799_999_500, wins.clone()),
            row("codex", "fresh", 1_799_999_500, wins)
        ]));
        assert_eq!(
            answer(&s)["claude"],
            Value::Null,
            "not connected in Settings: not read"
        );
        s.providers = vec!["claude".into(), "codex".into()];
        let a = answer(&s);
        assert_eq!(
            a["claude"]["five_hour"],
            json!({ "used_percentage": 50.0, "resets_at": 1_800_000_100 })
        );
        assert_eq!(
            a["claude"]["seven_day"]["used_percentage"], 75.0,
            "used from what is left"
        );
        assert_eq!(a["claude"]["src"], "quota");
        assert_eq!(a["codex"]["logged_in"], true);
        assert_eq!(a["codex"]["metered"], true);
        // An older status line loses; a newer one wins.
        s.status_line = Some(
            json!({ "five_hour": { "used_percentage": 10.0, "resets_at": null }, "updated_at": 1_799_999_000 }),
        );
        assert_eq!(answer(&s)["claude"]["src"], "quota");
        s.status_line = Some(
            json!({ "five_hour": { "used_percentage": 10.0, "resets_at": null }, "updated_at": 1_800_000_000 }),
        );
        assert_eq!(answer(&s)["claude"]["src"], "status_line");
    }

    #[test]
    fn codex_login_is_told_from_its_row_else_its_file() {
        let mut s = none();
        s.codex_installed = true;
        let c = answer(&s)["codex"].clone();
        assert_eq!(
            c,
            json!({ "five_hour": null, "seven_day": null, "src": null, "logged_in": false, "installed": true, "metered": false })
        );
        s.codex_login_file = true;
        assert_eq!(answer(&s)["codex"]["logged_in"], true);
        // quota-axi says the login does not work: that wins over the file.
        s.providers = vec!["codex".into()];
        s.quota = Some(json!([row("codex", "auth_required", 1, json!([]))]));
        assert_eq!(answer(&s)["codex"]["logged_in"], false);
        // A failed read cannot tell: the file decides.
        s.quota = Some(json!([row("codex", "error", 1, json!([]))]));
        assert_eq!(answer(&s)["codex"]["logged_in"], true);
        // Only a login file, no CLI.
        let mut s = none();
        s.codex_login_file = true;
        assert_eq!(answer(&s)["codex"]["installed"], false);
        assert_eq!(answer(&s)["codex"]["logged_in"], true);
    }

    #[test]
    fn settings_choose_the_providers() {
        let d = std::env::temp_dir().join(format!("pd-limits-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("settings.json");
        assert!(meter_providers(Some(&f)).is_empty(), "no file");
        std::fs::write(
            &f,
            r#"{"meterProviders":["codex","cursor","claude","codex"],"other":1}"#,
        )
        .unwrap();
        assert_eq!(
            meter_providers(Some(&f)),
            ["claude", "codex"],
            "known ones, once"
        );
        std::fs::write(&f, r#"{"codexMeter":true}"#).unwrap();
        assert_eq!(meter_providers(Some(&f)), ["codex"], "the old switch");
        std::fs::write(&f, "not json").unwrap();
        assert!(meter_providers(Some(&f)).is_empty());
        assert!(meter_providers(None).is_empty());
        // Codex's login file.
        assert!(!codex_login_file(Some(&d)));
        std::fs::write(d.join("auth.json"), r#"{"tokens":{}}"#).unwrap();
        assert!(codex_login_file(Some(&d)));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn login_commands_are_fixed() {
        assert_eq!(
            login_command("cursor").unwrap_err(),
            "unknown provider: cursor"
        );
        assert!(login_command("claude; rm -rf /").is_err());
        if crate::proc::find_tool("codex").is_some() {
            assert_eq!(login_command("codex").unwrap(), "codex login");
        } else {
            assert_eq!(
                login_command("codex").unwrap_err(),
                "Codex is not installed on this computer"
            );
        }
    }
}
