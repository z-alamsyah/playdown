//! Programs that the engine runs for an answer, such as git: found where people
//! have them, ended when they take too long, and never left behind.

use std::collections::HashMap;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::pin;
use std::process::Stdio;
use std::sync::Mutex;
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::process::{Child, Command};
use tokio::sync::watch;

/// The most that is kept of what a program complains about: the end of it, which
/// says what went wrong.
const COMPLAINT: usize = 16 * 1024;
/// How long a program that is asked to end gets for it.
const GRACE: Duration = Duration::from_secs(2);
/// How long after its end those get that it left behind, and that still hold on
/// to what it would say.
const LEFT_BEHIND: Duration = Duration::from_secs(1);

pub const ALREADY: &str = "already running";
pub const STOPPED: &str = "stopped";

#[derive(Debug)]
pub struct Output {
    pub ok: bool,
    pub out: Vec<u8>,
    /// There was more than was asked for, and it was ended for that.
    pub cut: bool,
    /// Why not, in its own words.
    pub why: String,
}

impl Output {
    /// The last `lines` of what it complains about. Installers print pages.
    pub fn end_of_why(&self, lines: usize) -> String {
        let all: Vec<&str> = self.why.lines().filter(|l| !l.trim().is_empty()).collect();
        all[all.len().saturating_sub(lines)..].join("\n")
    }
}

pub fn is_runnable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

/// A program on the PATH, or in the usual places: launchd and systemd start the
/// engine with a short PATH, without what the person installed.
pub fn find(name: &str) -> Option<PathBuf> {
    // Only what was found: one that is installed later is noticed.
    static FOUND: Mutex<Option<HashMap<String, PathBuf>>> = Mutex::new(None);
    let mut found = FOUND.lock().unwrap();
    let found = found.get_or_insert_default();
    if let Some(path) = found.get(name).filter(|path| is_runnable(path)) {
        return Some(path.clone());
    }
    let mut folders: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|path| std::env::split_paths(&path).collect())
        .unwrap_or_default();
    let usual = [
        "/opt/homebrew/bin",
        "/usr/local/bin",
        "/home/linuxbrew/.linuxbrew/bin",
    ];
    folders.extend(usual.map(PathBuf::from));
    if let Some(person) = std::env::home_dir() {
        folders.push(person.join(".local/bin"));
        // Older ones of Claude Code are here, behind a shell alias.
        folders.push(person.join(".claude/local"));
    }
    let path = folders
        .into_iter()
        .filter(|folder| folder.is_absolute())
        .map(|folder| folder.join(name))
        .find(|path| is_runnable(path))?;
    found.insert(name.into(), path.clone());
    Some(path)
}

/// Run it to its end, for at most `most` bytes. `Err`: it did not start, or did
/// not end `within` this time, and is gone. It has nobody to ask.
pub async fn run(command: &mut Command, within: Duration, most: usize) -> Result<Output, String> {
    let mut child = start(command, Stdio::null())?;
    let ended = tokio::time::timeout(within, hear(&mut child, most))
        .await
        .unwrap_or_else(|_| Err(too_long(within)));
    if ended.is_err() {
        // Waited for, too: no zombie.
        let _ = child.kill().await;
    }
    ended
}

fn start(command: &mut Command, reads: Stdio) -> Result<Child, String> {
    command
        .stdin(reads)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| e.to_string())
}

pub fn too_long(within: Duration) -> String {
    format!("no answer within {} seconds", within.as_secs())
}

/// Everything that it says, and how it ended.
async fn hear(child: &mut Child, most: usize) -> Result<Output, String> {
    let (out, err) = (child.stdout.take(), child.stderr.take());
    // Ended as soon as there is too much, whatever it still has to say.
    let mut why = Vec::new();
    let (out, cut) = {
        let (mut out, mut err) = (pin!(up_to(out, most)), pin!(complaint(err)));
        let mut complained = false;
        loop {
            tokio::select! {
                (out, cut) = &mut out => {
                    if !cut && !complained {
                        why = err.await;
                    }
                    break (out, cut);
                }
                said = &mut err, if !complained => (why, complained) = (said, true),
            }
        }
    };
    if cut {
        let _ = child.start_kill();
    }
    let ended = child.wait().await.map_err(|e| e.to_string())?;
    let mut why = String::from_utf8_lossy(&why).trim().to_string();
    if why.is_empty() && !ended.success() {
        why = String::from_utf8_lossy(&out[out.len().saturating_sub(COMPLAINT)..])
            .trim()
            .to_string();
    }
    if why.is_empty() {
        why = format!("exited with {ended}");
    }
    Ok(Output {
        ok: ended.success(),
        out,
        cut,
        why,
    })
}

/// The first `most` bytes, and whether there were more.
async fn up_to(from: Option<impl AsyncRead + Unpin>, most: usize) -> (Vec<u8>, bool) {
    let mut kept = Vec::new();
    let Some(from) = from else {
        return (kept, false);
    };
    let _ = from.take(most as u64 + 1).read_to_end(&mut kept).await;
    let more = kept.len() > most;
    kept.truncate(most);
    (kept, more)
}

