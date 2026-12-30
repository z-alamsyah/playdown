//! The engine as people and Playdown Desktop run it: the real program, in
//! temporary folders. Nothing here goes near ~/.playdown*.

use std::io::{Read, Write};
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::time::{Duration, Instant};

/// An engine folder of the test's own. The engine in it is stopped, and the
/// folder removed, when the test ends, also when it fails.
struct Place(PathBuf);

impl Place {
    fn new(name: &str) -> Place {
        let dir = std::env::temp_dir().join(format!("pde-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let place = Place(dir);
        let _ = std::fs::remove_dir_all(place.person());
        std::fs::create_dir(place.person()).unwrap();
        place
    }

    /// The home folder of whoever uses it.
    fn person(&self) -> PathBuf {
        self.0.with_extension("person")
    }

    fn command(&self, line: &str) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_playdown-engine"));
        command
            .args(line.split_whitespace())
            .env("HOME", self.person())
            .env("PLAYDOWN_ENGINE_HOME", &self.0);
        command
    }

    fn run(&self, line: &str) -> Output {
        self.command(line).output().unwrap()
    }

    /// It worked: what it said.
    fn ok(&self, line: &str) -> String {
        let out = self.run(line);
        let (said, complained) = (
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr),
        );
        assert!(out.status.success(), "{line}: {said}{complained}");
        said.into_owned()
    }

    fn status(&self) -> serde_json::Value {
        serde_json::from_str(&self.ok("status --json")).unwrap()
    }

    fn pid(&self) -> i32 {
        self.status()["pid"].as_i64().expect("an engine that runs") as i32
    }

    /// The body of a GET on the engine's socket.
    fn get(&self, path: &str) -> (String, String) {
        let mut stream = UnixStream::connect(self.0.join("engine.sock")).unwrap();
        write!(
            stream,
            "GET {path} HTTP/1.1\r\nHost: whatever\r\nConnection: close\r\n\r\n"
        )
        .unwrap();
        let mut all = String::new();
        stream.read_to_string(&mut all).unwrap();
        let (head, body) = all.split_once("\r\n\r\n").unwrap();
        (head.lines().next().unwrap().to_string(), body.to_string())
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = self.run("stop");
        let _ = std::fs::remove_dir_all(&self.0);
        let _ = std::fs::remove_dir_all(self.person());
    }
}

fn alive(pid: i32) -> bool {
    unsafe { libc::kill(pid, 0) == 0 }
}

