//! playdown-engine: the part of Playdown that keeps running without a window.
//! It owns the sessions; Playdown Desktop, phones and browsers only show them. This file is the command line; `engine.rs` is the running engine.

mod api;
mod client;
#[cfg(feature = "demo")]
mod demo;
mod desk;
mod engine;
mod group;
mod home;
mod launch;
mod life;
mod local;
mod lock;
mod log;
mod memory;
mod nodes;
mod outbox;
#[cfg(feature = "demo")]
mod pretend;
#[cfg(feature = "demo")]
mod pretend_group;
mod proc;
// As in the `playdown-remote` repo, so a fix there still applies here.
#[rustfmt::skip]
// Parts of it are not started yet (see its own notes).
#[allow(dead_code)]
mod remote;
mod scenario;
mod settings;
mod store;
mod term;

use home::Home;
use lock::Seen;
use scenario::Scenario;
use serde_json::json;
use settings::Settings;
use std::io::Write;
use std::time::{Duration, Instant};

const HELP: &str = "playdown-engine: keeps Playdown's sessions running without a window

USAGE: playdown-engine <COMMAND> [OPTIONS]

COMMANDS:
  start             Start the engine in the background; returns when it is ready
  stop              Stop it
  status [--json]   Whether it runs, its process, version, mode and socket
  logs [--lines N]  The last lines of its log (100), also while it is off
  mode              Whether it goes on without Playdown Desktop (Engine mode)
  mode on|off       Change that. With --login it also starts by itself after
                    you logged in to this computer; off ends both

