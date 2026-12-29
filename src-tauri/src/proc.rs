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
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::{mpsc, Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

/// Only hits are cached: installing `gh` while Playdown runs must be noticed.
static FOUND: OnceLock<Mutex<HashMap<String, PathBuf>>> = OnceLock::new();

pub(crate) fn home() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
}

pub(crate) fn is_runnable(p: &std::path::Path) -> bool {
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
        // Older Claude Code installs live here, behind a shell alias.
        dirs.push(h.join(".claude/local"));
    }
    let hit = dirs
        .into_iter()
        .map(|d| d.join(&file))
        .find(|p| is_runnable(p))?;
    cache.lock().unwrap().insert(name.to_string(), hit.clone());
    Some(hit)
}

/// What a pipe delivers, read on a thread of its own. If a grandchild (a git
/// background job, say) keeps the pipe open after the child is gone, `take`
/// returns what came so far instead of hanging. The thread ends when the pipe
/// closes, and keeps nothing once `take` was called.
struct Collected {
    buf: Arc<Mutex<Option<Vec<u8>>>>,
    /// Never sent to: it disconnects at the end of the pipe.
    end: mpsc::Receiver<()>,
}

fn collect(mut pipe: impl Read + Send + 'static) -> Collected {
    let buf = Arc::new(Mutex::new(Some(Vec::new())));
    let (open, end) = mpsc::channel();
    let to = buf.clone();
    std::thread::spawn(move || {
        let _open: mpsc::Sender<()> = open;
        let mut chunk = [0u8; 16 * 1024];
        loop {
            match pipe.read(&mut chunk) {
                Ok(0) => break,
                Ok(n) => {
                    if let Some(b) = to.lock().unwrap().as_mut() {
                        b.extend_from_slice(&chunk[..n]);
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(_) => break,
            }
        }
    });
    Collected { buf, end }
}

impl Collected {
    fn take(self, until: Instant) -> Vec<u8> {
        let _ = self.end.recv_timeout(until.saturating_duration_since(Instant::now()));
        self.buf.lock().unwrap().take().unwrap_or_default()
    }
}

/// Run to completion or to the deadline. Never prompts: stdin is closed and
/// git/gh are told not to ask. Err = could not start, or timed out (killed
/// and reaped). A non-zero exit is NOT an error here: check `status`.
pub fn run(cmd: &mut Command, timeout: Duration) -> Result<Output, String> {
    no_prompts(cmd);
    run_inner(cmd, timeout, None)
}

/// Nobody would see a question from git or gh.
fn no_prompts(cmd: &mut Command) {
    cmd.env("GIT_TERMINAL_PROMPT", "0")
        .env("GH_PROMPT_DISABLED", "1")
        .env("GH_NO_UPDATE_NOTIFIER", "1")
        .env("NO_COLOR", "1");
}

/// A long job the user starts and can stop (an install, a download), one at
/// a time. It runs in its own process group, so stopping it, or Playdown
/// quitting, ends the helpers it started as well (brew runs curl, git and
/// ruby): nothing is left running behind the app.
pub struct Job {
    running: AtomicBool,
    stop: AtomicBool,
    /// Process group of the running child, 0 when none.
    pgid: AtomicI32,
}

impl Job {
    pub const fn new() -> Self {
        Job {
            running: AtomicBool::new(false),
            stop: AtomicBool::new(false),
            pgid: AtomicI32::new(0),
        }
    }

    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::Acquire)
    }

    /// Like `run`, but stoppable. Err("stopped") when `stop` ended it.
    pub fn run(&self, cmd: &mut Command, timeout: Duration) -> Result<Output, String> {
        no_prompts(cmd);
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            cmd.process_group(0);
        }
        self.run_grouped(cmd, timeout)
    }

    /// `run` for an interactive shell: its environment is left as it is, and
    /// it gets a session of its own. In the terminal Playdown may have been
    /// started from, it would stop and wait to be brought to the front.
    #[cfg(unix)]
    pub fn run_shell(&self, cmd: &mut Command, timeout: Duration) -> Result<Output, String> {
        use std::os::unix::process::CommandExt;
        // SAFETY: setsid is a plain syscall, safe between fork and exec. The
        // new session's process group is the child's own, as in `run`.
        unsafe {
            cmd.pre_exec(|| {
                if libc::setsid() < 0 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            });
        }
        self.run_grouped(cmd, timeout)
    }

    /// `cmd` must start in a process group of its own.
    fn run_grouped(&self, cmd: &mut Command, timeout: Duration) -> Result<Output, String> {
        if self.running.swap(true, Ordering::AcqRel) {
            return Err("already running".into());
        }
        self.stop.store(false, Ordering::Release);
        let out = run_inner(cmd, timeout, Some(self));
        self.pgid.store(0, Ordering::Release);
        self.running.store(false, Ordering::Release);
        out
    }

    /// Ask the running child (and its group) to end now. Safe to call when
    /// nothing runs, and from the app's exit handler: the signal is sent
    /// right here, not left to the waiting thread.
    pub fn stop(&self) {
        self.stop.store(true, Ordering::Release);
        signal_group(self.pgid.load(Ordering::Acquire), false);
    }

    /// `stop` for a child that ignores a polite request (an interactive shell).
    #[cfg(unix)]
    pub fn kill(&self) {
        self.stop.store(true, Ordering::Release);
        signal_group(self.pgid.load(Ordering::Acquire), true);
    }
}

