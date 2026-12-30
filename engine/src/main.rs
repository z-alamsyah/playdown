//! playdown-engine: the part of Playdown that keeps running without a window.
//! It will own the sessions; Playdown Desktop, phones and browsers only show
//! them. This file is the command line; `engine.rs` is the running engine.

mod api;
#[cfg(feature = "demo")]
mod demo;
mod engine;
mod group;
mod home;
mod life;
mod local;
mod lock;
mod log;
mod memory;
mod nodes;
#[cfg(feature = "demo")]
mod pretend;
#[cfg(feature = "demo")]
mod pretend_group;
// As in the `playdown-remote` repo, so a fix there still applies here.
#[rustfmt::skip]
// Parts of it are not started yet (see its own notes).
#[allow(dead_code)]
mod remote;
mod settings;

use home::Home;
use lock::Seen;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const HELP: &str = "playdown-engine: keeps Playdown's sessions running without a window

USAGE: playdown-engine <COMMAND> [OPTIONS]

COMMANDS:
  start             Start the engine in the background; returns when it is ready
  stop              Stop it
  status [--json]   Whether it runs, its process, version, mode and socket
  logs [--lines N]  The last lines of its log (100), also while it is off

OPTIONS:
  --hold            With start: for Playdown Desktop. The engine ends with the
                    Desktop that holds it, or after a minute without one
  --demo            With start: made-up projects, terminals and chats, no port
                    (development builds only). With the others: the demo engine
  --version         Show the version
  --help            Show this help

ENVIRONMENT:
  PLAYDOWN_ENGINE_HOME  The engine's folder (default: ~/.playdown-next, or
                        ~/.playdown-demo with --demo); its socket is
                        engine.sock in there
";

/// How long an engine may take to be ready, or to stop.
const READY_WITHIN: Duration = Duration::from_secs(20);
const STOPPED_WITHIN: Duration = Duration::from_secs(10);

#[derive(Debug, PartialEq)]
enum Task {
    Start {
        hold: bool,
    },
    Stop,
    Status {
        json: bool,
    },
    Logs {
        lines: usize,
    },
    /// The engine itself, in this process. `start` runs it; not for people.
    Run {
        hold: bool,
    },
    Help,
    Version,
}

/// The command line: what to do, and whether it is about the demo engine.
fn parse(args: &[String]) -> Result<(Task, bool), String> {
    if args.iter().any(|a| a == "--help" || a == "-h") {
        return Ok((Task::Help, false));
    }
    let mut args = args.iter().map(String::as_str);
    let mut task = match args.next() {
        None => return Ok((Task::Help, false)),
        Some("--version" | "-V") => return Ok((Task::Version, false)),
        Some("start") => Task::Start { hold: false },
        Some("stop") => Task::Stop,
        Some("status") => Task::Status { json: false },
        Some("logs") => Task::Logs { lines: 100 },
        Some("run") => Task::Run { hold: false },
        Some(other) => return Err(format!("unknown command: {other}")),
    };
    let mut demo = false;
    while let Some(arg) = args.next() {
        match (arg, &mut task) {
            ("--demo", _) => demo = true,
            ("--hold", Task::Start { hold } | Task::Run { hold }) => *hold = true,
            ("--json", Task::Status { json }) => *json = true,
            ("--lines", Task::Logs { lines }) => {
                let n = args.next().unwrap_or_default();
                *lines = n
                    .parse()
                    .map_err(|_| format!("--lines needs a number, not \"{n}\""))?;
            }
            (other, _) => return Err(format!("unknown option here: {other}")),
        }
    }
    if demo && !cfg!(feature = "demo") {
        return Err("this build has no demo mode: build it with --features demo".into());
    }
    Ok((task, demo))
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (task, demo) = match parse(&args) {
        Ok(parsed) => parsed,
        Err(why) => {
            complain(&format!(
                "{why}\nplaydown-engine --help lists what there is"
            ));
            std::process::exit(2);
        }
    };
    let done = match task {
        Task::Help => {
            say(HELP.trim_end());
            Ok(())
        }
        Task::Version => {
            say(&format!("playdown-engine {}", env!("CARGO_PKG_VERSION")));
            Ok(())
        }
        Task::Run { hold } => engine::run(demo, hold),
        Task::Start { hold } => Home::find(demo).and_then(|home| start(&home, demo, hold)),
        Task::Stop => Home::find(demo).and_then(|home| stop(&home)),
        Task::Status { json } => Home::find(demo).map(|home| status(&home, json)),
        Task::Logs { lines } => Home::find(demo).and_then(|home| logs(&home, lines)),
    };
    if let Err(why) = done {
        complain(&why);
        std::process::exit(1);
    }
}

