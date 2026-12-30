//! One Claude Code process: started as a terminal would start it, spoken to in
//! lines of JSON (as the Agent SDK of Claude does it), and ended with all that it
//! has started.

use super::env::{self, Vars};
use super::talk::{Piece, Start, NOT_FOUND};
use crate::proc;
use crate::procs::{self, Who};
use crate::term::NOT_PASSED_ON;
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use std::os::unix::process::ExitStatusExt;
use std::path::Path;
use std::process::Stdio;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};
use tokio::sync::{mpsc, Semaphore, SemaphorePermit};
use tokio::task::JoinHandle;
use tokio::time::Instant;

/// How long it gets to end by itself.
const GRACE: Duration = Duration::from_millis(1500);
/// How long what it said last may take to come, once it has ended.
const LAST_WORDS: Duration = Duration::from_millis(500);
/// Of what it complains about, the end.
const COMPLAINT: usize = 8 * 1024;
/// A line that is longer has a picture in it, or a whole file.
const LONG_LINE: usize = 256 * 1024;
/// One that is longer still is passed over.
const LONGEST_LINE: usize = 16 << 20;
/// Of a file at once, in whole groups of three bytes.
const PART: usize = 48 * 1024;

/// All long lines together, of all chats.
static ROOM: Semaphore = Semaphore::const_new(LONGEST_LINE);

/// Added to the system prompt of every chat: a client turns a path in an answer
/// into a link that opens the file, which only works for a full one.
const PATH_HINT: &str = "When you mention a file or folder on this computer, always write its full absolute path, for example /Users/name/project/src/app.ts, never a path relative to the working directory, so the chat can open it. If the file is in a git worktree, give the worktree path.";

/// The IDs that Claude Code gives a conversation and its lines.
pub fn is_uuid(id: &str) -> bool {
    id.len() == 36 && id.bytes().all(|c| c.is_ascii_hexdigit() || c == b'-')
}

/// The same that the Agent SDK of Claude says.
fn words(start: &Start) -> Vec<&str> {
    let mut words = vec![
        "-p",
        "--output-format",
        "stream-json",
        "--verbose",
        "--input-format",
        "stream-json",
        "--include-partial-messages",
        "--permission-prompt-tool=stdio",
        // It still starts in the mode that was asked for. Without this one it
        // refuses to change to "Bypass permissions" later.
        "--allow-dangerously-skip-permissions",
        "--append-system-prompt",
        PATH_HINT,
    ];
    let good = |id: &&String| is_uuid(id);
    if let Some(id) = start.resume.as_ref().filter(good) {
        words.extend(["--resume", id]);
        // `--resume-session-at` is not in `claude --help` (as of 2.1.355): when
        // forks fail after an update of Claude Code, look here first.
        if let Some(at) = start.fork_at.as_ref().filter(good) {
            words.extend(["--fork-session", "--resume-session-at", at]);
        }
    }
    let word = |word: &&String| super::ops::is_model(word);
    if let Some(model) = start.model.as_ref().filter(word) {
        words.extend(["--model", model]);
    }
    if let Some(mode) = start.mode.as_ref().filter(word) {
        words.extend(["--permission-mode", mode]);
    }
    if let Some(effort) = start.effort.as_ref().filter(word) {
        words.extend(["--effort", effort]);
    }
    words
}

/// What it says, line by line.
struct Lines<R> {
    from: R,
    line: Vec<u8>,
    /// `line` was taken.
    taken: bool,
    /// The rest of this one is passed over.
    skips: bool,
    room: Option<SemaphorePermit<'static>>,
}

impl<R: AsyncBufRead + Unpin> Lines<R> {
    fn new(from: R) -> Lines<R> {
        Lines {
            from,
            line: Vec::new(),
            taken: false,
            skips: false,
            room: None,
        }
    }

