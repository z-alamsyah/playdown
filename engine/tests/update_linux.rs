//! `playdown-engine update` on the real program, as on a server. GitHub and the
//! newer engine are made up.
#![cfg(all(feature = "demo", target_os = "linux"))]

mod common;

use common::{github, released, Place};
use serde_json::json;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::process::Command;

const ARCH: &str = if cfg!(target_arch = "aarch64") {
    "arm64"
} else {
    "x64"
};

/// The newer one. It writes down what it is asked for.
const NEW: &str = r#"#!/bin/sh
echo "$*" >> "$HOME/asked"
[ "$1" != --version ] || echo "playdown-engine 9.9.9 (0123456789ab)"
"#;

#[test]
fn an_engine_is_replaced_from_a_terminal() {
    let place = Place::new("update-linux");
    let person = place.person();
    let folder = person.join(".local/bin");
    let program = folder.join("playdown-engine");
    fs::create_dir_all(&folder).unwrap();
    let may = |path, mode| fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
    let real = || {
        let _ = fs::remove_file(&program);
        fs::copy(env!("CARGO_BIN_EXE_playdown-engine"), &program).unwrap();
    };
    let is_new = || {
        // Nothing else stays there.
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);
        fs::read(&program).unwrap() == NEW.as_bytes()
    };
    let asked = || fs::read_to_string(person.join("asked")).unwrap_or_default();

    let new = person.join("new");
    fs::create_dir(&new).unwrap();
    let newer = new.join("playdown-engine");
    fs::write(&newer, NEW).unwrap();
    may(&newer, 0o755);
    let packed = person.join("new.tar.gz");
    let mut pack = Command::new("tar");
    let pack = pack.arg("-czf").arg(&packed).arg("-C").arg(&new);
    assert!(pack.arg("playdown-engine").status().unwrap().success());
    let bytes = fs::read(&packed).unwrap();

    let (at, published) = github();
    let publish = |version: &str| {
        let name = format!("playdown-engine-v{version}-linux-{ARCH}.tar.gz");
        let ours = released(&format!("engine-v{version}"), &name, &bytes, &at);
        // One of Playdown itself is newer.
        let app = released("v99.0.0", "Playdown_aarch64.app.tar.gz", b"app", &at);
        *published.lock().unwrap() = (json!([app, ours]), bytes.clone());
    };
    let run = |line: &str| {
        let mut command = place.command_of(&program, line);
        let done = command.env("PLAYDOWN_ENGINE_UPDATES", &at).output();
        let done = done.unwrap();
        let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
        match done.status.success() {
            true => Ok(text(&done.stdout)),
            false => Err(text(&done.stderr)),
        }
    };
    let refused = |why: &str| {
        let no = run("update").unwrap_err();
        assert!(no.contains(why), "{no}");
        assert!(!is_new());
    };

    real();
    publish("0.0.1");
    assert!(run("update").unwrap().contains("is the newest one"));
    publish("9.9.9");
    let said = run("update --check").unwrap();
    assert!(said.contains("playdown-engine 9.9.9 is there"), "{said}");
    assert!(!is_new());

    // What is not right does not get in.
    published.lock().unwrap().1[40] ^= 1;
    refused("what came is not the update that was published");
    publish("9.9.8");
    refused("it is playdown-engine 9.9.9 (0123456789ab), not 9.9.8");
    publish("9.9.9");
    may(&folder, 0o555);
    refused("you may not replace");
    may(&folder, 0o755);
    assert!(!asked().contains("start"));

    // No engine runs: none is started.
    let said = run("update").unwrap();
    assert!(said.contains("9.9.9 is in the place of"), "{said}");
    assert!(is_new());
    assert_eq!(asked().lines().last(), Some("--version"));

    // One that runs goes on. The new one is asked to follow it.
    real();
    run("start").unwrap();
    let runs = place.pid();
    let said = run("update").unwrap();
    assert!(said.contains("The one that runs goes on"), "{said}");
    assert!(is_new());
    assert_eq!(asked().lines().last(), Some("start"));
    assert_eq!(place.pid(), runs);
}