/// Not println!: that panics when the reader has gone (`| head`).
fn say(text: &str) {
    let _ = writeln!(std::io::stdout(), "{text}");
}

fn complain(text: &str) {
    let _ = writeln!(std::io::stderr(), "{text}");
}

fn start(home: &Home, demo: bool, hold: bool) -> Result<(), String> {
    home.create()?;
    if !matches!(lock::look(&home.lock()), Seen::Off) {
        return already_on(home);
    }
    let program =
        std::env::current_exe().map_err(|e| format!("cannot find my own program: {e}"))?;
    let log = log::open(&home.log())
        .map_err(|e| format!("cannot write {}: {e}", home.log().display()))?;
    let mut command = Command::new(program);
    command.arg("run");
    if demo {
        command.arg("--demo");
    }
    if hold {
        command.arg("--hold");
    }
    command
        // The folder as it was found, whatever this process was started in.
        .env(home::ENV, home.dir())
        .current_dir(home.dir())
        .stdin(Stdio::null())
        // One line comes back on it: ready, or why not.
        .stdout(Stdio::piped())
        // Everything the engine says, also in a crash.
        .stderr(Stdio::from(log));
    // A session of its own: closing the terminal, or Ctrl+C in it, is not
    // about the engine.
    // SAFETY: setsid is safe to call between fork and exec.
    unsafe {
        command.pre_exec(|| {
            if libc::setsid() == -1 {
                Err(std::io::Error::last_os_error())
            } else {
                Ok(())
            }
        });
    }
    let mut child = command
        .spawn()
        .map_err(|e| format!("cannot start the engine: {e}"))?;
    let stdout = child.stdout.take().expect("stdout is piped");
    let (tell, told) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut line = String::new();
        let _ = BufReader::new(stdout).read_line(&mut line);
        let _ = tell.send(line);
    });
    let answer = told.recv_timeout(READY_WITHIN);
    match answer.as_deref().map(str::trim) {
        Ok(engine::READY) => {
            describe(home, "started");
            Ok(())
        }
        // Another `start` was a moment earlier.
        Ok(engine::BUSY) => {
            let _ = child.wait();
            already_on(home)
        }
        Ok(why) => {
            let _ = child.wait();
            let why = if why.is_empty() {
                "it ended at once"
            } else {
                why
            };
            Err(format!(
                "the engine did not start: {why}\nplaydown-engine logs shows more"
            ))
        }
        Err(_) => {
            let _ = child.kill();
            let _ = child.wait();
            Err(format!(
                "the engine was not ready within {} seconds\nplaydown-engine logs shows more",
                READY_WITHIN.as_secs()
            ))
        }
    }
}

/// An engine runs already, or is just starting: wait until it is ready. What
/// it runs as stays as it is.
fn already_on(home: &Home) -> Result<(), String> {
    match settled(home, READY_WITHIN) {
        Seen::On(_) => {
            describe(home, "already running");
            Ok(())
        }
        _ => Err("another engine is starting in that folder, but does not get ready".into()),
    }
}

/// What the lock says, once an engine that is only starting is ready.
fn settled(home: &Home, within: Duration) -> Seen {
    let end = Instant::now() + within;
    loop {
        match lock::look(&home.lock()) {
            Seen::Starting if Instant::now() < end => std::thread::sleep(Duration::from_millis(50)),
            seen => return seen,
        }
    }
}

fn describe(home: &Home, how: &str) {
    if let Seen::On(on) = lock::look(&home.lock()) {
        say(&format!(
            "playdown-engine {} {how} (pid {}, {} mode)\n  socket: {}",
            on.version,
            on.pid,
            on.mode,
            home.sock().display()
        ));
    }
}