/// Read to its end, or the program would wait for someone to read on.
async fn complaint(from: Option<impl AsyncRead + Unpin>) -> Vec<u8> {
    let Some(mut from) = from else {
        return Vec::new();
    };
    let mut kept = Vec::new();
    while let Ok(1..) = from.read_buf(&mut kept).await {
        if kept.len() > 2 * COMPLAINT {
            kept.drain(..kept.len() - COMPLAINT);
        }
    }
    kept.drain(..kept.len().saturating_sub(COMPLAINT));
    kept
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum State {
    Idle,
    Running,
    /// Someone wants it to end.
    Stopping,
}

/// Work of which there is one at a time, and that can be stopped: programs that
/// run in a group of their own, so that what they start ends with them.
pub struct Job(watch::Sender<State>);

impl Default for Job {
    fn default() -> Job {
        Job(watch::Sender::new(State::Idle))
    }
}

/// The one that is at work.
pub struct Turn<'a>(&'a Job);

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        self.0 .0.send_replace(State::Idle);
    }
}

impl Job {
    pub fn is_running(&self) -> bool {
        *self.0.borrow() != State::Idle
    }

    fn take(&self) -> bool {
        self.0.send_if_modified(|state| {
            let free = *state == State::Idle;
            if free {
                *state = State::Running;
            }
            free
        })
    }

    /// `Err`: someone else is at it.
    pub fn begin(&self) -> Result<Turn<'_>, String> {
        self.take().then(|| Turn(self)).ok_or(ALREADY.into())
    }

    /// After whoever is at it now.
    pub async fn turn(&self) -> Turn<'_> {
        while !self.take() {
            self.until(State::Idle).await;
        }
        Turn(self)
    }

    async fn until(&self, state: State) {
        let mut now = self.0.subscribe();
        let _ = now.wait_for(|now| *now == state).await;
    }

    /// Ask whatever runs to end.
    pub fn stop(&self) {
        self.0.send_if_modified(|state| {
            let runs = *state == State::Running;
            if runs {
                *state = State::Stopping;
            }
            runs
        });
    }

    /// Stop whoever is at it, and those who wait for their turn.
    pub async fn end(&self) -> Turn<'_> {
        let mut now = self.0.subscribe();
        loop {
            self.stop();
            if self.take() {
                return Turn(self);
            }
            let _ = now.changed().await;
        }
    }

    /// Stop it, for good.
    pub async fn close(&self) {
        std::mem::forget(self.end().await);
    }
}

impl Turn<'_> {
    pub fn is_stopped(&self) -> bool {
        *self.0 .0.borrow() == State::Stopping
    }

    /// Like [`run`], until someone stops it.
    pub async fn run(
        &self,
        command: &mut Command,
        within: Duration,
        most: usize,
    ) -> Result<Output, String> {
        let child = start(command.process_group(0), Stdio::null())?;
        self.see_to(child, within, most).await
    }

    /// The same for one that reads this file.
    pub async fn run_on(
        &self,
        file: std::fs::File,
        command: &mut Command,
        within: Duration,
        most: usize,
    ) -> Result<Output, String> {
        let child = start(command.process_group(0), file.into())?;
        self.see_to(child, within, most).await
    }

    /// Work that is no program: until it is done, or someone stops it.
    pub async fn or_stopped<T>(
        &self,
        work: impl Future<Output = Result<T, String>>,
    ) -> Result<T, String> {
        tokio::select! {
            done = work => done,
            _ = self.0.until(State::Stopping) => Err(STOPPED.into()),
        }
    }

    /// The same for an interactive shell. It gets a session of its own: in the
    /// terminal that the engine may have been started from, it would stop and wait
    /// to be brought to the front.
    pub async fn run_shell(
        &self,
        command: &mut Command,
        within: Duration,
        most: usize,
    ) -> Result<Output, String> {
        crate::proc::before_fork();
        // SAFETY: a plain call that is allowed between fork and exec.
        unsafe {
            command.pre_exec(|| match libc::setsid() {
                -1 => Err(std::io::Error::last_os_error()),
                _ => Ok(()),
            });
        }
        self.see_to(start(command, Stdio::null())?, within, most)
            .await
    }

    /// `child` is the first of its group.
    async fn see_to(
        &self,
        mut child: Child,
        within: Duration,
        most: usize,
    ) -> Result<Output, String> {
        let group = child.id().unwrap_or_default() as libc::pid_t;
        let ended = tokio::select! {
            ended = hear(&mut child, most) => ended,
            _ = self.0.until(State::Stopping) => Err(STOPPED.into()),
            _ = tokio::time::sleep(within) => Err(too_long(within)),
            never = left_behind(group) => never,
        };
        if ended.is_err() {
            signal(group, libc::SIGTERM);
            let _ = tokio::time::timeout(GRACE, child.wait()).await;
            signal(group, libc::SIGKILL);
            let _ = child.wait().await;
        } else {
            signal(group, libc::SIGTERM);
        }
        ended
    }
}

