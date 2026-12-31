//! A newer Playdown on the real program. GitHub, `open` and both apps are made
//! up, but the engine is really in one of them.
#![cfg(all(feature = "demo", target_os = "macos"))]

mod common;

use common::{alive, until, Desktop, Place};
use serde_json::{json, Value};
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Names the folder of the engine that [`desktop_asks_for_a_restart`] is for.
const ASKS: &str = "PLAYDOWN_TEST_ASKS";

fn does(command: &mut Command) {
    let done = command.output().unwrap();
    assert!(done.status.success(), "{command:?}: {done:?}");
}

/// Playdown.app in this folder, with the engine that is tested.
fn app(folder: &Path, version: &str) -> PathBuf {
    let app = folder.join("Playdown.app");
    let programs = app.join("Contents/MacOS");
    fs::create_dir_all(&programs).unwrap();
    let engine = programs.join("playdown-engine");
    fs::copy(env!("CARGO_BIN_EXE_playdown-engine"), engine).unwrap();
    let about = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
<key>CFBundleExecutable</key><string>playdown-engine</string>
<key>CFBundleIdentifier</key><string>app.playdown.test</string>
<key>CFBundleShortVersionString</key><string>{version}</string>
</dict></plist>
"#
    );
    fs::write(app.join("Contents/Info.plist"), about).unwrap();
    app
}

fn sign(app: &Path) {
    does(
        Command::new("/usr/bin/codesign")
            .args(["--force", "--sign", "-"])
            .arg(app),
    );
}

/// The app packed, and its release as GitHub has it.
fn release(app: &Path, version: &str, at: &str) -> (Value, Vec<u8>) {
    let packed = app.with_extension("tar");
    let mut pack = Command::new("/usr/bin/tar");
    let pack = pack.arg("-cf").arg(&packed);
    does(
        pack.arg("-C")
            .arg(app.parent().unwrap())
            .arg("Playdown.app"),
    );
    let bytes = fs::read(&packed).unwrap();
    let sum = ring::digest::digest(&ring::digest::SHA256, &bytes);
    let sum: String = sum.as_ref().iter().map(|b| format!("{b:02x}")).collect();
    let arch = if cfg!(target_arch = "aarch64") {
        "aarch64"
    } else {
        "x64"
    };
    let file = json!({
        "name": format!("Playdown_{arch}.app.tar.gz"), "size": bytes.len(),
        "digest": format!("sha256:{sum}"), "browser_download_url": format!("{at}/file"),
    });
    (
        json!({ "tag_name": format!("v{version}"), "assets": [file] }),
        bytes,
    )
}

type Published = Arc<Mutex<(Value, Vec<u8>)>>;

/// Answers with what is published now.
fn github() -> (String, Published) {
    let published = Published::default();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let at = format!("http://{}", listener.local_addr().unwrap());
    let all = published.clone();
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let mut lines = BufReader::new(&stream).lines().map_while(Result::ok);
            let asked = lines.next().unwrap_or_default();
            while lines.next().is_some_and(|line| !line.is_empty()) {}
            let all = all.lock().unwrap();
            let body = match asked.contains("/file ") {
                true => all.1.clone(),
                false => all.0.to_string().into_bytes(),
            };
            let head = "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length:";
            let _ = write!(stream, "{head} {}\r\n\r\n", body.len());
            let _ = stream.write_all(&body);
        }
    });
    (at, published)
}

fn has(app: &Path, version: &str) -> bool {
    let about = fs::read_to_string(app.join("Contents/Info.plist")).unwrap();
    about.contains(&format!("<string>{version}</string>"))
}

