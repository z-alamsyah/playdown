//! Run helper programs (git, gh) without hanging and without leaving zombies.
//!
//! Every child is reaped: `try_wait` sees it exit, or the deadline passes and
//! it is killed and then waited for. Nothing here keeps a process or a thread
//! around after the call returns, except a reader thread whose pipe a stray
//! grandchild still holds open (see `collect`).

use std::collections::HashMap;
use std::io::Read;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};
use std::sync::{mpsc, Mutex, OnceLock};
use std::time::{Duration, Instant};

/// Only hits are cached: installing `gh` while Playdown runs must be noticed.
static FOUND: OnceLock<Mutex<HashMap<String, PathBuf>>> = OnceLock::new();

pub(crate) fn home() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
}

fn is_runnable(p: &std::path::Path) -> bool {
    let Ok(meta) = std::fs::metadata(p) else {
        return false;
    };
    if !meta.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        meta.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        true
    }
}

/// Find a program on PATH, then in the usual install places. A GUI app on
/// macOS inherits only launchd's minimal PATH, so /opt/homebrew/bin (where
/// `gh` lives) is not on it.
pub fn find_tool(name: &str) -> Option<PathBuf> {
    let cache = FOUND.get_or_init(Default::default);
    if let Some(p) = cache.lock().unwrap().get(name) {
        return Some(p.clone());
    }
    let file = if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_string()
    };
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    dirs.extend(
        [
            "/opt/homebrew/bin",
            "/usr/local/bin",
            "/home/linuxbrew/.linuxbrew/bin",
        ]
        .iter()
        .map(PathBuf::from),
    );
    if let Some(h) = home() {
        dirs.push(h.join(".local/bin"));
    }
    let hit = dirs
        .into_iter()
        .map(|d| d.join(&file))
        .find(|p| is_runnable(p))?;
    cache.lock().unwrap().insert(name.to_string(), hit.clone());
    Some(hit)
}

/// Read a pipe to the end on its own thread. If a grandchild (a git
/// background job, say) keeps the pipe open after the child is gone, give up
/// after a moment instead of hanging; the thread ends when the pipe closes.
fn collect(mut pipe: impl Read + Send + 'static) -> mpsc::Receiver<Vec<u8>> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = pipe.read_to_end(&mut buf);
        let _ = tx.send(buf);
    });
    rx
}

/// Run to completion or to the deadline. Never prompts: stdin is closed and
/// git/gh are told not to ask. Err = could not start, or timed out (killed
/// and reaped). A non-zero exit is NOT an error here: check `status`.
pub fn run(cmd: &mut Command, timeout: Duration) -> Result<Output, String> {
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GH_PROMPT_DISABLED", "1")
        .env("GH_NO_UPDATE_NOTIFIER", "1")
        .env("NO_COLOR", "1");
    #[cfg(windows)]
    {
        // No console window flashing up from a GUI app.
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let mut child = cmd.spawn().map_err(|e| e.to_string())?;
    // Read both pipes while waiting: a child that fills a pipe buffer would
    // otherwise block forever.
    let out = child.stdout.take().map(collect);
    let err = child.stderr.take().map(collect);

    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s,
            Ok(None) if Instant::now() >= deadline => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("timed out".to_string());
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(20)),
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(e.to_string());
            }
        }
    };
    let grab = |rx: Option<mpsc::Receiver<Vec<u8>>>| {
        rx.and_then(|r| r.recv_timeout(Duration::from_secs(2)).ok())
            .unwrap_or_default()
    };
    Ok(Output {
        status,
        stdout: grab(out),
        stderr: grab(err),
    })
}

/// stderr (or stdout when stderr is empty), trimmed: the message to show.
pub fn failure_text(o: &Output) -> String {
    let err = String::from_utf8_lossy(&o.stderr).trim().to_string();
    if !err.is_empty() {
        return err;
    }
    let out = String::from_utf8_lossy(&o.stdout).trim().to_string();
    if out.is_empty() {
        format!("exited with {}", o.status)
    } else {
        out
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    fn sh(script: &str) -> Command {
        let mut c = Command::new("sh");
        c.arg("-c").arg(script);
        c
    }

    #[test]
    fn captures_output_and_exit_status() {
        let o = run(
            &mut sh("echo out; echo err 1>&2; exit 3"),
            Duration::from_secs(5),
        )
        .unwrap();
        assert_eq!(o.status.code(), Some(3));
        assert_eq!(String::from_utf8_lossy(&o.stdout).trim(), "out");
        assert_eq!(failure_text(&o), "err");
    }

    #[test]
    fn large_output_does_not_block_the_child() {
        // 1 MB, far past a pipe buffer: only works if both pipes are drained.
        // awk, not head: `head` is not always the coreutils one.
        let o = run(
            &mut sh("awk 'BEGIN { for (i = 0; i < 100000; i++) print \"012345678\" }'"),
            Duration::from_secs(10),
        )
        .unwrap();
        assert_eq!(o.stdout.len(), 1_000_000);
    }

    #[test]
    fn a_slow_child_is_killed_and_reaped() {
        let started = Instant::now();
        let r = run(&mut sh("sleep 30"), Duration::from_millis(300));
        assert_eq!(r.unwrap_err(), "timed out");
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "did not stop at the deadline"
        );
    }

    #[test]
    fn stdin_is_closed_so_nothing_waits_for_input() {
        let o = run(&mut sh("cat"), Duration::from_secs(5)).unwrap();
        assert!(o.status.success());
        assert!(o.stdout.is_empty());
    }

    #[test]
    fn a_missing_program_is_an_error_not_a_panic() {
        assert!(run(
            &mut Command::new("definitely-not-a-real-program-xyz"),
            Duration::from_secs(1)
        )
        .is_err());
        assert!(find_tool("definitely-not-a-real-program-xyz").is_none());
    }

    #[test]
    fn finds_a_tool_that_exists() {
        assert!(find_tool("sh").is_some());
    }
}