    /// `None`: there are no more. Nothing is lost when it is not waited for to the
    /// end.
    async fn next(&mut self) -> Option<&[u8]> {
        if std::mem::take(&mut self.taken) {
            self.line.clear();
            self.line.shrink_to(LONG_LINE);
            self.room = None;
        }
        loop {
            if self.line.len() > LONG_LINE && self.room.is_none() {
                self.room = ROOM.acquire_many(LONGEST_LINE as u32).await.ok();
            }
            let data = match self.from.fill_buf().await {
                Ok(data) if !data.is_empty() => data,
                // Its end, or it cannot be read any more.
                _ if self.line.is_empty() || self.skips => return None,
                _ => {
                    self.taken = true;
                    return Some(&self.line);
                }
            };
            let end = memchr::memchr(b'\n', data);
            let part = &data[..end.unwrap_or(data.len())];
            self.skips |= self.line.len() + part.len() > LONGEST_LINE;
            if !self.skips {
                self.line.extend_from_slice(part);
            }
            let read = part.len() + usize::from(end.is_some());
            self.from.consume(read);
            if end.is_some() {
                self.taken = true;
                if !std::mem::take(&mut self.skips) && !self.line.trim_ascii().is_empty() {
                    return Some(&self.line);
                }
                (self.taken, self.room) = (false, None);
                self.line.clear();
                self.line.shrink_to(LONG_LINE);
            }
        }
    }
}

pub struct Claude {
    child: Child,
    /// Also the number of its group.
    pub leader: libc::pid_t,
    said: Lines<BufReader<ChildStdout>>,
    to_write: mpsc::UnboundedSender<Vec<Piece>>,
    writing: JoinHandle<()>,
    complaint: Arc<Mutex<Vec<u8>>>,
    complaining: JoinHandle<()>,
    ended: Option<Instant>,
}

/// `Err`: why it did not start, for the person.
pub fn start(start: &Start, folder: &Path, vars: Option<&Vars>) -> Result<Claude, String> {
    if !folder.is_dir() {
        return Err(format!("Folder not found: {}", folder.display()));
    }
    let program = env::find(vars, "claude").ok_or(NOT_FOUND)?;
    let mut command = Command::new(program);
    if let Some(vars) = vars {
        command.envs(vars.iter().map(|(key, value)| (key, value)));
    }
    for name in NOT_PASSED_ON {
        command.env_remove(name);
    }
    // Not from the engine's own environment: see `env.rs`.
    let said = |name: &str| vars.is_some_and(|vars| vars.iter().any(|(key, _)| key == name));
    if !said("ANTHROPIC_API_KEY") {
        command.env_remove("ANTHROPIC_API_KEY");
    }
    // Without it `-p` leaves out the tools for artifacts. Not in the docs (as of
    // 2.1.358): when artifacts are missing after an update, look here first.
    let artifacts = "CLAUDE_CODE_ARTIFACT";
    if !said(artifacts) && std::env::var_os(artifacts).is_none() {
        command.env(artifacts, "1");
    }
    command
        .args(words(start))
        .current_dir(folder)
        // As a shell has it: hooks and settings of MCP servers may use it.
        .env("PWD", folder);
    Claude::of(command).map_err(|e| format!("Could not start Claude Code: {e}"))
}

impl Claude {
    fn of(mut command: Command) -> std::io::Result<Claude> {
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .process_group(0)
            .kill_on_drop(true)
            .spawn()?;
        let leader = child.id().unwrap_or_default() as libc::pid_t;
        let (stdin, stdout) = (child.stdin.take(), child.stdout.take());
        let stderr = child.stderr.take();
        let piped = "it was started with pipes";
        let (to_write, lines) = mpsc::unbounded_channel();
        let complaint = Arc::new(Mutex::new(Vec::new()));
        let kept = complaint.clone();
        let mut stderr = stderr.expect(piped);
        Ok(Claude {
            child,
            leader,
            said: Lines::new(BufReader::with_capacity(64 * 1024, stdout.expect(piped))),
            to_write,
            ended: None,
            writing: tokio::spawn(write(stdin.expect(piped), lines)),
            complaint,
            complaining: tokio::spawn(async move {
                let mut part = [0; 4096];
                while let Ok(n @ 1..) = stderr.read(&mut part).await {
                    let mut kept = kept.lock().unwrap();
                    kept.extend_from_slice(&part[..n]);
                    let more = kept.len().saturating_sub(COMPLAINT);
                    kept.drain(..more);
                }
            }),
        })
    }

    /// Never waits. What cannot be written is lost with the process.
    pub fn write(&self, line: Vec<Piece>) {
        let _ = self.to_write.send(line);
    }

