//! What the computer and the agents on it have used, on the real program. The
//! agents, and the Node.js that runs quota-axi, are made up.
#![cfg(feature = "demo")]

mod common;

use common::{b64, gone_within, until, Desktop, Net, Place};
use serde_json::{json, Value};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Says who is logged in: what is in the file `login` of the person.
const CLAUDE: &str = r#"#!/bin/sh
[ "$*" = "auth status --json" ] && cat "$HOME/login"
"#;

fn program(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

/// Only the shell of the person knows the folder that it is in.
fn with_claude(place: &Place) {
    program(&place.person().join("node/bin/claude"), CLAUDE);
    let said = "export PATH=\"$HOME/node/bin:$PATH\"\n";
    fs::write(place.person().join(".profile"), said).unwrap();
    logged_in(place, false);
}

fn start(place: &Place) {
    let started = place.command("start").env("SHELL", "/bin/sh").output();
    assert!(started.unwrap().status.success());
}

fn logged_in(place: &Place, yes: bool) {
    let said = json!({ "loggedIn": yes, "email": "me@example.com", "subscriptionType": "max" });
    fs::write(place.person().join("login"), said.to_string()).unwrap();
}

#[test]
fn a_computer_says_how_busy_it_is_and_ends_what_it_is_told_to() {
    let place = Place::new("meters");
    place.ok("start");
    let mut desktop = Desktop::connect(&place);
    let now = desktop.ask("sys_sample", json!({}));
    assert!(now["cpu_busy"].is_null() && now["mem_used"].as_u64() > Some(0));
    let top = desktop.ask("top_processes", json!({ "by": "mem", "limit": 3 }));
    assert_eq!(top["supported"], true);
    let rows = top["rows"].as_array().unwrap();
    assert!((1..=3).contains(&rows.len()), "{rows:?}");
    assert!(rows
        .windows(2)
        .all(|two| two[0]["mem"].as_u64() >= two[1]["mem"].as_u64()));
    assert!(rows.iter().all(|row| row["cpu"].is_number()));
    let now = desktop.ask("sys_sample", json!({}));
    assert!((0.0..=1.0).contains(&now["cpu_busy"].as_f64().unwrap()));

    let mut child = Command::new("sleep").arg("60").spawn().unwrap();
    let began = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    // Only with the moment that it began, which is one of these.
    let mut ends = |started: u64| {
        let args = json!({ "pid": child.id(), "started": started });
        desktop.say(json!({ "op": "rpc", "rid": 1, "cmd": "kill_process", "args": args }));
        let answer = desktop.event("rpc_result").unwrap();
        if answer["ok"] == false {
            assert_eq!(answer["error"], "the process has already ended");
        }
        answer["ok"] == true
    };
    let around = began.as_secs() - 2..=began.as_secs() + 2;
    assert!(around.into_iter().any(&mut ends));
    assert!(!child.wait().unwrap().success());
    let own = json!({ "pid": place.pid(), "started": 1 });
    let no = desktop.refused("kill_process", own);
    assert_eq!(no, "that process cannot be ended from here");
}

#[test]
fn claude_code_says_who_it_is_and_what_is_left_of_its_plan() {
    let place = Place::new("meters-claude");
    with_claude(&place);
    let settings = place.person().join(".claude/settings.json");
    fs::create_dir(settings.parent().unwrap()).unwrap();
    fs::write(&settings, "{\n  \"model\": \"x\"\n}\n").unwrap();
    start(&place);
    let mut desktop = Desktop::connect(&place);
    let row = |login: bool, connected: bool| {
        json!([{
            "id": "claude",
            "name": "Claude Code",
            "installed": true,
            "logged_in": login,
            "account": login.then_some("me@example.com"),
            "plan": login.then_some("max"),
            "login_cmd": "claude auth login",
            "limits": "bridge",
            "connected": connected,
        }])
    };
    assert_eq!(desktop.ask("agent_providers", json!({})), row(false, false));
    let no = desktop.refused("claude_meter_connect", json!({ "on": true }));
    assert_eq!(no, "Claude Code is not logged in: log in first");
    logged_in(&place, true);
    let connected = desktop.ask("claude_meter_connect", json!({ "on": true }));
    assert_eq!(connected, row(true, true));

    // As Claude Code does it after a reply, in a terminal of the engine.
    let line: Value = serde_json::from_slice(&fs::read(&settings).unwrap()).unwrap();
    let line = line["statusLine"]["command"].as_str().unwrap().to_string();
    let ws = desktop.ask("workspace_open", json!({ "path": place.person() }));
    let term = desktop.ask("term_open", json!({ "ws": ws["ws"] }));
    let said = place.person().join("said");
    let limit = json!({ "rate_limits": { "five_hour": { "used_percentage": 12.34 } } });
    fs::write(&said, limit.to_string()).unwrap();
    let types = format!("{line} < {}\r", said.display());
    desktop.say(json!({ "op": "input", "id": term["id"], "data": b64(&types) }));
    let mut rows = json!([]);
    until("what the status line says", || {
        rows = desktop.ask("agent_meters", json!({ "ids": [term["id"], "../x"] }));
        rows[0].is_object()
    });
    assert_eq!(rows[0]["five_hour"]["used_percentage"], 12.34);
    let limits = desktop.ask("limits", json!({}));
    assert_eq!(limits["claude"]["src"], "status_line");
    assert_eq!(limits["claude"]["five_hour"]["used_percentage"], 12.3);
    desktop.say(json!({ "op": "close", "id": term["id"] }));
    until("the terminal to be forgotten", || {
        desktop.ask("agent_meters", json!({ "ids": [term["id"]] })) == json!([])
    });
    desktop.ask("claude_meter_connect", json!({ "on": false }));
    assert_eq!(
        fs::read_to_string(&settings).unwrap(),
        "{\n  \"model\": \"x\"\n}\n"
    );

    // Its login is in a terminal, where the person sees it.
    let login = desktop.ask(
        "agent_login",
        json!({ "provider": "claude", "ws": ws["ws"] }),
    );
    assert_eq!(login, json!({ "cmd": "claude auth login", "ws": ws["ws"] }));
    let id = loop {
        let list = desktop.event("sessions").unwrap();
        if let Some(row) = list["sessions"].as_array().unwrap().last() {
            break row["id"].clone();
        }
    };
    desktop.say(json!({ "op": "attach", "id": id }));
    let mut seen = String::new();
    while !seen.contains("claude auth login") {
        let event = desktop.next().unwrap();
        if event["id"] == id && event["data"].is_string() {
            seen += &common::unb64(event["data"].as_str().unwrap());
        }
    }
    let no = desktop.refused("agent_login", json!({ "provider": "x; rm" }));
    assert_eq!(no, "unknown provider: x; rm");
}

#[test]
fn who_may_only_look_sees_the_sessions_of_the_open_folders() {
    let net = Net::new("meters-view", "127.0.0.1");
    let person = net.place.person().canonicalize().unwrap();
    let reply = json!({
        "type": "assistant",
        "message": { "id": "a", "model": "claude-x", "usage": { "output_tokens": 7 } },
    });
    let folders = ["open", "other"].map(|name| person.join(name));
    for folder in &folders {
        fs::create_dir(folder).unwrap();
        let name = folder
            .to_str()
            .unwrap()
            .replace(|c: char| !c.is_ascii_alphanumeric(), "-");
        let sessions = person.join(".claude/projects").join(name);
        fs::create_dir_all(&sessions).unwrap();
        fs::write(sessions.join("s.jsonl"), format!("{reply}\n")).unwrap();
    }
    net.ok("start");
    net.ok("remote on");
    let mut phone = net.who_looks("");
    let mut desktop = Desktop::connect(&net.place);
    desktop.ask("workspace_open", json!({ "path": folders[0] }));
    let all = desktop.ask("agent_usage", json!({ "cwds": folders }));
    assert_eq!(all.as_array().unwrap().len(), 2);
    let seen = phone.ask("agent_usage", json!({ "cwds": folders }));
    assert_eq!(seen.as_array().unwrap().len(), 1);
    assert_eq!(
        (&seen[0]["cwd"], &seen[0]["output"]),
        (&json!(folders[0]), &json!(7))
    );
    assert!(phone.ask("limits", json!({})).is_object());
    let no = "this device is view-only";
    assert_eq!(phone.refused("agent_login", json!({})), no);
    assert_eq!(phone.refused("kill_process", json!({})), no);
    // The app of today does not know these, and is not given them.
    let no = "not available remotely";
    assert_eq!(phone.refused("quota_status", json!({})), no);
}

#[test]
fn quota_axi_is_there_once_it_is_wanted_and_ends_with_the_engine() {
    let place = Place::new("meters-quota");
    let node = place.person().join(".volta/bin/node");
    program(&node, include_str!("node.sh"));
    let npm = place
        .person()
        .join(".volta/lib/node_modules/npm/bin/npm-cli.js");
    program(&npm, "");
    place.ok("start");
    let mut desktop = Desktop::connect(&place);
    let status = desktop.ask("quota_status", json!({}));
    assert_eq!(
        (&status["installed"], &status["node"]),
        (&Value::Null, &json!("99.0.1"))
    );
    assert_eq!(
        status["providers"][0],
        json!({ "id": "claude", "name": "Claude Code" })
    );
    let no = desktop.refused("quota_read", json!({}));
    assert_eq!(no, "quota-axi is not installed");
    let chosen = json!({ "key": "meterProviders", "value": ["claude", "openrouter"] });
    desktop.ask("settings_set", chosen);
    assert_eq!(desktop.ask("limits", json!({})), json!({ "claude": null }));
    assert_eq!(desktop.ask("quota_install", json!({})), "0.1.74");
    let rows = desktop.ask("quota_read", json!({}));
    assert_eq!(rows[0]["account"], "me@example.com");
    let limits = desktop.ask("limits", json!({}));
    assert_eq!(limits["claude"]["src"], "quota");
    assert_eq!(limits["claude"]["five_hour"]["used_percentage"], 40.0);
    assert_eq!(
        desktop.refused("quota_setup_stop", json!({ "job": "coffee" })),
        "bad arguments"
    );

    let folder = desktop.ask(
        "agent_folder_add",
        json!({ "provider": "claude", "input": "work" }),
    );
    assert_eq!(folder, json!(place.person().join(".claude-work")));

    // It is still at it when the engine is stopped.
    let slow = node.with_file_name("slow");
    fs::write(&slow, "").unwrap();
    desktop.say(json!({ "op": "rpc", "rid": 1, "cmd": "quota_install", "args": {} }));
    let mut pid = 0;
    until("npm to run", || {
        let text = fs::read_to_string(&slow).unwrap();
        pid = text.trim().parse().unwrap_or(0);
        pid > 0
    });
    place.ok("stop");
    assert!(gone_within(pid, Duration::from_secs(5)));
    let tools = place.person().join(".playdown/tools");
    assert!(tools.join("quota-axi").exists());
    assert!(!tools.join("quota-axi.part").exists());
}