fn status(home: &Home, json: bool) {
    let on = match settled(home, Duration::from_secs(2)) {
        Seen::On(on) => Some(on),
        _ => None,
    };
    if json {
        return say(&serde_json::json!({
            "running": on.is_some(),
            "pid": on.as_ref().map(|on| on.pid),
            "version": on.as_ref().map(|on| on.version.as_str()),
            "sock": home.sock(),
            "mode": on.as_ref().map(|on| on.mode.as_str()),
        })
        .to_string());
    }
    match on {
        Some(_) => describe(home, "is running"),
        None => say("playdown-engine is not running"),
    }
}

fn stop(home: &Home) -> Result<(), String> {
    let on = match settled(home, READY_WITHIN) {
        Seen::Off => {
            say("playdown-engine is not running");
            return Ok(());
        }
        Seen::Starting => return Err("the engine is still starting, and does not get ready".into()),
        Seen::On(on) => on,
    };
    // Read twice: an engine that starts this very moment holds the lock an
    // instant before it takes away what the last one wrote there, and that
    // process number may be someone else's by now.
    std::thread::sleep(Duration::from_millis(20));
    if lock::look(&home.lock()) != Seen::On(on.clone()) {
        return Err("the engine is just starting or stopping: try again".into());
    }
    let signal = |signal| {
        // SAFETY: a plain signal to the process that holds the lock.
        unsafe { libc::kill(on.pid as libc::pid_t, signal) }
    };
    let gone = |within: Duration| {
        let end = Instant::now() + within;
        while Instant::now() < end {
            if lock::look(&home.lock()) == Seen::Off {
                return true;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        false
    };
    signal(libc::SIGTERM);
    if gone(STOPPED_WITHIN) {
        say("playdown-engine stopped");
        return Ok(());
    }
    signal(libc::SIGKILL);
    if gone(Duration::from_secs(2)) {
        say("playdown-engine did not stop by itself and was ended");
        return Ok(());
    }
    Err(format!("the engine (pid {}) does not stop", on.pid))
}

fn logs(home: &Home, lines: usize) -> Result<(), String> {
    let text = log::last(&home.log(), lines)
        .map_err(|e| format!("cannot read {}: {e}", home.log().display()))?;
    if !text.is_empty() {
        say(&text);
    } else if !home.log().exists() {
        complain("there is no log yet");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(line: &str) -> Result<(Task, bool), String> {
        parse(
            &line
                .split_whitespace()
                .map(str::to_string)
                .collect::<Vec<_>>(),
        )
    }

    #[test]
    fn commands_are_read_with_their_options() {
        assert_eq!(parsed("start"), Ok((Task::Start { hold: false }, false)));
        assert_eq!(
            parsed("start --hold"),
            Ok((Task::Start { hold: true }, false))
        );
        assert_eq!(parsed("stop"), Ok((Task::Stop, false)));
        assert_eq!(parsed("status"), Ok((Task::Status { json: false }, false)));
        assert_eq!(
            parsed("status --json"),
            Ok((Task::Status { json: true }, false))
        );
        assert_eq!(parsed("logs"), Ok((Task::Logs { lines: 100 }, false)));
        assert_eq!(
            parsed("logs --lines 7"),
            Ok((Task::Logs { lines: 7 }, false))
        );
        assert_eq!(parsed("--version"), Ok((Task::Version, false)));
        assert_eq!(parsed(""), Ok((Task::Help, false)));
        assert_eq!(parsed("start --help"), Ok((Task::Help, false)));
    }

    /// A word that is not known is never skipped: a `start --hold` misspelt
    /// that silently did something else would be worse than an error.
    #[test]
    fn what_is_not_known_is_refused() {
        for line in [
            "begin",
            "start --held",
            "stop --hold",
            "stop --json",
            "logs --lines",
            "logs --lines many",
            "status 5",
        ] {
            assert!(parsed(line).is_err(), "{line}");
        }
    }

    #[test]
    fn the_demo_is_only_in_builds_made_for_it() {
        assert_eq!(parsed("start --demo").is_ok(), cfg!(feature = "demo"));
    }
}
