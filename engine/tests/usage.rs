//! What each session takes of the computer, on the real program. Claude Code is
//! made up: a shell that is called so.
#![cfg(feature = "demo")]

mod common;

use common::{b64, Desktop, Net, Place};
use serde_json::{json, Value};
use std::fs;
use std::os::unix::fs::symlink;

const TALK: &str = "5b1e7c44-20d9-4f6e-8a37-c2f0b96d1e58";

fn types(desktop: &mut Desktop, id: &Value, line: &str) {
    desktop.say(json!({ "op": "input", "id": id, "data": b64(&format!("{line}\r")) }));
}

/// The next point of a session, or of the computer, that is like this.
fn point(desktop: &mut Desktop, id: Option<&Value>, is: impl Fn(&Value) -> bool) -> Value {
    loop {
        let event = desktop.event("usage").unwrap();
        if event.get("id") == id && is(&event["point"]) {
            return event["point"].clone();
        }
    }
}

#[test]
fn a_session_says_what_it_takes_and_what_of_it_claude_runs() {
    let place = Place::new("usage");
    symlink("/bin/sh", place.person().join("claude")).unwrap();
    fs::create_dir_all(place.person().join("app/.git")).unwrap();
    fs::write(
        place.person().join("app/.git/HEAD"),
        "ref: refs/heads/side\n",
    )
    .unwrap();
    place.ok("start");
    let mut desktop = Desktop::connect(&place);
    let app = json!({ "path": place.person().join("app") });
    let ws = desktop.ask("workspace_open", app)["ws"].clone();
    let id = desktop.ask("term_open", json!({ "ws": ws }))["id"].clone();
    let detail = desktop.ask("session_detail", json!({ "id": id }));
    assert_eq!(
        (
            &detail["id"],
            &detail["kind"],
            &detail["ws"],
            &detail["branch"]
        ),
        (&id, &json!("terminal"), &ws, &json!("side"))
    );
    assert!(detail["opened"].is_u64() && detail["now"]["mem"].as_u64() > Some(100_000));
    assert!(detail.get("claude").is_none() && detail["now"].get("tool_cpu").is_none());
    assert_eq!(
        detail["top"].as_array().unwrap().len(),
        1,
        "the shell: {detail}"
    );

    // Claude Code runs something that keeps a core busy, and says what it is at.
    let said = json!({ "session_id": TALK, "model": { "id": "claude-x" }, "cost": { "total_cost_usd": 0.5 } });
    fs::write(place.person().join("said"), said.to_string()).unwrap();
    let meter = concat!(env!("CARGO_MANIFEST_DIR"), "/shell/pd-meter");
    types(&mut desktop, &id, &format!("sh {meter} < ~/said"));
    types(
        &mut desktop,
        &id,
        "~/claude -c 'while :; do :; done & sleep 65 & wait'",
    );
    for of in [json!({ "id": id, "on": true }), json!({ "on": true })] {
        assert_eq!(desktop.ask("usage_watch", of), Value::Null);
    }
    let busy = |point: &Value| point["tool_cpu"].as_f64() > Some(0.2);
    let seen = point(&mut desktop, Some(&id), busy);
    let (cpu, tools) = (
        seen["cpu"].as_f64().unwrap(),
        seen["tool_cpu"].as_f64().unwrap(),
    );
    assert!(cpu >= tools && cpu < 2.0, "{seen}");
    assert!(seen["mem"].as_u64() > seen["tool_mem"].as_u64(), "{seen}");
    let whole = point(&mut desktop, None, |_| true);
    assert!(whole["cpu"].as_f64() > Some(0.0) && whole["mem"].as_u64() > Some(100 << 20));
    assert!(whole["swap"].is_u64() && seen["swap"].is_null(), "{whole}");

    let detail = desktop.ask("session_detail", json!({ "id": id }));
    let claude = json!({ "session_id": TALK, "model": "claude-x", "cost_usd": 0.5 });
    assert_eq!(detail["claude"], claude);
    assert!(detail["now"]["tool_cpu"].as_f64() > Some(0.2), "{detail}");
    let top = detail["top"].as_array().unwrap();
    assert!(
        top.len() == 4 && top[0]["cpu"].as_f64() > Some(0.2),
        "{detail}"
    );

    let last = |desktop: &mut Desktop, args: Value| {
        let history = desktop.ask("usage_history", args);
        history["points"].as_array().unwrap().last().cloned()
    };
    let hour = json!({ "id": id, "range": "1h" });
    assert!(last(&mut desktop, hour.clone()).unwrap()["t"].as_u64() >= seen["t"].as_u64());
    let day = last(&mut desktop, json!({ "id": id, "range": "24h" })).unwrap();
    assert!(day["cpu_max"].as_f64() >= Some(cpu), "{day}");

    // It is still there after a restart, and as long as the terminal is.
    drop(desktop);
    place.ok("stop");
    place.ok("start");
    let mut desktop = Desktop::connect(&place);
    assert_eq!(
        desktop.refused("usage_history", hour.clone()),
        "no such session"
    );
    desktop.ask("sessions_reopen", json!({ "ids": [id] }));
    let week = json!({ "id": id, "range": "7d" });
    let again = last(&mut desktop, week.clone()).unwrap();
    assert!(again["cpu_max"].as_f64() >= Some(cpu), "{again}");
    assert_eq!(desktop.ask("usage_clear", json!({})), Value::Null);
    assert_eq!(last(&mut desktop, week), None);
    desktop.say(json!({ "op": "close", "id": id }));
    common::until("the terminal is closed", || {
        desktop
            .say(json!({ "op": "rpc", "rid": 1, "cmd": "session_detail", "args": { "id": id } }));
        desktop.event("rpc_result").unwrap()["error"] == "no such session"
    });
}

#[test]
fn who_may_only_look_sees_what_a_session_takes() {
    let net = Net::new("usage-view", "127.0.0.1");
    net.ok("start");
    net.ok("remote on");
    let mut desktop = Desktop::connect(&net.place);
    let folder = json!({ "path": net.place.person() });
    let ws = desktop.ask("workspace_open", folder)["ws"].clone();
    let id = desktop.ask("term_open", json!({ "ws": ws }))["id"].clone();
    let mut phone = net.who_looks("&engine=1");
    let detail = phone.ask("session_detail", json!({ "id": id }));
    assert_eq!(detail["id"], id);
    let history = phone.ask("usage_history", json!({ "id": id, "range": "1h" }));
    assert_eq!(history["step"], 5);
    let no = phone.refused("usage_clear", json!({}));
    assert_eq!(no, "only on the computer itself");
    assert_eq!(
        phone.refused("usage_history", json!({ "range": "1y" })),
        "bad arguments"
    );
    assert_eq!(
        phone.ask("usage_watch", json!({ "id": id, "on": true })),
        Value::Null
    );
    let event = phone.event("usage").unwrap();
    assert_eq!(event["id"], id);
}