OPTIONS:
  --hold            With start: for Playdown Desktop. The engine ends with the
                    Desktop that holds it, or after a minute without one
  --demo            With start: made-up projects, terminals and chats, no port
                    (development builds only). With the others: the demo engine
  --scenario NAME   With start --demo: the demo in trouble, or in a group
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
        scenario: Option<Scenario>,
    },
    Stop,
    Status {
        json: bool,
    },
    Logs {
        lines: usize,
    },
    /// `set`: nothing is changed without it.
    Mode {
        set: Option<bool>,
        login: bool,
    },
    /// The engine itself, in this process. `start` runs it; not for people.
    Run {
        hold: bool,
        scenario: Option<Scenario>,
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
        Some("start") => Task::Start {
            hold: false,
            scenario: None,
        },
        Some("stop") => Task::Stop,
        Some("status") => Task::Status { json: false },
        Some("logs") => Task::Logs { lines: 100 },
        Some("mode") => Task::Mode {
            set: None,
            login: false,
        },
        Some("run") => Task::Run {
            hold: false,
            scenario: None,
        },
        Some(other) => return Err(format!("unknown command: {other}")),
    };
    let mut demo = false;
    while let Some(arg) = args.next() {
        match (arg, &mut task) {
            ("--demo", _) => demo = true,
            ("--hold", Task::Start { hold, .. } | Task::Run { hold, .. }) => *hold = true,
            ("--scenario", Task::Start { scenario, .. } | Task::Run { scenario, .. }) => {
                *scenario = Some(Scenario::named(args.next().unwrap_or_default())?);
            }
            ("--json", Task::Status { json }) => *json = true,
            ("--lines", Task::Logs { lines }) => {
                let n = args.next().unwrap_or_default();
                *lines = n
                    .parse()
                    .map_err(|_| format!("--lines needs a number, not \"{n}\""))?;
            }
            ("on", Task::Mode { set, .. }) if set.is_none() => *set = Some(true),
            ("off", Task::Mode { set, .. }) if set.is_none() => *set = Some(false),
            ("--login", Task::Mode { set, login }) if *set == Some(true) => *login = true,
            (other, _) => return Err(format!("unknown option here: {other}")),
        }
    }
    if demo && !cfg!(feature = "demo") {
        return Err("this build has no demo mode: build it with --features demo".into());
    }
    let troubled = matches!(
        &task,
        Task::Start { scenario, .. } | Task::Run { scenario, .. } if scenario.is_some()
    );
    if troubled && !demo {
        return Err("--scenario is something the demo plays: add --demo".into());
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
        Task::Run { hold, scenario } => engine::run(demo, hold, scenario),
        Task::Start { hold, scenario } => {
            Home::find(demo).and_then(|home| start(&home, demo, hold, scenario))
        }
        Task::Stop => Home::find(demo).and_then(|home| stop(&home)),
        Task::Status { json } => Home::find(demo).map(|home| status(&home, json)),
        Task::Logs { lines } => Home::find(demo).and_then(|home| logs(&home, lines)),
        Task::Mode { set, login } => {
            Home::find(demo).and_then(|home| mode(&home, demo, set, login))
        }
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

fn start(home: &Home, demo: bool, hold: bool, scenario: Option<Scenario>) -> Result<(), String> {
    home.create()?;
    let _turn = lock::turn(&home.starting(), 2 * READY_WITHIN)?;
    if already_on(home)? {
        return Ok(());
    }
    let program =
        std::env::current_exe().map_err(|e| format!("cannot find my own program: {e}"))?;
    let mut args = vec!["run"];
    if demo {
        args.push("--demo");
    }
    if hold {
        args.push("--hold");
    }
    if let Some(scenario) = scenario {
        args.extend(["--scenario", scenario.name()]);
    }
    let begun = launch::start(home, &program, &args, demo)?;
    let why = match begun.answer(READY_WITHIN).as_deref() {
        Some(engine::READY) => {
            describe(home, "started");
            return Ok(());
        }
        // One that the system started was a moment earlier.
        Some(engine::BUSY) if already_on(home)? => return Ok(()),
        Some("" | engine::BUSY) => "it ended at once".to_string(),
        Some(why) => why.to_string(),
        None => format!("it was not ready within {} seconds", READY_WITHIN.as_secs()),
    };
    Err(format!(
        "the engine did not start: {why}\nplaydown-engine logs shows more"
    ))
}

/// Whether an engine runs already; one that is just starting is waited for.
/// What it runs as stays as it is.
fn already_on(home: &Home) -> Result<bool, String> {
    match settled(home, READY_WITHIN) {
        Seen::On(_) => {
            describe(home, "already running");
            Ok(true)
        }
        Seen::Off => Ok(false),
        Seen::Starting => {
            Err("another engine is starting in that folder, but does not get ready".into())
        }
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
        return say(&json!({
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
            launch::forget(home);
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

/// Engine mode and start at login: through the engine if it runs, so that it
/// knows at once and everyone connected is told.
fn mode(home: &Home, demo: bool, set: Option<bool>, login: bool) -> Result<(), String> {
    if let Some(on) = set {
        let mut args = json!({ "keep": on });
        // Without `--login`, `on` leaves that as it is.
        if login || !on {
            args["login"] = on.into();
        }
        home.create()?;
        let _turn = lock::turn(&home.starting(), 2 * READY_WITHIN)?;
        if let Seen::On(_) = settled(home, READY_WITHIN) {
            client::ask(home, "engine_mode", args)?;
        } else {
            let settings = Settings::load(home.settings());
            if let Some(login) = args.get("login") {
                if !demo {
                    launch::set_at_login(home, on)?;
                }
                settings.set("login", login)?;
            }
            settings.set("keep", &args["keep"])?;
        }
    }
    let settings = Settings::load(home.settings());
    let word = |on: bool| if on { "on" } else { "off" };
    let login = match demo {
        true => settings.is_on("login"),
        false => launch::at_login(home).unwrap_or(false),
    };
    say(&format!(
        "Engine mode: {}\nStart at login: {}",
        word(settings.is_on("keep")),
        word(login)
    ));
    Ok(())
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
        let start = |hold, scenario| Ok((Task::Start { hold, scenario }, scenario.is_some()));
        assert_eq!(parsed("start"), start(false, None));
        assert_eq!(parsed("start --hold"), start(true, None));
        #[cfg(feature = "demo")]
        assert_eq!(
            parsed("start --hold --scenario few-caps --demo"),
            start(true, Some(Scenario::FewCaps))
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
        let mode = |set, login| Ok((Task::Mode { set, login }, false));
        assert_eq!(parsed("mode"), mode(None, false));
        assert_eq!(parsed("mode on"), mode(Some(true), false));
        assert_eq!(parsed("mode on --login"), mode(Some(true), true));
        assert_eq!(parsed("mode off"), mode(Some(false), false));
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
            "mode on off",
            "mode --login",
            "mode off --login",
            "start --scenario drop",
            "start --demo --scenario",
            "start --demo --scenario trouble",
            "stop --demo --scenario drop",
        ] {
            assert!(parsed(line).is_err(), "{line}");
        }
    }

    #[test]
    fn the_demo_is_only_in_builds_made_for_it() {
        assert_eq!(parsed("start --demo").is_ok(), cfg!(feature = "demo"));
    }
}
