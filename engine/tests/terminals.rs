//! Terminals with a real shell in them, as a client sees them.

mod common;

use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use common::*;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

/// An engine with a folder open in it, and a client.
struct Work {
    desktop: Desktop,
    ws: Value,
    // Dropped last: it stops the engine.
    place: Place,
}

impl Work {
    fn new(name: &str) -> Work {
        let place = Place::new(name);
        // The shell of every system there is, and nobody's startup files.
        let started = place.command("start").env("SHELL", "/bin/sh").output();
        assert!(started.unwrap().status.success());
        let mut desktop = Desktop::open(&place);
        let folder = place.person().join("work");
        std::fs::create_dir(&folder).unwrap();
        let opened = desktop.ask("workspace_open", json!({ "path": folder }));
        assert_eq!(opened["existing"], false);
        Work {
            desktop,
            ws: opened["ws"].clone(),
            place,
        }
    }

    fn folder(&self) -> PathBuf {
        std::fs::canonicalize(self.place.person().join("work")).unwrap()
    }

    fn open(&mut self) -> Term {
        let opened = self.desktop.ask("term_open", json!({ "ws": self.ws }));
        let mut term = Term {
            id: opened["id"].as_str().unwrap().to_string(),
            seen: Vec::new(),
            from: 0,
        };
        term.attach(&mut self.desktop);
        term
    }

    /// The row of a session, once it is as it should be.
    fn row(&mut self, id: &str, good: impl Fn(&Value) -> bool) -> Value {
        let end = Instant::now() + Duration::from_secs(12);
        self.desktop.say(json!({ "op": "sessions" }));
        loop {
            let list = self.desktop.event("sessions").unwrap();
            let rows = list["sessions"].as_array().unwrap();
            if let Some(row) = rows.iter().find(|row| row["id"] == id && good(row)) {
                return row.clone();
            }
            assert!(Instant::now() < end, "still {list}");
        }
    }
}

/// A terminal as one client has it.
struct Term {
    id: String,
    seen: Vec<u8>,
    /// Up to where `until` has read.
    from: usize,
}

impl Term {
    fn attach(&mut self, desktop: &mut Desktop) -> Value {
        desktop.say(json!({ "op": "attach", "id": self.id }));
        loop {
            let ev = desktop.event("scrollback").unwrap();
            if ev["id"] == *self.id {
                self.seen = B64.decode(ev["data"].as_str().unwrap()).unwrap();
                self.from = 0;
                return ev;
            }
        }
    }

    fn type_in(&self, desktop: &mut Desktop, text: &str) {
        desktop.say(json!({ "op": "input", "id": self.id, "data": B64.encode(text) }));
    }

    /// Read on until it says this, and give what came before it.
    fn until(&mut self, desktop: &mut Desktop, what: &str) -> String {
        // Looked at already, without the start of what may still be coming.
        let mut looked = 0;
        loop {
            let new = &self.seen[self.from..];
            let rest = new.get(looked..).unwrap_or_default();
            let found = rest.windows(what.len()).position(|w| w == what.as_bytes());
            if let Some(at) = found.map(|at| looked + at) {
                let before = String::from_utf8_lossy(&new[..at]).into_owned();
                self.from += at + what.len();
                return before;
            }
            looked = new.len().saturating_sub(what.len());
            let Some(ev) = desktop.next() else {
                panic!("no {what:?} in {}", String::from_utf8_lossy(new));
            };
            if ev["id"] != *self.id {
                continue;
            }
            let data = || B64.decode(ev["data"].as_str().unwrap()).unwrap();
            match ev["ev"].as_str() {
                Some("output") => self.seen.extend(data()),
                // It fell behind, and begins anew.
                Some("scrollback") => (self.seen, self.from, looked) = (data(), 0, 0),
                _ => {}
            }
        }
    }

    /// Run a command, and give what it wrote.
    fn run(&mut self, desktop: &mut Desktop, command: &str) -> String {
        // What is typed is echoed, once or twice. It does not have the words
        // as they are written.
        self.type_in(desktop, &format!("echo BEG''IN; {command}; echo EN''D\r"));
        self.until(desktop, "BEGIN\r\n");
        self.until(desktop, "END\r\n")
    }

    /// The number of the shell in it.
    fn shell(&mut self, desktop: &mut Desktop) -> i32 {
        self.run(desktop, "echo $$").trim().parse().unwrap()
    }
}