impl Default for Job {
    fn default() -> Self {
        Self::new()
    }
}

/// SIGTERM (or SIGKILL with `hard`) to a whole process group.
pub(crate) fn signal_group(pgid: i32, hard: bool) {
    #[cfg(unix)]
    if pgid > 0 {
        let sig = if hard { libc::SIGKILL } else { libc::SIGTERM };
        // SAFETY: plain syscall on a group id we created; errors (group
        // already gone) are fine to ignore.
        unsafe {
            libc::killpg(pgid, sig);
        }
    }
    #[cfg(not(unix))]
    let _ = (pgid, hard);
}

/// Is anything in a process group still running?
fn group_alive(pgid: i32) -> bool {
    // SAFETY: signal 0 only probes the group.
    #[cfg(unix)]
    return pgid > 0 && unsafe { libc::killpg(pgid, 0) == 0 };
    #[cfg(not(unix))]
    {
        let _ = pgid;
        false
    }
}

fn run_inner(cmd: &mut Command, timeout: Duration, job: Option<&Job>) -> Result<Output, String> {
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        // No console window flashing up from a GUI app.
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let mut child = cmd.spawn().map_err(|e| e.to_string())?;
    if let Some(j) = job {
        // The group id is the child's pid (see Job::run and run_shell).
        j.pgid.store(child.id() as i32, Ordering::Release);
    }
    // Ends the child: the whole group for a job (a polite SIGTERM, then
    // SIGKILL if it lingers), the child alone otherwise; always reaped.
    let end = |child: &mut std::process::Child| {
        if let Some(j) = job {
            let pgid = j.pgid.load(Ordering::Acquire);
            signal_group(pgid, false);
            let give_up = Instant::now() + Duration::from_secs(2);
            while Instant::now() < give_up && matches!(child.try_wait(), Ok(None)) {
                std::thread::sleep(Duration::from_millis(20));
            }
            signal_group(pgid, true);
        }
        let _ = child.kill();
        let _ = child.wait();
    };
    // Read both pipes while waiting: a child that fills a pipe buffer would
    // otherwise block forever.
    let out = child.stdout.take().map(collect);
    let err = child.stderr.take().map(collect);

    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s,
            Ok(None) if job.is_some_and(|j| j.stop.load(Ordering::Acquire)) => {
                end(&mut child);
                return Err("stopped".to_string());
            }
            Ok(None) if Instant::now() >= deadline => {
                end(&mut child);
                return Err("timed out".to_string());
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(20)),
            Err(e) => {
                end(&mut child);
                return Err(e.to_string());
            }
        }
    };
    if let Some(j) = job {
        // What the child left in its group (a helper it did not wait for) goes
        // with it: it gets a second to finish by itself, one more after a polite
        // request, and is then ended.
        let pgid = j.pgid.load(Ordering::Acquire);
        let wait = |stoppable: bool| {
            let give_up = Instant::now() + Duration::from_secs(1);
            while group_alive(pgid)
                && Instant::now() < give_up
                && !(stoppable && j.stop.load(Ordering::Acquire))
            {
                std::thread::sleep(Duration::from_millis(10));
            }
            group_alive(pgid)
        };
        if wait(true) {
            signal_group(pgid, false);
            if wait(false) {
                signal_group(pgid, true);
            }
        }
        // stop() signals the group itself, so the child may be gone before
        // the loop saw the request: that is still a stop, not a result.
        if j.stop.load(Ordering::Acquire) {
            return Err("stopped".to_string());
        }
    }
    let until = Instant::now() + Duration::from_secs(2);
    let grab = |c: Option<Collected>| c.map(|c| c.take(until)).unwrap_or_default();
    Ok(Output {
        status,
        stdout: grab(out),
        stderr: grab(err),
    })
}

