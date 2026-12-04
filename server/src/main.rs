//! playdown-server - the server-side helper for Playdown remote workspaces.
//!
//! Playdown runs `ssh <host> playdown-server connect`. `connect` is a plain
//! pipe between that SSH channel and a per-user daemon that owns the terminal
//! sessions, so agents keep running when SSH drops (lid closed, Wi-Fi change)
//! and their recent output is replayed when Playdown reconnects.
//!
//! The explorer's files go over a second channel, `playdown-server fs`, and
//! drag-and-drop uploads over `playdown-server recv`: both serve one SSH
//! channel and exit with it.
//!
//! Protocol: SERVER_PROTOCOL.md in the Playdown repo.

#[cfg(not(unix))]
compile_error!("playdown-server runs on Linux and macOS only");

mod daemon;
mod files;
mod paths;
mod ring;

use std::io::{self, ErrorKind, Read, Write};
use std::net::Shutdown;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::process::{ExitCode, Stdio};
use std::time::{Duration, Instant};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// Bump when a change would break an older Playdown talking to this helper.
pub const PROTOCOL: u64 = 1;

const HELP: &str = "\
playdown-server - keeps Playdown's remote terminal sessions alive on this machine

USAGE: playdown-server <COMMAND>
  connect     Pipe stdin/stdout to the session daemon, starting it if needed
              (this is what Playdown runs over SSH)
  status      Show whether the daemon runs and its sessions
  stop        Close every session and stop the daemon
  fs          Serve Playdown's explorer on stdin/stdout (files, folders, search)
  recv        Receive an upload from Playdown on stdin
  --version   Print the version and protocol number

The daemon exits by itself once it has had no session and no client for a
while (PLAYDOWN_SERVER_IDLE_SECS, default 300). State lives in
~/.playdown/server/<hostname> (or PLAYDOWN_SERVER_DIR).
";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("connect") => connect(),
        Some("daemon") => daemon::run(),
        Some("status") => status(),
        Some("stop") => stop(),
        Some("fs") => files::serve(),
        Some("recv") => files::recv(),
        Some("--version" | "-V" | "version") => {
            println!("playdown-server {VERSION} (protocol {PROTOCOL})");
            ExitCode::SUCCESS
        }
        Some("--help" | "-h" | "help") | None => {
            print!("{HELP}");
            ExitCode::SUCCESS
        }
        Some(other) => {
            eprint!("unknown command: {other}\n\n{HELP}");
            ExitCode::from(2)
        }
    }
}

fn fail(msg: impl std::fmt::Display) -> ExitCode {
    eprintln!("playdown-server: {msg}");
    ExitCode::FAILURE
}

/// `connect`: reach the daemon (starting it if needed), then copy bytes both
/// ways until either side closes.
fn connect() -> ExitCode {
    let dir = match paths::base_dir() {
        Ok(d) => d,
        Err(e) => return fail(e),
    };
    link_agent(&dir);
    let stream = match open_or_start(&dir) {
        Ok(s) => s,
        Err(e) => return fail(e),
    };
    pipe(stream);
    ExitCode::SUCCESS
}

/// Point `agent.sock` at this connection's forwarded SSH agent, if any, so
/// sessions (which outlive connections) reach the live one.
fn link_agent(dir: &Path) {
    let Some(agent) = std::env::var_os("SSH_AUTH_SOCK").filter(|a| Path::new(a).exists()) else {
        return;
    };
    let tmp = dir.join(format!("{}.{}", paths::AGENT, std::process::id()));
    let _ = std::fs::remove_file(&tmp);
    if std::os::unix::fs::symlink(&agent, &tmp).is_ok()
        && std::fs::rename(&tmp, dir.join(paths::AGENT)).is_err()
    {
        let _ = std::fs::remove_file(&tmp);
    }
}

fn open_or_start(dir: &Path) -> io::Result<UnixStream> {
    let sock = dir.join(paths::SOCKET);
    if let Ok(s) = UnixStream::connect(&sock) {
        return Ok(s);
    }
    let start = Instant::now();
    let mut last_spawn: Option<Instant> = None;
    loop {
        // Spawn again now and then: a daemon that was just shutting down
        // (idle) still holds the lock, so the first spawn may bow out.
        if last_spawn.is_none_or(|t| t.elapsed() > Duration::from_secs(1)) {
            spawn_daemon(dir)?;
            last_spawn = Some(Instant::now());
        }
        std::thread::sleep(Duration::from_millis(25));
        match UnixStream::connect(&sock) {
            Ok(s) => return Ok(s),
            // A daemon that is stopping holds the lock for up to ~5 s.
            Err(e) if start.elapsed() > Duration::from_secs(10) => {
                return Err(io::Error::new(
                    e.kind(),
                    format!(
                        "the session daemon did not start ({e}); see {}",
                        dir.join(paths::LOG).display()
                    ),
                ))
            }
            Err(_) => {}
        }
    }
}