/// Every process that has `mark` in its command line.
fn running(mark: &str) -> Vec<String> {
    let out = Command::new("ps")
        .args(["-axo", "pid=,stat=,command="])
        .output();
    String::from_utf8_lossy(&out.unwrap().stdout)
        .lines()
        .filter(|line| line.contains(mark))
        .map(str::to_string)
        .collect()
}

/// Processes that ended and that the engine did not take note of.
fn zombies_of(engine: i32) -> Vec<String> {
    let out = Command::new("ps")
        .args(["-axo", "ppid=,stat=,pid="])
        .output();
    String::from_utf8_lossy(&out.unwrap().stdout)
        .lines()
        .filter(|line| {
            let mut of = line.split_whitespace();
            of.next() == Some(&engine.to_string()) && of.next().is_some_and(|s| s.contains('Z'))
        })
        .map(str::to_string)
        .collect()
}

#[test]
fn what_is_typed_runs_in_the_folder_and_letters_stay_whole() {
    let mut work = Work::new("term-type");
    let mut term = work.open();
    let folder = work.folder();
    let desktop = &mut work.desktop;
    assert_eq!(term.run(desktop, "pwd").trim(), folder.to_str().unwrap());
    // As an input method hands them over: several bytes at once, and an accent
    // on its own.
    let text = "h\u{e9}llo \u{4f60}\u{597d} e\u{301} \u{1f389}";
    assert_eq!(
        term.run(desktop, &format!("printf '%s\\n' '{text}'"))
            .trim(),
        text
    );
    for (name, value) in [("TERM", "xterm-256color"), ("COLORTERM", "truecolor")] {
        assert_eq!(term.run(desktop, &format!("echo ${name}")).trim(), value);
    }
    assert_eq!(term.run(desktop, "echo $PLAYDOWN_TERM_ID").trim(), term.id);
    let letters = term.run(desktop, "echo \"$LC_ALL$LC_CTYPE$LANG\"");
    assert!(
        letters.to_uppercase().contains("UTF-8") || letters.contains("utf8"),
        "{letters}"
    );
    // Nothing of the engine is open in it: 0, 1, 2, and what looks at it.
    let open = term.run(desktop, "ls /dev/fd | tr '\\n' ' '");
    let open: Vec<i32> = open
        .split_whitespace()
        .map(|n| n.parse().unwrap())
        .collect();
    assert!(open.iter().all(|n| *n < 5), "{open:?}");
}

#[test]
fn it_has_the_size_that_was_said_last() {
    let mut work = Work::new("term-size");
    let mut term = work.open();
    let desktop = &mut work.desktop;
    assert_eq!(term.run(desktop, "stty size").trim(), "24 80");
    for (cols, rows, is) in [
        (100, 40, "40 100"),
        (0, 0, "1 1"),
        (9_999, 9_999, "300 500"),
    ] {
        desktop.say(json!({ "op": "resize", "id": term.id, "cols": cols, "rows": rows }));
        // A window of one column shows nothing that could be read.
        if is == "1 1" {
            continue;
        }
        assert_eq!(term.run(desktop, "stty size").trim(), is);
    }
}

#[test]
fn everyone_who_shows_it_sees_the_same_and_only_who_shows_it() {
    let mut work = Work::new("term-many");
    let mut term = work.open();
    term.run(&mut work.desktop, "echo before");
    let mut other = Desktop::open(&work.place);
    let mut same = Term {
        id: term.id.clone(),
        seen: Vec::new(),
        from: 0,
    };
    let replay = same.attach(&mut other);
    assert!(replay.get("redraw").is_none());
    assert!(same.until(&mut other, "END\r\n").contains("before"));
    let mut third = Desktop::open(&work.place);

    let desktop = &mut work.desktop;
    term.run(desktop, "echo after");
    assert!(same
        .until(&mut other, "after\r\nEND")
        .contains("echo after"));
    // Let go of: nothing more of it. What was on its way before that still comes.
    other.say(json!({ "op": "detach", "id": term.id }));
    other.say(json!({ "op": "ping" }));
    other.event("pong").unwrap();
    term.run(desktop, "echo later");
    for client in [&mut other, &mut third] {
        client.say(json!({ "op": "ping" }));
        loop {
            let ev = client.next().unwrap();
            assert_ne!(ev["ev"], "output");
            if ev["ev"] == "pong" {
                break;
            }
        }
    }
    // One that is not there.
    third.say(json!({ "op": "attach", "id": "gone" }));
    assert_eq!(third.event("scrollback").unwrap()["data"], "");
    third.say(json!({ "op": "input", "id": "gone", "data": "eA==" }));
    assert_eq!(third.event("error").unwrap()["msg"], "write failed");
}

