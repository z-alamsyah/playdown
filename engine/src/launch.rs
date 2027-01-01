//! How the engine is started, and "start at login".
//!
//! On a Mac `launchd` starts it, not whoever asked for it. macOS counts what a
//! program starts as a part of that program: an engine started by Playdown
//! Desktop would use Desktop's permission for the person's folders, and lose it
//! when Desktop is closed. With `launchd` the engine is on its own from the
//! first moment, so it can go into Engine mode without a new start, which would
//! end every terminal.
//!
//! On Linux systemd starts it, where it may also run for someone who logged out
//! (`launch/linux.rs`). Where the system has no place for it, it is a process
//! with a session of its own.

#[cfg(target_os = "macos")]
#[path = "launch/mac.rs"]
mod system;
#[cfg(not(target_os = "macos"))]
#[path = "launch/linux.rs"]
mod system;

use crate::home::{self, Home};
use crate::{chat, engine, life, port, telegram, update};
use std::io::{BufRead, BufReader};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};
use system::Job;

/// What `mode on --login` does here, for people.
pub const AT_START: &str = system::AT_START;

/// An engine that was started, and has not yet said that it is ready.
pub enum Begun {
    Process(Child, Receiver<String>),
    Job(Job),
}

/// Start `program` with `args` for the engine in `home`. `demo`: a process of
/// ours, with our environment, which the demo takes its settings from.
pub fn start(home: &Home, program: &Path, args: &[&str], demo: bool) -> Result<Begun, String> {
    if !demo {
        match Job::start(home, program, args) {
            Ok(job) => return Ok(Begun::Job(job)),
            Err(why) => crate::log::note(home, &format!("[start] as a plain process: {why}")),
        }
    }
    process(home, program, args).map_err(|e| format!("cannot start the engine: {e}"))
}

fn process(home: &Home, program: &Path, args: &[&str]) -> std::io::Result<Begun> {
    let mut command = Command::new(program);
    command
        .args(args)
        // The folder as it was found, whatever this process was started in.
        .env(home::ENV, home.dir())
        .current_dir(home.dir())
        .stdin(Stdio::null())
        // One line comes back on it: ready, or why not.
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    crate::proc::before_fork();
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
    let mut child = command.spawn()?;
    let stdout = child.stdout.take().expect("stdout is piped");
    let (tell, told) = mpsc::channel();
    std::thread::spawn(move || {
        let mut line = String::new();
        let _ = BufReader::new(stdout).read_line(&mut line);
        let _ = tell.send(line);
    });
    Ok(Begun::Process(child, told))
}

impl Begun {
    /// Its first line: that it is ready, or why it is not. Empty: it ended
    /// without a word. `None`: nothing came in time, and it was ended.
    pub fn answer(self, within: Duration) -> Option<String> {
        match self {
            Begun::Process(mut child, told) => {
                let line = told.recv_timeout(within).ok();
                if line.is_none() {
                    let _ = child.kill();
                }
                if line.as_deref().map(str::trim) != Some(crate::engine::READY) {
                    let _ = child.wait();
                }
                line.map(|line| line.trim().to_string())
            }
            Begun::Job(job) => {
                let answer = first_line(&job, within);
                if answer.is_none() {
                    job.remove();
                }
                let _ = std::fs::remove_file(job.said());
                answer
            }
        }
    }
}

fn first_line(job: &Job, within: Duration) -> Option<String> {
    let line = || {
        let text = std::fs::read_to_string(job.said()).unwrap_or_default();
        text.split_once('\n').map(|(line, _)| line.to_string())
    };
    let (begun, mut looked) = (Instant::now(), Instant::now());
    while begun.elapsed() <= within {
        if let Some(line) = line() {
            return Some(line);
        }
        // Asked now and then only: each time is a program that runs.
        if looked.elapsed() > Duration::from_secs(1) {
            if job.pid().is_none() {
                return Some(line().unwrap_or_default());
            }
            looked = Instant::now();
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    None
}

/// The engine's last act, while nobody else can start one yet.
pub fn leave(home: &Home) {
    if let Ok(job) = Job::of(home) {
        job.leave();
    }
}

/// No engine runs in `home`, or it is about to be killed: the system is not to
/// keep anything of it, or to start it again.
pub fn forget(home: &Home) {
    if let Ok(job) = Job::of(home) {
        job.forget();
    }
}

/// Whether the engine starts by itself: on a Mac after the person logged in to
/// the computer, on Linux with the computer. `None`: it cannot, on this system.
pub fn at_login(home: &Home) -> Option<bool> {
    Job::of(home).ok()?.is_at_login()
}

/// Switch that on or off. On when it is on already: with the program as it is
/// called now, which an update may have moved.
pub fn set_at_login(home: &Home, on: bool) -> Result<(), String> {
    Job::of(home)?.set_at_login(home, on)
}

/// Tells the engine of one folder from that of another: one that is tried out in
/// a folder of its own is not in the way of the person's own.
fn id_of(home: &Home) -> String {
    let dir = home.dir().as_os_str().as_encoded_bytes();
    let hash = ring::digest::digest(&ring::digest::SHA256, dir);
    hash.as_ref()[..4]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The person's home folder.
fn person() -> Result<PathBuf, String> {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|dir| dir.is_absolute())
        .ok_or("HOME is not set".into())
}

/// This program's file, as whatever starts it later has to call it.
pub fn program() -> std::io::Result<PathBuf> {
    let program = std::env::current_exe()?;
    // Linux says it like this once an update has put another file there.
    let now = program
        .to_str()
        .and_then(|path| path.strip_suffix(" (deleted)"));
    Ok(now.map(PathBuf::from).unwrap_or(program))
}

/// A test has its own shell, port and Tailscale. The system starts the engine
/// with none of our environment.
fn of_a_test() -> impl Iterator<Item = (&'static str, String)> {
    let known = [
        "SHELL",
        chat::REST_ENV,
        engine::BROWSER_ENV,
        life::ALONE_ENV,
        port::PORT_ENV,
        port::TAILNET_ENV,
        telegram::AT_ENV,
        update::FROM_ENV,
        update::OPEN_ENV,
    ];
    let known = known.into_iter().filter(|_| cfg!(feature = "demo"));
    known.filter_map(|name| Some((name, std::env::var(name).ok()?)))
}