fn spawn_daemon(dir: &Path) -> io::Result<()> {
    use std::os::unix::process::CommandExt;
    let log = paths::open_log(dir)?;
    let mut cmd = std::process::Command::new(std::env::current_exe()?);
    cmd.arg("daemon")
        // Not the SSH channel's pipes: holding those would keep the SSH
        // session open after `connect` exits.
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(log)
        .current_dir(paths::home().unwrap_or_else(|_| "/".into()));
    // Its own session: no controlling terminal, and nothing that tears down
    // the SSH session's processes reaches it.
    unsafe {
        cmd.pre_exec(|| {
            if libc::setsid() == -1 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        });
    }
    let mut child = cmd.spawn()?;
    // Reap it if it exits while we're still here (another daemon already
    // held the lock). If it outlives us, init adopts and reaps it.
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

fn pipe(stream: UnixStream) {
    let mut to_daemon = match stream.try_clone() {
        Ok(s) => s,
        Err(_) => return,
    };
    std::thread::spawn(move || {
        let mut stdin = io::stdin().lock();
        let mut buf = vec![0u8; 64 * 1024];
        loop {
            match stdin.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    if to_daemon.write_all(&buf[..n]).is_err() {
                        break;
                    }
                }
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(_) => break,
            }
        }
        // SSH went away (or Playdown closed the channel): tell the daemon this
        // client is gone. It closes its side, which ends the loop below.
        let _ = to_daemon.shutdown(Shutdown::Write);
    });
    let mut from_daemon = stream;
    let mut out = io::stdout().lock();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        match from_daemon.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                if out.write_all(&buf[..n]).and_then(|_| out.flush()).is_err() {
                    break;
                }
            }
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            Err(_) => break,
        }
    }
}

/// Connect to a daemon that is already running (never starts one).
fn running(dir: &Path) -> Option<UnixStream> {
    let s = UnixStream::connect(dir.join(paths::SOCKET)).ok()?;
    let _ = s.set_read_timeout(Some(Duration::from_secs(10)));
    Some(s)
}

/// Send one request line and read reply lines until `done` says stop.
fn ask(
    mut s: &UnixStream,
    req: &str,
    mut done: impl FnMut(&serde_json::Value) -> bool,
) -> io::Result<()> {
    s.write_all(req.as_bytes())?;
    s.write_all(b"\n")?;
    let mut lines = io::BufReader::new(s);
    let mut line = String::new();
    loop {
        line.clear();
        if io::BufRead::read_line(&mut lines, &mut line)? == 0 {
            return Ok(());
        }
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&line) {
            if done(&v) {
                return Ok(());
            }
        }
    }
}

fn status() -> ExitCode {
    let dir = match paths::base_dir() {
        Ok(d) => d,
        Err(e) => return fail(e),
    };
    let Some(s) = running(&dir) else {
        println!("not running");
        return ExitCode::from(3);
    };
    let mut hello = serde_json::Value::Null;
    let mut sessions = Vec::new();
    let r = ask(
        &s,
        r#"{"op":"hello","v":1,"name":"playdown-server status"}"#,
        |v| {
            if v["ev"] != "hello" {
                return false; // live output from a session, not our reply
            }
            hello = v.clone();
            true
        },
    )
    .and_then(|_| {
        ask(&s, r#"{"op":"sessions"}"#, |v| {
            if v["ev"] == "sessions" {
                sessions = v["sessions"].as_array().cloned().unwrap_or_default();
                true
            } else {
                false
            }
        })
    });
    if let Err(e) = r {
        return fail(e);
    }
    println!(
        "running: pid {}, version {}, protocol {}, {} session(s)",
        hello["pid"],
        hello["version"].as_str().unwrap_or("?"),
        hello["v"],
        sessions.len()
    );
    for s in sessions {
        println!(
            "  {}  pid {}  {}",
            s["id"].as_str().unwrap_or("?"),
            s["pid"],
            s["cwd"].as_str().unwrap_or("")
        );
    }
    ExitCode::SUCCESS
}

fn stop() -> ExitCode {
    let dir = match paths::base_dir() {
        Ok(d) => d,
        Err(e) => return fail(e),
    };
    let Some(s) = running(&dir) else {
        println!("not running");
        return ExitCode::SUCCESS;
    };
    // The daemon answers `bye`, closes every session, then exits; wait for
    // the socket to close so "stopped" means stopped.
    let _ = s.set_read_timeout(Some(Duration::from_secs(15)));
    if let Err(e) = ask(&s, r#"{"op":"shutdown"}"#, |_| false) {
        return fail(e);
    }
    println!("stopped");
    ExitCode::SUCCESS
}