/// stderr (or stdout when stderr is empty), trimmed: the message to show.
/// Installers print pages; the end says what went wrong.
pub fn last_lines(text: &str, n: usize) -> String {
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    lines[lines.len().saturating_sub(n)..].join("\n")
}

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

    #[test]
    fn last_lines_keeps_the_end_of_a_long_log() {
        let log = "==> Fetching\n\nline 1\nline 2\nError: no space left\n";
        assert_eq!(last_lines(log, 2), "line 2\nError: no space left");
        assert_eq!(last_lines("one", 4), "one");
        assert_eq!(last_lines("", 4), "");
    }

    /// Links and files are opened by a library of the opener plugin. Up to
    /// 5.3 it left one zombie behind for each of them, until the app quit.
    #[cfg(target_os = "macos")]
    #[test]
    fn opening_a_link_leaves_no_zombie() {
        for _ in 0..3 {
            // Not there, so nothing comes up on the screen.
            let _ = tauri_plugin_opener::open_url("/nonexistent/playdown-test", None::<&str>);
        }
        let me = std::process::id().to_string();
        let zombies = || {
            let out = Command::new("ps").args(["-axo", "ppid=,stat="]).output().unwrap();
            String::from_utf8_lossy(&out.stdout)
                .lines()
                .filter(|l| {
                    let mut f = l.split_whitespace();
                    f.next() == Some(&me) && f.next().is_some_and(|s| s.starts_with('Z'))
                })
                .count()
        };
        // A child another test is about to reap may show for a moment.
        let give_up = Instant::now() + Duration::from_secs(5);
        while zombies() > 0 {
            assert!(Instant::now() < give_up, "{} zombies left", zombies());
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    #[test]
    fn a_stopped_job_ends_its_whole_group() {
        static JOB: Job = Job::new();
        let dir = std::env::temp_dir().join(format!("pd-job-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let pidfile = dir.join("grandchild.pid");
        // The child starts a grandchild (like brew starting curl) and waits.
        let script = format!("sleep 30 & echo $! > {}; wait", pidfile.display());
        let t = std::thread::spawn(move || JOB.run(&mut sh(&script), Duration::from_secs(20)));
        let start = Instant::now();
        while !pidfile.exists() && start.elapsed() < Duration::from_secs(5) {
            std::thread::sleep(Duration::from_millis(20));
        }
        std::thread::sleep(Duration::from_millis(100));
        assert!(JOB.is_running());
        assert_eq!(
            JOB.run(&mut sh("true"), Duration::from_secs(1))
                .unwrap_err(),
            "already running"
        );
        JOB.stop();
        assert_eq!(t.join().unwrap().unwrap_err(), "stopped");
        assert!(start.elapsed() < Duration::from_secs(10));
        assert!(!JOB.is_running());
        let pid: i32 = std::fs::read_to_string(&pidfile)
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        // SAFETY: signal 0 only checks whether the process exists.
        let alive = unsafe { libc::kill(pid, 0) } == 0;
        assert!(!alive, "grandchild still running");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_helper_left_behind_may_clean_up_before_it_is_ended() {
        let dir = std::env::temp_dir().join(format!("pd-left-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (ready, clean) = (dir.join("ready"), dir.join("clean"));
        // The child is done as soon as its helper listens.
        let script = format!(
            "(trap 'echo x > {c}; exit' TERM; echo x > {r}; while :; do sleep 0.05; done) >/dev/null 2>&1 & while [ ! -f {r} ]; do sleep 0.02; done; echo hi",
            r = ready.display(),
            c = clean.display()
        );
        let o = Job::new().run(&mut sh(&script), Duration::from_secs(10)).unwrap();
        assert_eq!(String::from_utf8_lossy(&o.stdout).trim(), "hi");
        assert!(clean.exists(), "killed without a warning");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_helper_left_behind_may_finish_by_itself() {
        let dir = std::env::temp_dir().join(format!("pd-finish-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("cache");
        // Like a shell file that refreshes a cache in the background.
        let script = format!("(sleep 0.3; echo whole) > {} 2>/dev/null &", file.display());
        Job::new().run(&mut sh(&script), Duration::from_secs(10)).unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "whole\n");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A program in a session of its own is not in the group, and may hold
    /// the pipe for as long as it likes.
    #[test]
    fn what_was_read_counts_even_if_the_pipe_stays_open() {
        let mut c = Command::new("/usr/bin/perl");
        if !std::path::Path::new("/usr/bin/perl").exists() {
            return;
        }
        c.arg("-e").arg("$|=1; print 'all of it'; if (!fork) { use POSIX; POSIX::setsid(); sleep 5; }");
        let start = Instant::now();
        let o = Job::new().run(&mut c, Duration::from_secs(10)).unwrap();
        assert_eq!(String::from_utf8_lossy(&o.stdout), "all of it");
        assert!(start.elapsed() < Duration::from_millis(4500), "{:?}", start.elapsed());
    }

    #[test]
    fn a_job_runs_again_after_it_finishes() {
        let job = Job::new();
        let o = job.run(&mut sh("echo hi"), Duration::from_secs(5)).unwrap();
        assert_eq!(String::from_utf8_lossy(&o.stdout).trim(), "hi");
        let o = job.run(&mut sh("exit 2"), Duration::from_secs(5)).unwrap();
        assert_eq!(o.status.code(), Some(2));
    }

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