#[test]
fn an_app_replaces_itself_and_opens_again() {
    let place = Place::new("update");
    let person = place.person().canonicalize().unwrap();
    let old = app(&person.join("Applications"), "1.0.0");
    let engine = old.join("Contents/MacOS/playdown-engine");
    let beside = person.join("Applications/.Playdown.app.update");
    let (at, published) = github();
    let opens = person.join("opens");
    let tells = "#!/bin/sh\necho \"$*\" > \"$0.with\"\n";
    fs::write(&opens, tells).unwrap();
    fs::set_permissions(&opens, fs::Permissions::from_mode(0o755)).unwrap();
    let run = |program: &Path, line: &str| {
        let mut command = place.command_of(program, line);
        command.env("PLAYDOWN_ENGINE_UPDATES", &at);
        let done = command.env("PLAYDOWN_ENGINE_OPEN", &opens).output();
        let done = done.unwrap();
        assert!(done.status.success(), "{done:?}");
        String::from_utf8(done.stdout).unwrap()
    };
    run(&engine, "start");
    let mut desktop = Desktop::connect(&place);
    desktop.wait(60);

    // What is not right does not get in, and leaves nothing.
    let new = app(&person.join("new"), "9.9.9");
    let wrong = |desktop: &mut Desktop, why: &str| {
        let no = desktop.refused("app_update_install", json!({}));
        assert!(no.contains(why), "{no}");
        assert!(has(&old, "1.0.0") && !beside.exists());
    };
    let publish = |version: &str| *published.lock().unwrap() = release(&new, version, &at);
    publish("9.9.9");
    let found = json!({ "latest": "9.9.9", "newer": true, "way": "install" });
    assert_eq!(desktop.ask("app_update_check", json!({})), found);
    published.lock().unwrap().1[1000] ^= 1;
    wrong(
        &mut desktop,
        "what came is not the update that was published",
    );
    sign(&new);
    let about = new.join("Contents/Info.plist");
    let signed = fs::read_to_string(&about).unwrap();
    fs::write(&about, signed.replace("app.playdown", "app.another")).unwrap();
    publish("9.9.9");
    wrong(&mut desktop, "it is not signed as this Playdown is");
    fs::write(&about, signed).unwrap();
    publish("9.9.8");
    wrong(&mut desktop, "it is Playdown 9.9.9, not 9.9.8");

    publish("9.9.9");
    let hello = place.get("/info").1;
    assert_eq!(desktop.ask("app_update_install", json!({})), "9.9.9");
    assert!(has(&old, "9.9.9") && has(&beside.join("Playdown.app"), "1.0.0"));
    // This one goes on. Nothing is newer than what waits for a restart.
    assert_eq!(place.get("/info").1, hello);
    let found = json!({ "latest": "9.9.9", "newer": false, "way": "install" });
    assert_eq!(desktop.ask("app_update_check", json!({})), found);
    assert_eq!(desktop.ask("app_update_install", json!({})), "9.9.9");

    // The app opens after both: this engine, and the Desktop that asked for it.
    drop(desktop);
    let before = place.pid();
    let mut asks = Command::new(std::env::current_exe().unwrap());
    let asks = asks.args(["--exact", "desktop_asks_for_a_restart"]);
    does(asks.env(ASKS, &place.0));
    assert!(!alive(before));
    let with = opens.with_extension("with");
    until("the app to be opened", || {
        fs::read_to_string(&with).is_ok_and(|with| with == format!("-n {}\n", old.display()))
    });

    // The new engine clears the old one away.
    run(&engine, "start");
    until("the old app to go", || !beside.exists());
    // And makes way for one that is newer still, unless someone uses it.
    let first = place.pid();
    let mut desktop = Desktop::open(&place);
    desktop.ask("engine_hold", json!({}));
    assert!(place.ok("start").contains("already running"));
    drop(desktop);
    let mut desktop = Desktop::open(&place);
    let folder = desktop.ask("workspace_open", json!({ "path": person }));
    let term = desktop.ask("term_open", json!({ "ws": folder["ws"] }));
    assert!(place.ok("start").contains("already running"));
    desktop.say(json!({ "op": "close", "id": term["id"] }));
    until("nobody to use it", || {
        place.pid() != first || {
            place.ok("start");
            false
        }
    });
    assert!(!alive(first));
    let said = run(&engine, "start --hold");
    assert!(said.contains("made way"), "{said}");
    assert_eq!(place.status()["mode"], "engine");

    // Where it may not be replaced, the version is still the app's.
    drop(desktop);
    place.ok("stop");
    let may = |mode| fs::set_permissions(old.parent().unwrap(), fs::Permissions::from_mode(mode));
    may(0o555).unwrap();
    run(&engine, "start");
    let found = json!({ "latest": "9.9.9", "newer": false, "way": "page" });
    assert_eq!(
        Desktop::open(&place).ask("app_update_check", json!({})),
        found
    );
    may(0o755).unwrap();
}

/// Not a test of its own: what Playdown Desktop does for the one above, in a
/// process that can end.
#[test]
fn desktop_asks_for_a_restart() {
    let Some(home) = std::env::var_os(ASKS) else {
        return;
    };
    let home = PathBuf::from(home);
    let place = std::mem::ManuallyDrop::new(Place(home));
    let mut desktop = Desktop::open(&place);
    let engine = place.pid();
    let stops = desktop.ask("app_update_restart", json!({}));
    assert_eq!(stops, json!({ "stops": true }));
    until("the engine to end", || !alive(engine));
    std::thread::sleep(Duration::from_millis(600));
    assert!(!place.person().join("opens.with").exists());
}