fn gone_within(pid: i32, limit: Duration) -> bool {
    let end = Instant::now() + limit;
    while alive(pid) {
        if Instant::now() > end {
            return false;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    true
}

#[test]
fn nothing_runs_until_it_is_started() {
    let place = Place::new("off");
    let status = place.status();
    assert_eq!(status["running"], false);
    assert!(status["pid"].is_null() && status["mode"].is_null() && status["version"].is_null());
    assert_eq!(
        status["sock"],
        place.0.join("engine.sock").to_str().unwrap()
    );
    assert!(place.ok("status").contains("not running"));
    assert!(place.ok("stop").contains("not running"));
    assert_eq!(place.ok("logs"), "");
    assert!(!place.0.exists(), "only asking made the folder");
}

/// `output()` returns when the started engine holds none of our pipes any
/// more, so this also shows that it lets go of whoever starts it.
#[test]
fn it_starts_once_and_stops_without_a_trace() {
    let place = Place::new("once");
    assert!(place.ok("start").contains("started"));
    let status = place.status();
    assert_eq!(
        (&status["running"], &status["mode"]),
        (&true.into(), &"engine".into())
    );
    assert_eq!(status["version"], env!("CARGO_PKG_VERSION"));
    let pid = place.pid();
    assert!(alive(pid));
    // Not a part of the terminal, or the program, that started it.
    assert_ne!(unsafe { libc::getsid(pid) }, unsafe { libc::getsid(0) });

    assert!(place.ok("start").contains("already running"));
    assert_eq!(place.pid(), pid, "a second start is no second engine");

    let private = |name: &str| std::fs::metadata(place.0.join(name)).unwrap().mode() & 0o777;
    assert_eq!((private(""), private("engine.sock")), (0o700, 0o600));
    assert_eq!(
        (private("engine.lock"), private("engine.log")),
        (0o600, 0o600)
    );

    assert!(place.ok("stop").contains("stopped"));
    assert!(gone_within(pid, Duration::from_secs(1)));
    assert_eq!(place.status()["running"], false);
    assert!(!place.0.join("engine.sock").exists());
    let log = place.ok("logs");
    assert!(
        log.contains("started, engine mode") && log.contains("[engine] stopped"),
        "{log}"
    );
    assert_eq!(place.ok("logs --lines 1").lines().count(), 1);
}

#[test]
fn many_starts_at_once_make_one_engine() {
    let place = Place::new("many");
    let starts: Vec<_> = (0..6)
        .map(|_| {
            place
                .command("start")
                .stdout(std::process::Stdio::piped())
                .spawn()
                .unwrap()
        })
        .collect();
    let mut pids = Vec::new();
    for start in starts {
        let out = start.wait_with_output().unwrap();
        let said = String::from_utf8_lossy(&out.stdout).into_owned();
        assert!(out.status.success(), "{said}");
        pids.push(
            said.split("(pid ")
                .nth(1)
                .unwrap()
                .split(',')
                .next()
                .unwrap()
                .to_string(),
        );
    }
    pids.dedup();
    assert_eq!(pids, [place.pid().to_string()]);
}

/// Asked for by a person, for the next start and the next login.
#[test]
fn engine_mode_can_be_set_from_a_terminal() {
    let place = Place::new("mode");
    let said = |keep, login| format!("Engine mode: {keep}\nStart at login: {login}\n");
    assert_eq!(place.ok("mode"), said("off", "off"));
    assert!(!place.0.exists(), "only asking made the folder");
    assert_eq!(place.ok("mode on"), said("on", "off"));
    place.ok("start --hold");
    assert_eq!(place.status()["mode"], "engine");
    let mut desktop = Desktop::connect(&place);
    assert_eq!(place.ok("mode off"), said("off", "off"));
    // Those who are connected are told.
    let told = desktop.event("settings").unwrap();
    assert_eq!(
        (&told["key"], &told["value"]),
        (&"keep".into(), &false.into())
    );
    assert_eq!(place.status()["mode"], "default");
}

/// macOS starts the engine, and keeps nothing of it afterwards.
#[cfg(target_os = "macos")]
mod launchd {
    use super::*;

    fn launchctl(args: &[&str]) -> Option<String> {
        let done = Command::new("/bin/launchctl").args(args).output().unwrap();
        done.status
            .success()
            .then(|| String::from_utf8_lossy(&done.stdout).into_owned())
    }

    fn label(place: &Place) -> String {
        let plist = std::fs::read_to_string(place.0.join("launchd.plist")).unwrap();
        let rest = plist.split_once("<key>Label</key><string>").unwrap().1;
        rest.split_once('<').unwrap().0.to_string()
    }

    #[test]
    fn it_runs_the_engine_and_forgets_it_when_it_ends() {
        let place = Place::new("launchd");
        place.ok("start");
        let (label, pid) = (label(&place), place.pid());
        let known = launchctl(&["list", &label]).expect("a job of launchd");
        assert!(known.contains(&format!("\"PID\" = {pid};")), "{known}");
        place.ok("stop");
        assert_eq!(launchctl(&["list", &label]), None);

        // After a crash the job is still there. `stop` tidies up, and so does
        // the next `start`.
        for next in ["stop", "start"] {
            place.ok("start");
            let pid = place.pid();
            unsafe { libc::kill(pid, libc::SIGKILL) };
            assert!(gone_within(pid, Duration::from_secs(5)));
            place.ok(next);
        }
        place.ok("stop");
        assert_eq!(launchctl(&["list", &label]), None);
        assert!(!place.0.join("start.out").exists());
    }

    #[test]
    fn start_at_login_is_a_file_of_the_system() {
        let place = Place::new("login");
        let agents = place.person().join("Library/LaunchAgents");
        let files = || std::fs::read_dir(&agents).map_or(0, |dir| dir.count());
        assert!(place.ok("mode on --login").ends_with("login: on\n"));
        assert_eq!(files(), 1);
        place.ok("start");
        let mut desktop = Desktop::connect(&place);
        let login = |desktop: &mut Desktop| {
            desktop.ask("settings_get", serde_json::json!({}))["login"].clone()
        };
        assert_eq!(login(&mut desktop), true);
        desktop.ask("engine_mode", serde_json::json!({ "login": false }));
        assert_eq!((files(), login(&mut desktop)), (0, false.into()));
        desktop.ask("engine_mode", serde_json::json!({ "login": true }));
        assert_eq!(files(), 1);

        // Taken away in the system: that counts, not what the engine remembers.
        place.ok("stop");
        std::fs::remove_dir_all(&agents).unwrap();
        assert!(place.ok("mode").ends_with("login: off\n"));
        place.ok("start");
        assert_eq!(login(&mut Desktop::connect(&place)), false);
    }
}

#[test]
fn after_a_crash_it_starts_again() {
    let place = Place::new("crash");
    place.ok("start");
    let pid = place.pid();
    unsafe { libc::kill(pid, libc::SIGKILL) };
    assert!(gone_within(pid, Duration::from_secs(5)));
    // The socket and the lock file are still there, and mislead nobody.
    assert!(place.0.join("engine.sock").exists());
    assert_eq!(place.status()["running"], false);
    assert!(place.ok("stop").contains("not running"));
    assert!(place.ok("start").contains("started"));
    assert_ne!(place.pid(), pid);
    assert!(place.get("/info").0.contains("200"));
}

/// Without its folder nobody could find it to stop it, so it stops by itself,
/// and leaves the engine that runs in a new folder of that name alone.
#[test]
fn an_engine_whose_folder_is_removed_ends() {
    let place = Place::new("removed");
    place.ok("start");
    let first = place.pid();
    std::fs::remove_dir_all(&place.0).unwrap();
    assert_eq!(place.status()["running"], false);
    place.ok("start");
    let second = place.pid();
    assert_ne!(second, first);
    assert!(gone_within(first, Duration::from_secs(15)));
    assert_eq!(place.pid(), second);
    assert!(
        place.get("/info").0.contains("200"),
        "the first one took the socket of the second along"
    );
}

#[test]
fn it_answers_on_its_socket_and_only_what_belongs_there() {
    let place = Place::new("socket");
    place.ok("start");
    let (status, body) = place.get("/info");
    let info: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert!(status.contains("200"));
    assert_eq!(
        (&info["proto"], &info["pairing"]),
        (&12.into(), &false.into())
    );
    assert_eq!(info["version"], env!("CARGO_PKG_VERSION"));
    // The browser page and the ways in for devices are not on this socket.
    for path in [
        "/",
        "/pair",
        "/file?path=/etc/hosts",
        "/files",
        "/tunnel?to=localhost:22",
        "/web",
        "/api/session",
    ] {
        assert!(place.get(path).0.contains("404"), "{path}");
    }
}

#[test]
fn a_folder_open_to_others_is_closed_and_a_bad_one_refused() {
    let place = Place::new("folder");
    std::fs::create_dir(&place.0).unwrap();
    std::fs::set_permissions(&place.0, std::fs::Permissions::from_mode(0o755)).unwrap();
    place.ok("start");
    assert_eq!(std::fs::metadata(&place.0).unwrap().mode() & 0o777, 0o700);

    let start_in = |dir: &str| {
        place
            .command("start")
            .env("PLAYDOWN_ENGINE_HOME", dir)
            .output()
            .unwrap()
    };
    for (dir, why) in [
        ("some/dir", "full path"),
        ("/", "engine's own"),
        (&format!("/tmp/{}", "x".repeat(120)), "too long"),
    ] {
        let out = start_in(dir);
        assert_eq!(out.status.code(), Some(1), "{dir}");
        assert!(
            String::from_utf8_lossy(&out.stderr).contains(why),
            "{dir}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
}

/// `start` says why, instead of only that it failed.
#[test]
fn a_start_that_fails_says_why() {
    let place = Place::new("why");
    std::fs::create_dir(&place.0).unwrap();
    std::fs::create_dir(place.0.join("engine.sock")).unwrap();
    let out = place.run("start");
    assert_eq!(out.status.code(), Some(1));
    let why = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(
        why.contains("cannot open") && why.contains("engine.sock"),
        "{why}"
    );
    assert_eq!(place.status()["running"], false);
}

#[test]
fn a_word_it_does_not_know_is_an_error() {
    let place = Place::new("words");
    for line in ["begin", "start --held", "logs --lines x"] {
        assert_eq!(place.run(line).status.code(), Some(2), "{line}");
    }
    assert!(place.ok("--version").starts_with("playdown-engine "));
    assert!(place.ok("--help").contains("USAGE"));
}

/// Playdown Desktop on the engine's socket: a WebSocket by hand, so no package
/// is needed for it. Dropping it is a Desktop that crashed.
struct Desktop(UnixStream);

impl Desktop {
    fn connect(place: &Place) -> Desktop {
        let mut desktop = Desktop(Desktop::stream(place));
        let hello = desktop.event("hello").unwrap();
        assert_eq!(
            hello["engine"]["caps"],
            serde_json::json!(["engine", "hold", "settings"])
        );
        desktop
    }

    #[cfg(feature = "demo")]
    fn open(place: &Place) -> Desktop {
        let mut desktop = Desktop(Desktop::stream(place));
        desktop.event("hello").unwrap();
        desktop
    }

    fn stream(place: &Place) -> UnixStream {
        let mut stream = UnixStream::connect(place.0.join("engine.sock")).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(10)))
            .unwrap();
        write!(
            stream,
            "GET /ws?engine=1 HTTP/1.1\r\nHost: localhost\r\nConnection: Upgrade\r\n\
             Upgrade: websocket\r\nSec-WebSocket-Version: 13\r\n\
             Sec-WebSocket-Key: AAAAAAAAAAAAAAAAAAAAAA==\r\n\r\n"
        )
        .unwrap();
        let mut head = Vec::new();
        while !head.ends_with(b"\r\n\r\n") {
            let mut byte = [0];
            stream.read_exact(&mut byte).unwrap();
            head.push(byte[0]);
        }
        assert!(head.starts_with(b"HTTP/1.1 101"));
        stream
    }

    /// The next message; `None` when the connection was closed.
    fn next(&mut self) -> Option<serde_json::Value> {
        loop {
            let mut head = [0; 2];
            self.0.read_exact(&mut head).ok()?;
            let size = match head[1] {
                126 => {
                    let mut size = [0; 2];
                    self.0.read_exact(&mut size).ok()?;
                    u16::from_be_bytes(size) as usize
                }
                127 => {
                    let mut size = [0; 8];
                    self.0.read_exact(&mut size).ok()?;
                    u64::from_be_bytes(size) as usize
                }
                size => size as usize,
            };
            let mut data = vec![0; size];
            self.0.read_exact(&mut data).ok()?;
            match head[0] & 0x0f {
                1 => return serde_json::from_slice(&data).ok(),
                8 => return None,
                _ => {}
            }
        }
    }

    fn event(&mut self, ev: &str) -> Option<serde_json::Value> {
        loop {
            let next = self.next()?;
            if next["ev"] == ev {
                return Some(next);
            }
        }
    }

    /// A command, and what it came to.
    fn ask(&mut self, cmd: &str, args: serde_json::Value) -> serde_json::Value {
        self.say(serde_json::json!({ "op": "rpc", "rid": cmd, "cmd": cmd, "args": args }));
        let answer = self.event("rpc_result").expect("an answer");
        assert_eq!((&answer["rid"], &answer["ok"]), (&cmd.into(), &true.into()));
        answer["result"].clone()
    }

    fn say(&mut self, what: serde_json::Value) {
        let text = what.to_string().into_bytes();
        assert!(text.len() < 126, "too long for this small client");
        // A mask of zeros leaves the text as it is.
        let mut frame = vec![0x81, 0x80 | text.len() as u8, 0, 0, 0, 0];
        frame.extend(text);
        self.0.write_all(&frame).unwrap();
    }
}

/// In its default mode the engine is there for Playdown Desktop.
mod hold {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_last_goodbye_ends_it_and_everyone_hears_that_it_is_no_crash() {
        let place = Place::new("hold-quit");
        place.ok("start --hold");
        assert_eq!(place.status()["mode"], "default");
        let pid = place.pid();
        let (mut one, mut two) = (Desktop::connect(&place), Desktop::connect(&place));
        let mut watching = Desktop::connect(&place);
        assert!(one.ask("engine_hold", json!({})).is_null());
        assert!(two.ask("engine_hold", json!({})).is_null());
        assert_eq!(one.ask("engine_quit", json!({})), json!({ "stops": false }));
        assert!(alive(pid), "the other one holds it");
        assert_eq!(two.ask("engine_quit", json!({})), json!({ "stops": true }));
        for client in [&mut one, &mut two, &mut watching] {
            assert_eq!(
                client.event("engine"),
                Some(json!({ "ev": "engine", "stops": true }))
            );
            assert_eq!(client.next(), None, "closed");
        }
        assert!(gone_within(pid, Duration::from_secs(3)));
        assert!(!place.0.join("engine.sock").exists());
    }

    /// Chosen by a person, so it is still so after the next start.
    #[test]
    fn engine_mode_goes_on_without_desktop() {
        let place = Place::new("hold-keep");
        place.ok("start --hold");
        let pid = place.pid();
        let mut desktop = Desktop::connect(&place);
        desktop.ask("engine_hold", json!({}));
        assert!(desktop
            .ask("engine_mode", json!({ "keep": true }))
            .is_null());
        assert_eq!(
            desktop.event("settings"),
            Some(json!({ "ev": "settings", "key": "keep", "value": true }))
        );
        assert_eq!(place.status()["mode"], "engine");
        assert_eq!(
            desktop.ask("engine_quit", json!({})),
            json!({ "stops": false })
        );
        assert!(alive(pid));
        place.ok("stop");
        place.ok("start --hold");
        assert_eq!(place.status()["mode"], "engine");
    }

    /// A minute in real life; the development build can be told less.
    #[cfg(feature = "demo")]
    #[test]
    fn without_a_desktop_it_ends_by_itself() {
        const ALONE: Duration = Duration::from_millis(700);
        let start = |name: &str, line: &str| {
            let place = Place::new(name);
            let started = place
                .command(line)
                .env("PLAYDOWN_ENGINE_ALONE_MS", ALONE.as_millis().to_string())
                .output()
                .unwrap();
            assert!(started.status.success());
            place
        };
        // Desktop never came.
        let never = start("hold-never", "start --hold");
        // It came, and crashed.
        let crashed = start("hold-crash", "start --hold");
        let mut desktop = Desktop::connect(&crashed);
        desktop.ask("engine_hold", json!({}));
        // It only looks: that holds nothing.
        let looking = start("hold-look", "start --hold");
        let mut look = Desktop::connect(&looking);
        // Started by a person.
        let by_hand = start("hold-hand", "start");
        let pids = [&never, &crashed, &looking, &by_hand].map(Place::pid);

        assert!(gone_within(pids[0], Duration::from_secs(5)));
        assert!(never.ok("logs").contains("no Playdown Desktop holds it"));
        assert_eq!(never.status()["running"], false);
        assert!(gone_within(pids[2], Duration::from_secs(5)));
        assert!(look.event("engine").is_some(), "it said so");

        std::thread::sleep(ALONE);
        assert!(alive(pids[1]), "it is held");
        drop(desktop);
        let since = Instant::now();
        assert!(gone_within(pids[1], Duration::from_secs(5)));
        assert!(since.elapsed() >= ALONE, "no time to come back");
        assert!(alive(pids[3]));
    }
}

#[cfg(feature = "demo")]
mod demo {
    use super::*;

    fn fake(place: &Place) -> i32 {
        std::fs::read_to_string(place.0.join("demo/fake.pid"))
            .unwrap()
            .trim()
            .parse()
            .unwrap()
    }

    #[test]
    fn stopping_the_demo_ends_what_it_started() {
        let place = Place::new("demo");
        place.ok("start --demo");
        assert_eq!(place.status()["mode"], "demo");
        let (engine, fake) = (place.pid(), fake(&place));
        assert!(alive(fake));
        place.ok("stop");
        assert!(
            gone_within(engine, Duration::from_secs(1))
                && gone_within(fake, Duration::from_secs(1))
        );
    }

    /// Killed outright the engine cannot clean up, and still leaves nobody.
    #[test]
    fn a_killed_demo_leaves_nothing_running() {
        let place = Place::new("demo-kill");
        place.ok("start --demo");
        let (engine, fake) = (place.pid(), fake(&place));
        unsafe { libc::kill(engine, libc::SIGKILL) };
        assert!(gone_within(fake, Duration::from_secs(5)));
        place.ok("start --demo");
    }

    /// A Member of an earlier run is there again, and it is a program of its own.
    #[test]
    fn a_made_up_member_ends_with_the_engine() {
        let place = Place::new("demo-member");
        std::fs::create_dir_all(place.0.join("server")).unwrap();
        std::fs::write(place.0.join("server/node"), "fedcba9876543210\n").unwrap();
        let group = r#"{"members":[{"node":"fedcba9876543210","name":"Server"}]}"#;
        std::fs::write(place.0.join("group.json"), group).unwrap();
        let member = || {
            let end = Instant::now() + Duration::from_secs(10);
            // Its socket is there once it runs.
            while !place.0.join("server.sock").exists() {
                assert!(Instant::now() < end, "no Member: {}", place.ok("logs"));
                std::thread::sleep(Duration::from_millis(20));
            }
            let pid = std::fs::read_to_string(place.0.join("server/demo/fake.pid")).unwrap();
            pid.trim().parse::<i32>().unwrap()
        };
        place.ok("start --demo");
        let (engine, first) = (place.pid(), member());
        unsafe { libc::kill(engine, libc::SIGKILL) };
        assert!(gone_within(first, Duration::from_secs(5)));
        std::fs::remove_file(place.0.join("server.sock")).unwrap();

        place.ok("start --demo");
        let second = member();
        assert!(second != first && alive(second));
        place.ok("stop");
        assert!(gone_within(second, Duration::from_secs(1)));
        assert!(!place.0.join("server.sock").exists());
    }

    /// The engine is killed while Claude answers: no goodbye, and nothing stays.
    #[test]
    fn a_scenario_can_kill_the_engine() {
        let place = Place::new("demo-crash");
        place.ok("start --hold --demo --scenario crash");
        let engine = place.pid();
        let fake = std::fs::read_to_string(place.0.join("scenario/demo/fake.pid")).unwrap();
        let mut desktop = Desktop::open(&place);
        desktop.say(serde_json::json!({ "op": "ui_attach", "id": "c2" }));
        desktop.say(serde_json::json!({ "op": "ui_send", "id": "c2", "text": "Hi" }));
        assert_eq!(desktop.event("engine"), None, "no goodbye");
        assert!(gone_within(engine, Duration::from_secs(5)));
        assert!(gone_within(
            fake.trim().parse().unwrap(),
            Duration::from_secs(5)
        ));
    }

    /// Late, all of it equally: ten questions take no longer than one.
    #[test]
    fn a_scenario_can_be_slow() {
        let place = Place::new("demo-slow");
        place.ok("start --demo --scenario slow");
        let mut desktop = Desktop::open(&place);
        let since = Instant::now();
        for _ in 0..10 {
            desktop.say(serde_json::json!({ "op": "ping" }));
        }
        for _ in 0..10 {
            assert!(desktop.event("pong").is_some());
        }
        let took = since.elapsed();
        assert!(
            took > Duration::from_millis(1400) && took < Duration::from_secs(5),
            "{took:?}"
        );
    }

    /// Whatever was done in one run is not there in the next, and nothing of it
    /// in the demo without a scenario.
    #[test]
    fn a_scenario_begins_the_same_every_time() {
        let place = Place::new("demo-anew");
        let state = |line: &str| {
            place.ok(line);
            let mut desktop = Desktop::open(&place);
            let group = desktop.ask("group_state", serde_json::json!({}));
            let settings = desktop.ask("settings_get", serde_json::json!({}));
            let role = group["role"].as_str().unwrap().to_string();
            let set = serde_json::json!({ "key": "shellIntegration", "value": false });
            desktop.ask("settings_set", set);
            if role == "member" {
                desktop.ask("group_leave", serde_json::json!({}));
            }
            place.ok("stop");
            (role, settings)
        };
        let first = state("start --demo --scenario member");
        assert_eq!(first.0, "member");
        assert_eq!(state("start --demo --scenario member"), first);
        let plain = state("start --demo");
        assert_eq!(plain, ("standalone".to_string(), first.1));
    }

    /// The made-up Playdown ends: the engine stays, and starts it again.
    #[test]
    fn the_content_comes_back_when_it_ends() {
        let place = Place::new("demo-back");
        place.ok("start --demo");
        let (engine, first) = (place.pid(), fake(&place));
        unsafe { libc::kill(first, libc::SIGKILL) };
        let end = Instant::now() + Duration::from_secs(10);
        while !(fake(&place) != first && alive(fake(&place))) {
            assert!(Instant::now() < end, "not started again");
            std::thread::sleep(Duration::from_millis(50));
        }
        assert_eq!(place.pid(), engine);
        assert!(place.ok("logs").contains("starting it again"));
    }
}