/// End what a program has left behind when it ended: it keeps what the program
/// says from coming to an end.
async fn left_behind<T>(group: libc::pid_t) -> T {
    while !crate::proc::has_ended(group) {
        tokio::time::sleep(LEFT_BEHIND).await;
    }
    for how in [libc::SIGTERM, libc::SIGKILL] {
        tokio::time::sleep(LEFT_BEHIND).await;
        signal(group, how);
    }
    std::future::pending().await
}

fn signal(group: libc::pid_t, how: libc::c_int) {
    if group > 1 {
        // SAFETY: to a group that one of our programs is the first of.
        unsafe { libc::killpg(group, how) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sh(script: &str) -> Command {
        let mut command = Command::new("/bin/sh");
        command.args(["-c", script]);
        command
    }

    #[tokio::test]
    async fn a_program_is_run_to_its_end_and_not_beyond_what_it_may() {
        let second = Duration::from_secs(1);
        let said = run(&mut sh("echo out; echo why >&2; exit 3"), second, 100)
            .await
            .unwrap();
        assert_eq!(
            (said.ok, &said.out[..], &said.why[..]),
            (false, &b"out\n"[..], "why")
        );
        let said = run(&mut sh("read x; echo $?"), second, 100).await.unwrap();
        assert!(said.ok && said.out == b"1\n", "nobody types");
        let long =
            "i=0; while [ $i -lt 9000 ]; do echo line $i; i=$((i+1)); done >&2; echo; exit 1";
        let said = run(&mut sh(long), 5 * second, 100).await.unwrap();
        assert_eq!(said.end_of_why(2), "line 8998\nline 8999");
        assert!(said.why.len() <= COMPLAINT);
        let much = run(&mut sh("yes; echo no >&2"), second, 1000)
            .await
            .unwrap();
        // It may have ended by itself before it was told to.
        assert!(much.cut && much.out.len() == 1000);

        let place = std::env::temp_dir().join(format!("pde-tool-{}", std::process::id()));
        let long = format!("echo $$ > '{}'; sleep 30", place.display());
        let slow = run(&mut sh(&long), Duration::from_millis(300), 100).await;
        assert_eq!(slow.err().unwrap(), "no answer within 0 seconds");
        let pid = std::fs::read_to_string(&place).unwrap();
        // SAFETY: a plain question.
        let there = unsafe { libc::kill(pid.trim().parse().unwrap(), 0) } == 0;
        assert!(!there, "it is gone, and was waited for");
        std::fs::remove_file(place).unwrap();
        assert!(find("sh").is_some() && find("no-such-program-at-all").is_none());
    }

    #[tokio::test]
    async fn what_is_stopped_ends_with_all_that_it_started() {
        let minute = Duration::from_secs(60);
        let place = std::env::temp_dir().join(format!("pde-job-{}", std::process::id()));
        let _ = std::fs::remove_file(&place);
        let job = Job::default();
        assert!(!job.is_running());
        // Both of them do not end when they are asked to.
        let script = format!(
            "trap '' TERM; sh -c 'trap \"\" TERM; echo $$ > \"{0}\"; while :; do sleep 0.1; done' & wait",
            place.display()
        );
        let begun = std::time::Instant::now();
        let work = async {
            let turn = job.begin().unwrap();
            assert_eq!(job.begin().err().unwrap(), ALREADY);
            turn.run(&mut sh(&script), minute, 100).await
        };
        let stop = async {
            while std::fs::read_to_string(&place).map_or(true, |pid| pid.is_empty()) {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            assert!(job.is_running());
            job.end().await;
            assert!(!job.is_running());
        };
        let (ended, ()) = tokio::join!(work, stop);
        assert_eq!(ended.err().unwrap(), STOPPED);
        assert!(begun.elapsed() < Duration::from_secs(10));
        let pid = std::fs::read_to_string(&place).unwrap();
        let pid: libc::pid_t = pid.trim().parse().unwrap();
        // Its parent is gone: whoever takes it in has to notice.
        while !crate::proc::has_ended(pid) {
            assert!(begun.elapsed() < Duration::from_secs(10));
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        std::fs::remove_file(&place).unwrap();
    }

    #[tokio::test]
    async fn what_a_program_leaves_behind_does_not_hold_up_its_answer() {
        let begun = std::time::Instant::now();
        let job = Job::default();
        let turn = job.turn().await;
        // Still has the output of the program that started it.
        let mut left = sh("echo done; sleep 30 & exit 0");
        let said = turn.run(&mut left, Duration::from_secs(20), 100).await;
        assert!(said.is_ok_and(|said| said.ok && said.out == b"done\n"));
        assert!(begun.elapsed() < Duration::from_secs(5));
        drop(turn);
        // One after the other.
        let first = job.begin().unwrap();
        let (_, ()) = tokio::join!(job.turn(), async { drop(first) });
        assert!(!job.is_running());
    }
}
