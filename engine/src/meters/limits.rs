//! What is left of the plans of Claude Code and Codex, in one small answer that a
//! phone can show without knowing where the numbers are from: the status line of
//! Claude Code, or quota-axi, whichever is newer.

use serde_json::{json, Value};

/// What the answer is made of.
#[derive(Default)]
pub struct Known {
    /// The newest of `agent_meters` with a limit in it.
    pub line: Option<Value>,
    /// The rows of quota-axi.
    pub quota: Option<Value>,
    /// The providers that the person has chosen for quota-axi.
    pub chosen: Vec<String>,
    /// That they are installed.
    pub claude: bool,
    pub codex: bool,
    /// There is a login of Codex. Whether it still works is not known.
    pub codex_login: bool,
}

fn nothing() -> Value {
    json!({ "five_hour": null, "seven_day": null, "src": null })
}

fn window(used: f64, resets_at: Option<i64>) -> Value {
    let used = (used.clamp(0.0, 100.0) * 10.0).round() / 10.0;
    json!({ "used_percentage": used, "resets_at": resets_at })
}

fn of_line(line: &Value) -> Value {
    let of = |name: &str| {
        let used = line[name]["used_percentage"].as_f64()?;
        Some(window(used, line[name]["resets_at"].as_i64()))
    };
    json!({
        "five_hour": of("five_hour"),
        "seven_day": of("seven_day"),
        "src": "status_line",
        "at": line["updated_at"],
    })
}

fn of_quota(row: &Value) -> Value {
    let of = |kind: &str| {
        let mut all = row["windows"].as_array()?.iter();
        let one = all.find(|window| window["kind"] == kind)?;
        let left = || one["left"].as_f64().map(|left| 1.0 - left);
        let used = one["used"].as_f64().or_else(left)?;
        Some(window(used * 100.0, one["resets_at"].as_i64()))
    };
    let mut said = json!({
        "five_hour": of("session"),
        "seven_day": of("weekly"),
        "src": "quota",
    });
    for (name, value) in [("at", &row["refreshed_at"]), ("plan", &row["plan"])] {
        if !value.is_null() {
            said[name] = value.clone();
        }
    }
    said
}

/// Whether the login of a row works. `None`: it does not say.
fn signed_in(row: &Value) -> Option<bool> {
    let not = row["not_set_up"] == true || row["auth"] == "unusable";
    match row["status"].as_str() {
        _ if not => Some(false),
        Some("auth_required") => Some(false),
        Some("fresh" | "stale" | "rate_limited") => Some(true),
        _ => None,
    }
}

impl Known {
    fn has_chosen(&self, id: &str) -> bool {
        self.chosen.iter().any(|chosen| chosen == id)
    }

    /// The row of a provider's default account.
    fn row(&self, id: &str) -> Option<&Value> {
        let rows = self.quota.as_ref().filter(|_| self.has_chosen(id))?;
        let mut rows = rows.as_array()?.iter();
        rows.find(|row| row["id"] == id && row["folder"].is_null())
    }

    pub fn answer(&self) -> Value {
        let has_one = |said: &Value| !said["five_hour"].is_null() || !said["seven_day"].is_null();
        let line = self.line.as_ref().map(of_line);
        let quota = self.row("claude").map(of_quota).filter(has_one);
        // The first of two that are equally new.
        let newest = [quota, line]
            .into_iter()
            .flatten()
            .max_by_key(|said| said["at"].as_i64());
        let claude = newest.or(self.claude.then(nothing));
        let mut answer = json!({ "claude": claude });

        let row = self.row("codex");
        if self.codex || self.codex_login || row.is_some() {
            let mut codex = row.map_or_else(nothing, of_quota);
            let login = self.codex_login.then_some(true);
            let login = login.or(self.codex.then_some(false));
            codex["logged_in"] = json!(row.and_then(signed_in).or(login));
            codex["installed"] = json!(self.codex);
            codex["metered"] = json!(self.has_chosen("codex"));
            answer["codex"] = codex;
        }
        answer
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(id: &str, status: &str, at: i64) -> Value {
        json!({
            "key": id,
            "id": id,
            "status": status,
            "refreshed_at": at,
            "plan": "max",
            "folder": null,
            "not_set_up": false,
            "windows": [
                { "kind": "session", "used": 0.5, "left": 0.5, "resets_at": 1_800_000_100 },
                { "kind": "weekly", "used": null, "left": 0.25, "resets_at": null },
            ],
        })
    }

    #[test]
    fn what_is_not_known_is_said_to_be_unknown() {
        assert_eq!(Known::default().answer(), json!({ "claude": null }));
        let known = Known {
            claude: true,
            ..Known::default()
        };
        assert_eq!(known.answer(), json!({ "claude": nothing() }));
    }

    #[test]
    fn the_newer_of_the_two_counts() {
        let line = |at: i64| {
            Some(json!({
                "five_hour": { "used_percentage": 72.04, "resets_at": 1_800_000_000 },
                "seven_day": null,
                "updated_at": at,
            }))
        };
        let mut known = Known {
            line: line(100),
            quota: Some(json!([row("claude", "fresh", 200)])),
            ..Known::default()
        };
        let of_line = json!({
            "five_hour": { "used_percentage": 72.0, "resets_at": 1_800_000_000 },
            "seven_day": null,
            "src": "status_line",
            "at": 100,
        });
        assert_eq!(
            known.answer()["claude"],
            of_line,
            "the other was not chosen"
        );
        known.chosen = vec!["claude".into()];
        let of_quota = json!({
            "five_hour": { "used_percentage": 50.0, "resets_at": 1_800_000_100 },
            "seven_day": { "used_percentage": 75.0, "resets_at": null },
            "src": "quota",
            "at": 200,
            "plan": "max",
        });
        assert_eq!(known.answer(), json!({ "claude": of_quota }));
        known.line = line(200);
        assert_eq!(known.answer()["claude"]["src"], "status_line");
    }

    #[test]
    fn a_login_of_codex_is_there_or_does_not_work() {
        let mut known = Known {
            codex: true,
            ..Known::default()
        };
        let mut codex = nothing();
        codex["logged_in"] = json!(false);
        codex["installed"] = json!(true);
        codex["metered"] = json!(false);
        assert_eq!(known.answer()["codex"], codex);
        known.codex_login = true;
        assert_eq!(known.answer()["codex"]["logged_in"], true);
        known.chosen = vec!["codex".into()];
        for (status, works) in [("auth_required", false), ("error", true), ("stale", true)] {
            known.quota = Some(json!([row("codex", status, 1)]));
            let codex = &known.answer()["codex"];
            assert_eq!(
                (&codex["logged_in"], &codex["metered"]),
                (&json!(works), &json!(true))
            );
        }
        known.codex = false;
        known.quota = None;
        let codex = &known.answer()["codex"];
        assert_eq!(
            (&codex["installed"], &codex["logged_in"]),
            (&json!(false), &json!(true))
        );
    }
}