#[test]
fn a_flood_arrives_and_who_cannot_keep_up_gets_the_end_of_it() {
    let mut work = Work::new("term-flood");
    let mut term = work.open();
    // Shows it, and never reads.
    let mut slow = Desktop::open(&work.place);
    let mut same = Term {
        id: term.id.clone(),
        seen: Vec::new(),
        from: 0,
    };
    same.attach(&mut slow);
    let desktop = &mut work.desktop;
    let from = Instant::now();
    let out = term.run(desktop, "seq -f %.0f 1 1000000");
    eprintln!("6.9 MB in {:?}", from.elapsed());
    // On a busy computer this one falls behind as well. What it gets then ends
    // with the modes of the terminal, such as the one that bash turns on.
    let out = out.replace("\x1b[?1034h", "");
    let last: Vec<&str> = out.trim().lines().rev().take(3).collect();
    assert_eq!(last, ["1000000", "999999", "999998"]);
    // It answers all the while, and the slow one has the end of it as well.
    same.until(&mut slow, "\n1000000\r\nEND\r\n");
    assert_eq!(term.run(desktop, "echo still here").trim(), "still here");
}

#[test]
fn a_program_with_the_whole_screen_draws_it_again_for_who_comes() {
    let mut work = Work::new("term-screen");
    let mut term = work.open();
    let script = work.folder().join("full.sh");
    std::fs::write(
        &script,
        "printf '\\033[?1049h\\033[?2004hfirst'\n\
         trap 'printf drawn' WINCH\n\
         while :; do sleep 0.05; done\n",
    )
    .unwrap();
    let desktop = &mut work.desktop;
    term.type_in(desktop, "sh full.sh\r");
    term.until(desktop, "first");
    let mut other = Desktop::open(&work.place);
    let mut same = Term {
        id: term.id.clone(),
        seen: Vec::new(),
        from: 0,
    };
    assert_eq!(same.attach(&mut other)["redraw"], true);
    let seen = String::from_utf8_lossy(&same.seen).into_owned();
    assert!(seen.ends_with("\x1b[?1049h\x1b[?2004h"), "{seen:?}");
    same.until(&mut other, "drawn");
    // Not again at once, and not when it is not wanted.
    assert!(same.attach(&mut other).get("redraw").is_none());
    // Ctrl+C, and the shell is back.
    desktop.say(json!({ "op": "interrupt", "id": term.id }));
    assert_eq!(term.run(desktop, "echo back").trim(), "back");
}

