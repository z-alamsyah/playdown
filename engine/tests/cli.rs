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
        Place(dir)
    }

    fn command(&self, line: &str) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_playdown-engine"));
        command
            .args(line.split_whitespace())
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
    assert_eq!(unsafe { libc::getsid(pid) }, pid);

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
    for line in ["begin", "start --hold", "logs --lines x"] {
        assert_eq!(place.run(line).status.code(), Some(2), "{line}");
    }
    assert!(place.ok("--version").starts_with("playdown-engine "));
    assert!(place.ok("--help").contains("USAGE"));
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
