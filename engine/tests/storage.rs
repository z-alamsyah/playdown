//! What is open comes through the end of the engine, however it ends.

mod common;

use common::*;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::os::unix::fs::MetadataExt;
use std::path::PathBuf;
use std::time::{Duration, Instant};

fn start(place: &Place) {
    let started = place.command("start").env("SHELL", "/bin/sh").output();
    let started = started.unwrap();
    let said = String::from_utf8_lossy(&started.stderr);
    assert!(started.status.success(), "{said}");
}

fn crash(place: &Place) {
    let pid = place.pid();
    unsafe { libc::kill(pid, libc::SIGKILL) };
    assert!(gone_within(pid, Duration::from_secs(5)));
}

fn folder(place: &Place, name: &str) -> PathBuf {
    let folder = place.person().join(name);
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::canonicalize(folder).unwrap()
}

/// The list once it is as it should be.
fn sessions(desktop: &mut Desktop, good: impl Fn(&[Value]) -> bool) -> Vec<Value> {
    let end = Instant::now() + Duration::from_secs(10);
    desktop.say(json!({ "op": "sessions" }));
    loop {
        let list = desktop.event("sessions").unwrap();
        let rows = list["sessions"].as_array().unwrap();
        if good(rows) {
            return rows.clone();
        }
        assert!(Instant::now() < end, "still {list}");
    }
}

fn ids(rows: &[Value]) -> Vec<&str> {
    rows.iter().map(|row| row["id"].as_str().unwrap()).collect()
}

/// How a command went that may not work.
fn try_to(desktop: &mut Desktop, cmd: &str, args: Value) -> Result<Value, String> {
    desktop.say(json!({ "op": "rpc", "rid": cmd, "cmd": cmd, "args": args }));
    let answer = desktop.event("rpc_result").unwrap();
    match answer["ok"] == true {
        true => Ok(answer["result"].clone()),
        false => Err(answer["error"].as_str().unwrap().to_string()),
    }
}