#[test]
fn closing_one_ends_everything_in_it() {
    let mut work = Work::new("term-close");
    let mark = format!("{}", work.folder().display());
    // One that wants to stay, one in the background, one that is stopped.
    std::fs::write(
        work.folder().join("stay.sh"),
        "trap '' HUP TERM INT\nwhile :; do sleep 0.1; done\n",
    )
    .unwrap();
    let mut term = work.open();
    let desktop = &mut work.desktop;
    let shell = term.shell(desktop);
    // In the background by themselves, so nothing is in front of what follows.
    let stay = format!("(sh {mark}/stay.sh &); (tail -f /dev/null {mark}/stay.sh &)");
    term.run(desktop, &stay);
    term.type_in(desktop, &format!("tail -f /dev/null {mark}/stay.sh\r"));
    std::thread::sleep(Duration::from_millis(300));
    term.type_in(desktop, "\x1a");
    std::thread::sleep(Duration::from_millis(100));
    assert!(running(&mark).len() >= 2, "{:?}", running(&mark));
    desktop.say(json!({ "op": "close", "id": term.id }));
    assert!(gone_within(shell, Duration::from_secs(4)));
    let end = Instant::now() + Duration::from_secs(4);
    while !running(&mark).is_empty() {
        assert!(Instant::now() < end, "{:?}", running(&mark));
        std::thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(zombies_of(work.place.pid()), [""; 0]);
}

#[test]
fn a_shell_that_ends_says_so_and_its_tab_stays() {
    let mut work = Work::new("term-exit");
    let mut term = work.open();
    let shell = term.shell(&mut work.desktop);
    term.type_in(&mut work.desktop, "exit 3\r");
    term.until(&mut work.desktop, "[process exited]");
    assert!(
        gone_within(shell, Duration::from_secs(1)),
        "nobody waited for it"
    );
    work.row(&term.id.clone(), |_| true);
    term.type_in(&mut work.desktop, "x");
    assert_eq!(work.desktop.event("error").unwrap()["msg"], "write failed");
    assert_eq!(zombies_of(work.place.pid()), [""; 0]);
}

#[test]
fn many_come_and_go_and_leave_nothing() {
    let mut work = Work::new("term-many-times");
    let mark = format!("{}", work.folder().display());
    for _ in 0..5 {
        let mut terms: Vec<Term> = (0..6).map(|_| work.open()).collect();
        let desktop = &mut work.desktop;
        for term in &mut terms {
            term.type_in(desktop, &format!("tail -f /dev/null {mark}\r"));
        }
        for term in &terms {
            desktop.say(json!({ "op": "close", "id": term.id }));
        }
    }
    let engine = work.place.pid();
    let end = Instant::now() + Duration::from_secs(6);
    let children = || {
        let out = Command::new("pgrep")
            .args(["-P", &engine.to_string()])
            .output();
        String::from_utf8_lossy(&out.unwrap().stdout)
            .lines()
            .count()
    };
    while children() > 0 || !running(&mark).is_empty() {
        assert!(
            Instant::now() < end,
            "{} left, {:?}",
            children(),
            running(&mark)
        );
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn the_engine_takes_its_terminals_with_it() {
    // Stopped, and killed: then the system tells them.
    for how in ["stop", "kill"] {
        let mut work = Work::new(&format!("term-{how}"));
        let mut term = work.open();
        let shell = term.shell(&mut work.desktop);
        let mark = format!("{}", work.folder().display());
        term.type_in(&mut work.desktop, &format!("tail -f /dev/null {mark}\r"));
        std::thread::sleep(Duration::from_millis(300));
        if how == "stop" {
            work.place.ok("stop");
            assert!(!alive(shell), "stop came back before the shell had ended");
            assert!(running(&mark).is_empty());
        } else {
            unsafe { libc::kill(work.place.pid(), libc::SIGKILL) };
        }
        assert!(gone_within(shell, Duration::from_secs(3)), "{how}");
        let end = Instant::now() + Duration::from_secs(3);
        while !running(&mark).is_empty() {
            assert!(Instant::now() < end, "{how}: {:?}", running(&mark));
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

#[test]
fn a_tab_says_who_it_is_and_an_agent_begins_with_its_command() {
    let mut work = Work::new("term-names");
    let set = json!({ "key": "agentCommand", "value": "echo I am $((40+2))" });
    work.desktop.ask("settings_set", set);
    let args = json!({ "ws": work.ws, "agent": true });
    let id = work.desktop.ask("term_open", args)["id"].clone();
    let mut term = Term {
        id: id.as_str().unwrap().to_string(),
        seen: Vec::new(),
        from: 0,
    };
    term.attach(&mut work.desktop);
    term.until(&mut work.desktop, "I am 42\r\n");
    let row = work.row(&term.id, |_| true);
    assert_eq!((&row["label"], &row["agent"]), (&json!("sh"), &json!(true)));
    let title = "printf '\\033]0;at work\\007'";
    term.run(&mut work.desktop, title);
    work.row(&term.id, |row| row["title"] == "at work");
    for (name, is) in [("  my\ttab ", json!("mytab")), ("", Value::Null)] {
        let rename = json!({ "op": "rename", "id": term.id, "name": name });
        work.desktop.say(rename);
        work.row(&term.id, |row| row["custom"] == is);
    }
    // A bell asks for a person, and what they type answers it.
    term.type_in(&mut work.desktop, "printf '\\007'\r");
    let row = work.row(&term.id, |row| row["status"] == "blocked");
    assert!(row["since"].as_u64().unwrap() > 0);
    term.type_in(&mut work.desktop, " ");
    work.row(&term.id, |row| row["status"] == "idle");
}

#[test]
fn workspaces_and_tabs_have_their_order() {
    let mut work = Work::new("term-order");
    let ids: Vec<String> = (0..3).map(|_| work.open().id).collect();
    let second = work.place.person().join("second");
    std::fs::create_dir(&second).unwrap();
    let desktop = &mut work.desktop;
    let opened = desktop.ask("workspace_open", json!({ "path": second }));
    assert_ne!(opened["ws"], work.ws);
    // However it is spelled, it is the same one.
    let spelled = Path::new(&second).join("../second/");
    let again = desktop.ask("workspace_open", json!({ "path": spelled }));
    assert_eq!(again, json!({ "ws": opened["ws"], "existing": true }));

    /// Reads on until the list is this one.
    fn order(desktop: &mut Desktop, expected: Vec<String>) {
        let end = Instant::now() + Duration::from_secs(8);
        desktop.say(json!({ "op": "sessions" }));
        loop {
            let list = desktop.event("sessions").unwrap();
            let rows = list["sessions"].as_array().unwrap().iter();
            let ids: Vec<_> = rows.map(|row| row["id"].as_str().unwrap()).collect();
            if ids == expected {
                return;
            }
            assert!(Instant::now() < end, "{ids:?} instead of {expected:?}");
        }
    }
    let names = |at: [usize; 3]| at.map(|at| ids[at].clone()).to_vec();
    order(desktop, names([0, 1, 2]));
    desktop.ask("session_move", json!({ "id": ids[2], "position": 0 }));
    order(desktop, names([2, 0, 1]));
    desktop.ask("session_move", json!({ "id": ids[2], "position": 99 }));
    order(desktop, names([0, 1, 2]));
    desktop.ask("session_move", json!({ "id": ids[0], "position": 1 }));
    order(desktop, names([1, 0, 2]));
    desktop.ask("workspace_close", json!({ "ws": work.ws }));
    order(desktop, Vec::new());
}

/// An agent could otherwise say yes to its own question, or let someone in.
#[test]
fn from_inside_a_session_one_may_only_look() {
    let mut work = Work::new("term-inside");
    let mut term = work.open();
    let folder = work.folder();
    let desktop = &mut work.desktop;
    let engine = env!("CARGO_BIN_EXE_playdown-engine");
    let (home, person) = (work.place.0.display(), work.place.person());
    let person = person.display();
    let line = format!("export PLAYDOWN_ENGINE_HOME='{home}' HOME='{person}'; e='{engine}'\r");
    term.type_in(desktop, &line);
    let refused = "not from inside Playdown";
    for what in [
        "stop",
        "pair",
        "remote on",
        "mode on",
        "devices revoke abcdef",
    ] {
        // Said in two parts, so that what is typed is not taken for the answer.
        term.type_in(desktop, &format!("$e {what}; echo en''ded $?.\r"));
        let said = term.until(desktop, "ended 1.");
        assert!(said.contains(refused), "{what}: {said}");
    }
    // Neither does it help to leave its parent behind.
    term.type_in(desktop, "(sleep 0.3; $e stop; echo en''ded $?.) &\r");
    let said = term.until(desktop, "ended 1.");
    assert!(said.contains(refused), "{said}");
    // Looking is no harm.
    term.type_in(desktop, "$e status --json; echo en''ded $?.\r");
    let said = term.until(desktop, "ended 0.");
    assert!(said.contains("\"running\":true"), "{said}");
    // Of the files it gets what is in the folders that are open.
    std::fs::write(work.place.person().join("own.txt"), "x").unwrap();
    std::fs::write(folder.join("open.txt"), "x").unwrap();
    for (path, status) in [
        (format!("{person}/own.txt"), "403"),
        (format!("{}/open.txt", folder.display()), "200"),
    ] {
        let ask = format!("curl -s -o /dev/null -w 'st''atus %{{http_code}}.' --unix-socket \"$PLAYDOWN_ENGINE_HOME/engine.sock\" 'http://x/file?path={path}'\r");
        term.type_in(desktop, &ask);
        term.until(desktop, &format!("status {status}."));
    }
    // From outside, as anyone does.
    work.place.ok("mode off");
    let pid = work.place.pid();
    work.place.ok("stop");
    assert!(gone_within(pid, Duration::from_secs(2)));
}