    /// The next line. `None`: it has ended, or says nothing more. Nothing is lost
    /// when it is not waited for to the end.
    pub async fn next(&mut self) -> Option<&[u8]> {
        // What it started may keep its output open for ever, and write there.
        if self.ended.is_some_and(|at| at.elapsed() > LAST_WORDS) {
            return None;
        }
        let ended = async {
            let _ = self.child.wait().await;
            let at = *self.ended.get_or_insert_with(Instant::now);
            tokio::time::sleep_until(at + LAST_WORDS).await;
        };
        tokio::select! {
            biased;
            line = self.said.next() => line,
            _ = ended => None,
        }
    }

    /// End it, and what it has started. How it ended, and what it complained about.
    pub async fn end(mut self) -> (Option<i32>, String) {
        // It ends by itself when there is nothing more to read, if it is not busy.
        self.writing.abort();
        let family = below(self.leader);
        self.tell(libc::SIGTERM);
        let give_up = Instant::now() + GRACE;
        let mut how = None;
        while Instant::now() < give_up {
            how = how.or(self.child.try_wait().ok().flatten());
            if how.is_some() && !self.tell(0) && left(&family).is_empty() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        // The number of the group is not another's as long as one of it is there.
        self.tell(libc::SIGKILL);
        proc::tell(&left(&family), libc::SIGKILL);
        if how.is_none() {
            how = self.child.wait().await.ok();
        }
        // One that has left the group may still have its end of the pipe.
        let _ = tokio::time::timeout(LAST_WORDS, &mut self.complaining).await;
        self.complaining.abort();
        let complaint = String::from_utf8_lossy(&self.complaint.lock().unwrap()).into_owned();
        let code = how.and_then(|how| how.code().or(how.signal().map(|n| 128 + n)));
        (code, complaint)
    }

    /// `false`: there is none of its group.
    fn tell(&self, signal: libc::c_int) -> bool {
        // SAFETY: to a group that began with our own process.
        self.leader > 1 && unsafe { libc::killpg(self.leader, signal) == 0 }
    }
}

/// All that a process has started, and what those have. The commands that Claude
/// runs are in groups of their own.
fn below(leader: libc::pid_t) -> Vec<Who> {
    let all = procs::kin();
    let (mut found, mut at) = (vec![leader], 0);
    let mut family = Vec::new();
    while let Some(parent) = found.get(at).copied() {
        let children = all.iter().filter(|one| one.parent == parent);
        for child in children
            .filter(|child| !found.contains(&child.who.0))
            .copied()
            .collect::<Vec<_>>()
        {
            found.push(child.who.0);
            family.push(child.who);
        }
        at += 1;
    }
    family
}

/// Those of them that are still there.
fn left(family: &[Who]) -> Vec<libc::pid_t> {
    let there = |who: &&Who| {
        !proc::has_ended(who.0)
            && procs::one(who.0).is_some_and(|(now, _)| who.1 == 0 || now == **who)
    };
    family.iter().filter(there).map(|who| who.0).collect()
}

async fn write(mut to: ChildStdin, mut lines: mpsc::UnboundedReceiver<Vec<Piece>>) {
    while let Some(line) = lines.recv().await {
        for piece in line {
            let done = match piece {
                Piece::Text(text) => to.write_all(text.as_bytes()).await,
                Piece::File(path) => file(&path, &mut to).await,
            };
            if done.is_err() {
                return;
            }
        }
        if to.write_all(b"\n").await.is_err() || to.flush().await.is_err() {
            return;
        }
    }
}

/// A file in base64. One that is gone is an empty one.
async fn file(path: &Path, to: &mut ChildStdin) -> std::io::Result<()> {
    let Ok(mut from) = tokio::fs::File::open(path).await else {
        return Ok(());
    };
    let mut part = Vec::with_capacity(PART);
    loop {
        part.clear();
        let read = (&mut from).take(PART as u64).read_to_end(&mut part).await;
        if !matches!(read, Ok(1..)) {
            return Ok(());
        }
        to.write_all(B64.encode(&part).as_bytes()).await?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "de9012c2-dbee-439e-b96c-52bf6e7efaf6";
    const AT: &str = "f3260f77-33f5-4cde-88d7-0612fa243d6b";

    fn begin(resume: &str, fork_at: Option<&str>, model: &str, mode: &str) -> Start {
        let some = |text: &str| Some(text.to_string());
        Start {
            resume: some(resume),
            fork_at: fork_at.map(str::to_string),
            model: some(model),
            mode: some(mode),
            effort: some("high"),
        }
    }

    #[test]
    fn it_is_started_with_good_words_only() {
        let start = begin(ID, Some(AT), "opus", "plan");
        let all = words(&start).join(" ");
        for part in [
            &format!("--resume {ID} --fork-session --resume-session-at {AT}"),
            "--model opus",
            "--permission-mode plan",
            "--effort high",
            "--permission-prompt-tool=stdio",
            "--allow-dangerously-skip-permissions",
        ] {
            assert!(all.contains(part), "{part}");
        }
        assert!(!all.contains("--dangerously-skip-permissions"));
        let bad = begin("x; ls", Some(AT), "opus; ls", "$(id)");
        assert_eq!(words(&bad).len(), 13, "only the effort, which is good");
        let bad = begin(ID, Some("--help"), "opus", "plan");
        assert!(!words(&bad).contains(&"--fork-session"));
    }

    #[tokio::test]
    async fn lines_come_whole_and_those_that_are_too_long_do_not() {
        let mut data = b"one\n\n  \ntwo ".to_vec();
        data.extend(vec![b'x'; LONG_LINE * 2]);
        data.push(b'\n');
        data.extend(vec![b'y'; LONGEST_LINE + 1]);
        data.extend(b"\nthree\nlast");
        let mut lines = Lines::new(BufReader::with_capacity(1000, &data[..]));
        assert_eq!(lines.next().await, Some(&b"one"[..]));
        assert_eq!(lines.next().await.unwrap().len(), 4 + LONG_LINE * 2);
        assert_eq!(lines.next().await, Some(&b"three"[..]));
        assert!(lines.line.capacity() <= LONG_LINE && lines.room.is_none());
        assert_eq!(lines.next().await, Some(&b"last"[..]));
        assert_eq!(lines.next().await, None);
        assert_eq!(ROOM.available_permits(), LONGEST_LINE);
    }

    fn sh(script: &str) -> Claude {
        let mut command = Command::new("/bin/sh");
        command.args(["-c", script]);
        Claude::of(command).unwrap()
    }

    #[tokio::test]
    async fn a_picture_is_written_from_its_file() {
        let dir = crate::home::of_a_test("chat-write");
        std::fs::create_dir_all(&dir).unwrap();
        let bytes: Vec<u8> = (0..PART * 2 + 1).map(|n| n as u8).collect();
        std::fs::write(dir.join("a.png"), &bytes).unwrap();
        let mut claude = sh("cat");
        claude.write(vec![
            Piece::Text("<".into()),
            Piece::File(dir.join("a.png")),
            Piece::Text(">".into()),
        ]);
        let line = claude.next().await.unwrap();
        assert_eq!(line, format!("<{}>", B64.encode(&bytes)).as_bytes());
        claude.end().await;
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[tokio::test]
    async fn it_ends_with_all_that_it_has_started() {
        // One that does not listen, and one in a group of its own.
        let script = "trap '' TERM; set -m; (trap '' TERM; sleep 60) & echo $!; sleep 60";
        let mut claude = sh(script);
        let child = String::from_utf8(claude.next().await.unwrap().to_vec()).unwrap();
        let child: libc::pid_t = child.trim().parse().unwrap();
        let (leader, began) = (claude.leader, Instant::now());
        assert!(!proc::has_ended(child));
        let (code, _) = claude.end().await;
        assert_eq!(code, Some(137));
        assert!(began.elapsed() < Duration::from_secs(4));
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert!(proc::has_ended(child) && proc::has_ended(leader));
    }

    #[tokio::test]
    async fn how_it_ended_and_why_are_known() {
        // What it left behind keeps its output open.
        let mut claude = sh("sleep 5 & echo a; echo wrong >&2; exit 3");
        assert_eq!(claude.next().await, Some(&b"a"[..]));
        let began = Instant::now();
        assert_eq!(claude.next().await, None);
        let (code, why) = claude.end().await;
        assert_eq!((code, why.as_str()), (Some(3), "wrong\n"));
        assert!(began.elapsed() < Duration::from_secs(2));
    }
}