#[test]
fn projects_are_open_again_and_sessions_are_offered() {
    let place = Place::new("offered");
    start(&place);
    let (one, two) = (folder(&place, "one"), folder(&place, "two"));
    let inside = folder(&place, "one/in side");
    let mut desktop = Desktop::open(&place);
    let nothing = json!({ "crashed": false, "sessions": [] });
    assert_eq!(desktop.ask("sessions_lost", json!({})), nothing);
    let mut open = |path: &PathBuf| desktop.ask("workspace_open", json!({ "path": path }));
    let ws = [open(&one)["ws"].clone(), open(&two)["ws"].clone()];
    let mut term = |args| {
        let id = desktop.ask("term_open", args)["id"].clone();
        id.as_str().unwrap().to_string()
    };
    let a = term(json!({ "ws": ws[0] }));
    let b = term(json!({ "ws": ws[0], "cwd": inside }));
    let c = term(json!({ "ws": ws[1] }));
    desktop.say(json!({ "op": "rename", "id": b, "name": "Build" }));
    desktop.ask("session_move", json!({ "id": b, "position": 0 }));
    let rows = sessions(&mut desktop, |rows| {
        ids(rows) == [&b, &a, &c] && rows[0]["custom"] == "Build"
    });
    assert_eq!(rows.len(), 3);
    std::thread::sleep(Duration::from_millis(300));
    crash(&place);

    start(&place);
    let mut desktop = Desktop::open(&place);
    let list = desktop.event("sessions").unwrap();
    assert_eq!(list["sessions"], json!([]), "nothing runs by itself");
    let list = desktop.event("workspaces").unwrap();
    let there: Vec<_> = list["workspaces"].as_array().unwrap().iter().collect();
    assert_eq!(
        [&there[0]["root"], &there[1]["root"]],
        [one.to_str().unwrap(), two.to_str().unwrap()]
    );
    assert_eq!([&there[0]["ws"], &there[1]["ws"]], [&ws[0], &ws[1]]);
    let row = |id: &str, name: &str, ws: &Value, cwd: &PathBuf| json!({ "id": id, "kind": "terminal", "name": name, "ws": ws, "cwd": cwd });
    let lost = desktop.ask("sessions_lost", json!({}));
    let expected = json!({ "crashed": true, "sessions": [
        row(&b, "Build", &ws[0], &inside), row(&a, "sh", &ws[0], &one), row(&c, "sh", &ws[1], &two),
    ] });
    assert_eq!(lost, expected);

    // One that is opened before anyone answered stays behind those of before.
    let new = desktop.ask("term_open", json!({ "ws": ws[0] }))["id"].clone();
    let unknown = try_to(
        &mut desktop,
        "sessions_reopen",
        json!({ "ids": [a, "gone"] }),
    );
    assert_eq!(unknown, Err("no such session".into()));
    assert_eq!(desktop.ask("sessions_lost", json!({})), expected);
    desktop.ask("sessions_reopen", json!({ "ids": [c, b] }));
    let rows = sessions(&mut desktop, |rows| rows.len() == 3);
    assert_eq!(ids(&rows), [&b, new.as_str().unwrap(), &c]);
    assert_eq!(rows[0]["custom"], "Build");
    assert_eq!(desktop.ask("sessions_lost", json!({})), nothing);
    let command = "pwd > here\r";
    desktop.say(json!({ "op": "input", "id": b, "data": b64(command) }));
    let end = Instant::now() + Duration::from_secs(10);
    let here = loop {
        match std::fs::read_to_string(inside.join("here")) {
            Ok(here) if here.ends_with('\n') => break here,
            _ => assert!(Instant::now() < end),
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    assert_eq!(here.trim_end(), inside.to_str().unwrap());

    // Stopped is not crashed, and what was not wanted does not come back.
    place.ok("stop");
    start(&place);
    let mut desktop = Desktop::open(&place);
    let lost = desktop.ask("sessions_lost", json!({}));
    assert_eq!(lost["crashed"], false);
    let rows = lost["sessions"].as_array().unwrap();
    assert_eq!(ids(rows), [&b, new.as_str().unwrap(), &c]);
    desktop.ask("workspace_close", json!({ "ws": ws[0] }));
    let lost = desktop.ask("sessions_lost", json!({}));
    assert_eq!(ids(lost["sessions"].as_array().unwrap()), [&c]);
    desktop.ask("sessions_reopen", json!({ "ids": [] }));
    place.ok("stop");
    start(&place);
    let mut desktop = Desktop::open(&place);
    assert_eq!(desktop.ask("sessions_lost", json!({})), nothing);
}

#[test]
fn killed_at_any_moment_it_knows_what_was_open() {
    let place = Place::new("killed");
    let work = folder(&place, "work");
    let mut offered: HashSet<String> = HashSet::new();
    for round in 0..8 {
        start(&place);
        let mut desktop = Desktop::open(&place);
        let lost = desktop.ask("sessions_lost", json!({}));
        assert_eq!(lost["crashed"], round > 0, "round {round}");
        let rows = lost["sessions"].as_array().unwrap();
        let found: HashSet<String> = ids(rows).into_iter().map(String::from).collect();
        assert_eq!(found, offered, "round {round}");
        assert!(!place.0.join("state.db-journal").exists());
        let names = std::fs::read_dir(&place.0).unwrap();
        let bad = |name: &str| name.contains(".bad-");
        let mut names = names.map(|f| f.unwrap().file_name().into_string().unwrap());
        assert!(!names.any(|name| bad(&name)), "it was damaged");

        let ws = desktop.ask("workspace_open", json!({ "path": work }))["ws"].clone();
        let mut open = Vec::new();
        for _ in 0..3 {
            let id = desktop.ask("term_open", json!({ "ws": ws }))["id"].clone();
            open.push(id.as_str().unwrap().to_string());
        }
        // Long enough for these to be written, and then into the middle of more.
        std::thread::sleep(Duration::from_millis(300));
        for n in 0..40 {
            let name = format!("{round} {n} {}", "x".repeat(60));
            desktop.say(json!({ "op": "rename", "id": open[n % 3], "name": name }));
            std::thread::sleep(Duration::from_millis(3 + (round * 7 + n as u64) % 9));
        }
        crash(&place);
        offered.extend(open);
    }
}

#[test]
fn a_damaged_file_is_said_and_the_engine_goes_on() {
    let place = Place::new("damaged");
    start(&place);
    place.ok("stop");
    std::fs::write(place.0.join("state.db"), "no database ".repeat(100)).unwrap();
    std::fs::write(place.0.join("settings.json"), "{ not json").unwrap();
    std::fs::write(place.0.join("devices.json"), "[").unwrap();
    start(&place);
    let mut desktop = Desktop::open(&place);
    let mut paths: Vec<String> = Vec::new();
    for _ in 0..3 {
        let trouble = desktop.event("trouble").unwrap();
        assert_eq!(trouble["kind"], "data_reset");
        paths.push(trouble["path"].as_str().unwrap().into());
    }
    paths.sort();
    assert!(paths[0].ends_with("/devices.json.unreadable"), "{paths:?}");
    assert!(paths[1].ends_with("/settings.json.unreadable"), "{paths:?}");
    assert!(paths[2].contains("/state.db.bad-"), "{paths:?}");
    let old = std::fs::read_to_string(&paths[2]).unwrap();
    assert!(old.starts_with("no database no database"));
    let work = folder(&place, "work");
    desktop.ask("workspace_open", json!({ "path": work }));
    place.ok("stop");
    start(&place);
    let mut desktop = Desktop::open(&place);
    let list = desktop.event("workspaces").unwrap();
    assert_eq!(list["workspaces"].as_array().unwrap().len(), 1);
}

#[test]
fn an_older_engine_does_not_touch_what_a_later_one_wrote() {
    let place = Place::new("newer");
    start(&place);
    place.ok("stop");
    // Bytes 60 to 63 of the file are its `user_version`.
    let file = place.0.join("state.db");
    let mut whole = std::fs::read(&file).unwrap();
    whole[60..64].copy_from_slice(&99u32.to_be_bytes());
    std::fs::write(&file, &whole).unwrap();
    let out = place.command("start").output().unwrap();
    assert!(!out.status.success());
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(said.contains("newer version of Playdown"), "{said}");
    assert_eq!(std::fs::read(&file).unwrap(), whole);
}

#[test]
fn a_folder_it_may_not_open_is_said_until_it_may() {
    use std::os::unix::fs::PermissionsExt;
    let place = Place::new("barred");
    start(&place);
    let work = folder(&place, "work");
    let mut desktop = Desktop::open(&place);
    desktop.ask("workspace_open", json!({ "path": work }));
    place.ok("stop");
    let allow = |mode| std::fs::set_permissions(&work, PermissionsExt::from_mode(mode)).unwrap();
    allow(0o000);
    start(&place);
    let mut desktop = Desktop::open(&place);
    let trouble = desktop.event("trouble").unwrap();
    allow(0o700);
    let path = work.to_str().unwrap();
    let kind = "no_access";
    assert_eq!(
        trouble,
        json!({ "ev": "trouble", "kind": kind, "path": path })
    );
    desktop
        .0
        .set_read_timeout(Some(Duration::from_secs(15)))
        .unwrap();
    let over = desktop.event("trouble").unwrap();
    assert_eq!(
        over,
        json!({ "ev": "trouble", "kind": kind, "path": path, "over": true })
    );
}

/// The folder that version 2 has is given by hand here.
#[test]
fn what_the_playdown_before_knew_is_taken_over_once() {
    let place = Place::new("before");
    let engine = place.person().join(".playdown/engine");
    let run = |line: &str| {
        let mut command = place.command(line);
        let out = command.env("PLAYDOWN_ENGINE_HOME", &engine).output();
        let out = out.unwrap();
        assert!(out.status.success(), "{line}: {out:?}");
        String::from_utf8(out.stdout).unwrap()
    };
    let write = |path: PathBuf, value: Value| {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, value.to_string()).unwrap();
        path
    };
    let read = |path: PathBuf| -> Value {
        assert_eq!(std::fs::metadata(&path).unwrap().mode() & 0o777, 0o600);
        serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
    };
    let desktops = if cfg!(target_os = "macos") {
        "Library/Application Support"
    } else {
        ".local/share"
    };
    let desktops = place.person().join(desktops).join("id.alamsyah.playdown");
    let now = std::time::UNIX_EPOCH.elapsed().unwrap().as_secs();
    let device = |id: u64, name: &str| {
        json!({
            "id": format!("{id:016x}"), "name": name, "key": "ab".repeat(32), "created": now,
            "seen": now, "kind": "app", "access": "full", "platform": "iOS 12.5", "via": "tailscale",
        })
    };
    let devices = json!({ "v": 1, "devices": [device(1, "My iPad"), device(2, "My phone")] });
    let theirs = place.person().join(".playdown");
    let olds = [
        write(
            desktops.join("settings.json"),
            json!({ "agentCommand": "claude --verbose", "remoteAccess": true, "theme": "dark" }),
        ),
        write(theirs.join("remote-devices.json"), devices.clone()),
        write(theirs.join("web-bookmarks.json"), json!([])),
    ];
    // Damaged: said, and nothing else is the worse for it.
    std::fs::write(theirs.join("skills.json"), "{").unwrap();
    let before = olds.each_ref().map(|path| std::fs::read(path).unwrap());

    run("start --hold");
    let list = run("devices");
    assert!(
        list.contains("My iPad") && list.contains("My phone"),
        "{list}"
    );
    assert_eq!(
        read(engine.join("settings.json")),
        json!({ "agentCommand": "claude --verbose", "remoteAccess": true })
    );
    assert_eq!(read(engine.join("devices.json")), devices);
    assert_eq!(read(engine.join("web-bookmarks.json")), json!([]));
    let log = run("logs");
    assert!(log.contains("devices, bookmarks, settings"), "{log}");
    assert!(log.contains("skills.json left out: it is damaged"), "{log}");

    // What the person does from here on counts.
    run(&format!("devices revoke {:016x}", 1));
    run("stop");
    std::fs::remove_file(engine.join("settings.json")).unwrap();
    run("start --hold");
    let list = run("devices");
    assert!(
        !list.contains("My iPad") && list.contains("My phone"),
        "{list}"
    );
    assert!(!engine.join("settings.json").exists());
    run("stop");
    let after = olds.each_ref().map(|path| std::fs::read(path).unwrap());
    assert_eq!(before, after, "its own files are as they were");

    // One beside it begins with nothing.
    place.ok("start --hold");
    assert!(!place.ok("devices").contains("My phone"));
    assert!(!place.0.join("devices.json").exists());
}
