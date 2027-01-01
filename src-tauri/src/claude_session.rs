//! Claude Code sessions shown as a chat UI instead of a terminal.
//!
//! Each session is one `claude -p` process speaking stream-json on its
//! stdin/stdout (the same protocol the Agent SDK uses). This module is only
//! the transport: it starts the process, forwards every stdout line to the
//! window as a `claude://{id}` event, writes lines the window sends to stdin,
//! and ends the process. The protocol itself (initialize, user messages,
//! permission answers) lives in the frontend (src/lib/claude-ui).
//!
//! No zombies: every process runs in its own process group; ending a session
//! closes stdin, signals the whole group (SIGTERM, then SIGKILL) and waits.
//! A closed window ends its sessions, and so does quitting the app.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, State};

/// A session's stdin, shared so a write never runs under the map lock: a
/// write can block for a long time when claude is busy and not reading.
type Stdin = Arc<Mutex<Option<ChildStdin>>>;

struct Proc {
    child: Child,
    stdin: Stdin,
    window: String,
    /// Which start this is. The reader of an old process must not remove the
    /// entry of a newer one that reuses the same id.
    gen: u64,
}

static NEXT_GEN: AtomicU64 = AtomicU64::new(1);

/// Where a session's output goes: `(event name, payload)`. The app wires this
/// to the window; tests collect it.
type Emit = Arc<dyn Fn(&str, serde_json::Value) + Send + Sync>;

#[derive(Default, Clone)]
pub struct ClaudeState(Arc<Mutex<HashMap<String, Proc>>>);

impl ClaudeState {
    /// A window closed: end the sessions it showed.
    pub fn release_window(&self, window: &str) {
        let gone: Vec<Proc> = {
            let mut map = self.0.lock().unwrap();
            let ids: Vec<String> = map
                .iter()
                .filter(|(_, p)| p.window == window)
                .map(|(id, _)| id.clone())
                .collect();
            ids.into_iter().filter_map(|id| map.remove(&id)).collect()
        };
        for p in gone {
            end(p, false);
        }
    }

    /// The app is quitting: end every session and wait for each.
    pub fn shutdown_all(&self) {
        let all: Vec<Proc> = self.0.lock().unwrap().drain().map(|(_, p)| p).collect();
        for p in all {
            end(p, true);
        }
    }
}

/// End a process and everything it started: close stdin (claude exits on EOF
/// between turns), SIGTERM the group, give it a grace period, SIGKILL whatever
/// is left of the group, and always reap the leader. Returns its exit code.
/// Used both when a session is closed and when claude exits by itself (it may
/// leave children behind: MCP servers, hooks). `block` waits here (app exit);
/// otherwise a thread does the waiting.
fn end(p: Proc, block: bool) {
    if block {
        reap(p);
    } else {
        std::thread::spawn(move || {
            reap(p);
        });
    }
}

fn reap(mut p: Proc) -> Option<i32> {
    // Close stdin, unless a write is stuck inside it right now: that write
    // returns an error once the group below is signalled, and the pipe closes
    // when the last holder lets go. Never wait on the lock here.
    if let Ok(mut g) = p.stdin.try_lock() {
        drop(g.take());
    }
    let pid = p.child.id();
    // Signal the group even when the leader is already gone: its children may
    // live on. Until the leader is reaped its pid is not free; after that the
    // pid stays the group id while any member lives, so it cannot be reused by
    // anything else (and the final kill below only runs while a member lives).
    signal_tree(pid, false);
    let give_up = Instant::now() + Duration::from_millis(1500);
    let mut status = None;
    // Whether the group still had a member the last time it was checked.
    // Once it is seen empty (after the leader was reaped) it is never
    // signalled again: its id is then free for another process group.
    let mut left = true;
    while Instant::now() < give_up {
        if status.is_none() {
            status = p.child.try_wait().ok().flatten();
        }
        if status.is_some() {
            left = group_alive(pid);
            if !left {
                break;
            }
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    // What is still there now ignored SIGTERM, or the leader hung.
    if status.is_none() || left {
        signal_tree(pid, true);
    }
    if status.is_none() {
        let _ = p.child.kill();
        status = p.child.wait().ok();
    }
    status.and_then(|s| s.code())
}

/// Is anything of this session's process group still running? (Only meaningful
/// on unix; the leader's pid is the group id. Windows kills the tree at once.)
fn group_alive(pid: u32) -> bool {
    #[cfg(unix)]
    {
        // SAFETY: signal 0 only probes the group.
        unsafe { libc::killpg(pid as i32, 0) == 0 }
    }
    #[cfg(not(unix))]
    {
        let _ = pid;
        false
    }
}

/// Signal the session's whole process tree. On unix the child leads its own
/// process group (process_group(0) at spawn), so the group id is its pid.
fn signal_tree(pid: u32, hard: bool) {
    #[cfg(unix)]
    {
        let sig = if hard { libc::SIGKILL } else { libc::SIGTERM };
        // SAFETY: plain syscall on a group we created; errors (group already
        // gone) are fine to ignore.
        unsafe {
            libc::killpg(pid as i32, sig);
        }
    }
    #[cfg(windows)]
    {
        if hard {
            let mut cmd = Command::new("taskkill");
            cmd.args(["/T", "/F", "/PID", &pid.to_string()]);
            no_window(&mut cmd);
            let _ = cmd.status();
        }
    }
}

#[cfg(windows)]
fn no_window(cmd: &mut Command) {
    use std::os::windows::process::CommandExt;
    cmd.creation_flags(0x0800_0000);
}

/// Added to the system prompt of every chat session.
const PATH_HINT: &str = "When you mention a file or folder on this computer, always write its full absolute path, for example /Users/name/project/src/app.ts, never a path relative to the working directory, so the chat can open it. If the file is in a git worktree, give the worktree path.";

/// The stream-json arguments, the same ones the Agent SDK passes.
fn claude_args(resume: Option<&str>, fork_at: Option<&str>, model: Option<&str>, effort: Option<&str>, mode: Option<&str>) -> Vec<String> {
    let mut a: Vec<String> = [
        "-p",
        "--output-format",
        "stream-json",
        "--verbose",
        "--input-format",
        "stream-json",
        "--include-partial-messages",
        "--permission-prompt-tool=stdio",
        // Only makes "Bypass permissions" selectable from the mode menu; the
        // session still starts in whatever mode was asked for (never bypass by
        // default). Without it the CLI refuses to switch to bypass later.
        "--allow-dangerously-skip-permissions",
        // The chat turns a path in a reply into a link that opens the file, which only works
        // for a full path (a relative one is looked up in the session folder). No quotes or
        // brackets in the text: on Windows it goes through cmd.
        "--append-system-prompt",
        PATH_HINT,
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    if let Some(id) = resume.filter(|s| is_session_id(s)) {
        a.push("--resume".into());
        a.push(id.into());
        // A fork: a new session holding the conversation up to the reply `fork_at`.
        // `--resume-session-at` is not in `claude --help` (as of 2.1.355): if forks fail
        // after a Claude Code update, look here first.
        if let Some(at) = fork_at.filter(|s| is_session_id(s)) {
            a.push("--fork-session".into());
            a.push("--resume-session-at".into());
            a.push(at.into());
        }
    }
    if let Some(m) = model.filter(|s| is_plain_word(s)) {
        a.push("--model".into());
        a.push(m.into());
    }
    if let Some(e) = effort.filter(|s| is_plain_word(s)) {
        a.push("--effort".into());
        a.push(e.into());
    }
    if let Some(m) = mode.filter(|s| is_plain_word(s)) {
        a.push("--permission-mode".into());
        a.push(m.into());
    }
    a
}

/// Session ids are UUIDs; anything else is refused before it reaches argv.
fn is_session_id(s: &str) -> bool {
    s.len() == 36 && s.chars().all(|c| c.is_ascii_hexdigit() || c == '-')
}

/// Model names and permission modes: letters, digits, `-`, `.`, `_`, `[`, `]`.
fn is_plain_word(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | '_' | '[' | ']'))
}

/// Get ready for `claude_open`: learn the environment a terminal has. Its own
/// command because that takes as long as the user's shell takes to start, and
/// `claude_open` runs on the main thread.
#[tauri::command]
pub async fn claude_prepare() {
    #[cfg(unix)]
    let _ = tauri::async_runtime::spawn_blocking(|| crate::shell_env::load("claude")).await;
}

/// Build the command. The arguments travel as separate values, never inside a
/// script string.
fn build_command(args: &[String]) -> Command {
    #[cfg(unix)]
    return unix_command(args, crate::shell_env::vars());
    #[cfg(windows)]
    {
        // npm installs a claude.cmd shim, which only cmd can start.
        let mut cmd = Command::new("cmd");
        cmd.arg("/C").arg("claude").args(args);
        no_window(&mut cmd);
        cmd
    }
}

/// `claude` with the environment it would have in a terminal (`env`, see
/// shell_env.rs), so it is found on the same PATH, and its MCP servers and
/// hooks find their programs and tokens. A GUI app inherits only launchd's
/// minimal one. Without `env`, or with no `claude` to be found, it runs through
/// the user's login shell, which then says so.
#[cfg(unix)]
fn unix_command(args: &[String], env: Option<crate::shell_env::Vars>) -> Command {
    if let Some(vars) = env {
        if let Some(bin) = crate::shell_env::find(&vars, "claude") {
            let mut cmd = Command::new(bin);
            cmd.envs(vars.iter().map(|(k, v)| (k, v))).args(args);
            return cmd;
        }
    }
    // The usual install places, for when the login shell does not know it either.
    let bin = crate::proc::find_tool("claude")
        .map(|p| p.into_os_string())
        .unwrap_or_else(|| "claude".into());
    let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/zsh".into());
    // Other shells do not understand this line: start it directly.
    if crate::shell_env::is_posix(shell.as_ref()) {
        let mut cmd = Command::new(&shell);
        cmd.arg("-l")
            .arg("-c")
            // Only a path will do: exec cannot run an alias or a function.
            .arg(r#"c=$1; shift; p=$(command -v claude 2>/dev/null); case $p in /*) c=$p;; esac; exec "$c" "$@""#)
            .arg("claude")
            .arg(bin)
            .args(args);
        return cmd;
    }
    let mut cmd = Command::new(bin);
    cmd.args(args);
    cmd
}

/// Start a session. Output arrives as `claude://{id}` events, one JSON line
/// each (non-JSON lines, e.g. a login shell's greeting, are the frontend's to
/// skip); `claude-exit://{id}` carries the exit code and the stderr tail. It
/// comes only when claude ends by itself, not after `claude_close`.
#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub fn claude_open(
    app: AppHandle,
    window: tauri::Window,
    state: State<'_, ClaudeState>,
    id: String,
    cwd: String,
    resume: Option<String>,
    fork_at: Option<String>,
    model: Option<String>,
    effort: Option<String>,
    permission_mode: Option<String>,
) -> Result<(), String> {
    if !std::path::Path::new(&cwd).is_dir() {
        return Err(format!("Folder not found: {cwd}"));
    }
    let args = claude_args(resume.as_deref(), fork_at.as_deref(), model.as_deref(), effort.as_deref(), permission_mode.as_deref());
    let mut cmd = build_command(&args);
    cmd.current_dir(&cwd);
    // As a shell would have it; hooks and MCP settings may use it.
    #[cfg(unix)]
    cmd.env("PWD", &cwd);
    // `-p` sessions leave Claude Code's artifact tools (the claude-artifacts MCP:
    // list, read, publish) out unless this is set. Not in the docs (as of 2.1.358):
    // if artifacts stop showing up after a Claude Code update, look here first.
    // A value of the user's own (their shell, or the app's environment) stays.
    let var = "CLAUDE_CODE_ARTIFACT";
    if std::env::var_os(var).is_none() && !cmd.get_envs().any(|(k, _)| k == var) {
        cmd.env(var, "1");
    }
    let emit: Emit = Arc::new(move |event, payload| {
        let _ = app.emit(event, payload);
    });
    spawn_session(state.inner(), &id, window.label(), cmd, emit).map(|_| ())
}

/// Start `cmd` as session `id` unless one is already running under that id
/// (returns whether it started one). The check, the spawn and the insert
/// happen under one lock, so two opens of the same id cannot both spawn. The
/// process is in the map before the reader thread exists: a process that dies
/// at once (not on PATH, not logged in) is found, reaped and reported with its
/// real exit code, and the id can be opened again.
fn spawn_session(
    state: &ClaudeState,
    id: &str,
    window: &str,
    mut cmd: Command,
    emit: Emit,
) -> Result<bool, String> {
    cmd.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    let gen = NEXT_GEN.fetch_add(1, Ordering::Relaxed);
    let (stdout, stderr) = {
        let mut map = state.0.lock().unwrap();
        if map.contains_key(id) {
            return Ok(false);
        }
        let mut child = cmd
            .spawn()
            .map_err(|e| format!("Could not start Claude Code: {e}"))?;
        let stdin = child.stdin.take();
        let (Some(stdout), Some(stderr)) = (child.stdout.take(), child.stderr.take()) else {
            // Cannot happen with piped stdio; do not leave the child running.
            end(
                Proc { child, stdin: Arc::new(Mutex::new(stdin)), window: String::new(), gen },
                false,
            );
            return Err("no stdout".into());
        };
        map.insert(
            id.to_string(),
            Proc {
                child,
                stdin: Arc::new(Mutex::new(stdin)),
                window: window.to_string(),
                gen,
            },
        );
        (stdout, stderr)
    };

    // stderr: keep the last few KB for the exit report.
    let tail = Arc::new(Mutex::new(Vec::<u8>::new()));
    let tail2 = tail.clone();
    let (err_done_tx, err_done_rx) = std::sync::mpsc::channel::<()>();
    std::thread::spawn(move || {
        let mut r = stderr;
        let mut buf = [0u8; 4096];
        while let Ok(n) = r.read(&mut buf) {
            if n == 0 {
                break;
            }
            let mut t = tail2.lock().unwrap();
            t.extend_from_slice(&buf[..n]);
            let len = t.len();
            if len > 8192 {
                t.drain(..len - 8192);
            }
        }
        let _ = err_done_tx.send(());
    });

    let out_event = format!("claude://{id}");
    let exit_event = format!("claude-exit://{id}");
    let st = state.clone();
    let sid = id.to_string();
    std::thread::spawn(move || {
        let reader = BufReader::with_capacity(1 << 16, stdout);
        for line in reader.lines() {
            let Ok(line) = line else { break };
            if line.trim().is_empty() {
                continue;
            }
            emit(&out_event, serde_json::Value::String(line));
        }
        // stdout closed: the process ended (or is ending). Reap it here
        // unless claude_close already took it over, or the id now belongs to a
        // newer process. The map lock is released before waiting.
        //
        // Reap first, read the rest of stderr after: a child that inherited
        // claude's stderr (an MCP server, a hook) holds that pipe open until it
        // is killed, so waiting for stderr to end first could wait forever,
        // and then nothing would ever kill that child.
        let mine = {
            let mut map = st.0.lock().unwrap();
            if map.get(&sid).is_some_and(|p| p.gen == gen) {
                map.remove(&sid)
            } else {
                None
            }
        };
        // Ended on request: no news, and the id may be in use again. An exit
        // told now would be taken for that of the process that came after.
        let Some(mine) = mine else { return };
        // reap() also ends what claude started and left running.
        let code = reap(mine);
        // The group is gone now, so stderr normally ends at once. A process
        // that left the group (setsid) may still hold it: do not wait on that.
        let _ = err_done_rx.recv_timeout(Duration::from_millis(500));
        let stderr_tail = String::from_utf8_lossy(&tail.lock().unwrap()).to_string();
        emit(&exit_event, serde_json::json!({ "code": code, "stderr": stderr_tail }));
    });
    Ok(true)
}

/// Write one stream-json line to a session's stdin. Runs off the main thread
/// and without the map lock: a session that is not reading blocks only its own
/// write.
#[tauri::command]
pub async fn claude_send(state: State<'_, ClaudeState>, id: String, line: String) -> Result<(), String> {
    let stdin = state
        .0
        .lock()
        .unwrap()
        .get(&id)
        .map(|p| p.stdin.clone())
        .ok_or("This Claude session is not running.")?;
    tauri::async_runtime::spawn_blocking(move || write_line(&stdin, &line))
        .await
        .map_err(|e| e.to_string())?
}

fn write_line(stdin: &Stdin, line: &str) -> Result<(), String> {
    let mut g = stdin.lock().unwrap();
    let w = g.as_mut().ok_or("This Claude session is closing.")?;
    let mut data = line.replace('\n', " ");
    data.push('\n');
    w.write_all(data.as_bytes())
        .and_then(|_| w.flush())
        .map_err(|e| format!("Could not reach Claude Code: {e}"))
}

/// End a session's process. Harmless when it is already gone. Resolves once the
/// process is gone and reaped, so a caller may start another on the same
/// conversation straight after (it would otherwise share the session file with
/// a process still shutting down).
#[tauri::command]
pub async fn claude_close(state: State<'_, ClaudeState>, id: String) -> Result<(), String> {
    let p = state.0.lock().unwrap().remove(&id);
    if let Some(p) = p {
        tauri::async_runtime::spawn_blocking(move || end(p, true))
            .await
            .map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn args_carry_the_stream_json_flags() {
        let a = claude_args(None, None, None, None, None);
        for f in ["-p", "--input-format", "--output-format", "--permission-prompt-tool=stdio"] {
            assert!(a.iter().any(|x| x == f), "missing {f}");
        }
        assert!(!a.iter().any(|x| x == "--resume"));
    }

    #[test]
    fn paths_are_asked_for_in_full() {
        let a = claude_args(None, None, None, None, None);
        let i = a.iter().position(|x| x == "--append-system-prompt").expect("flag");
        assert!(a[i + 1].contains("full absolute path"));
        // It goes through cmd on Windows: nothing in it may be special there.
        assert!(!a[i + 1].contains(['"', '%', '&', '^', '<', '>', '|', '(', ')']));
    }

    #[test]
    fn bypass_is_selectable_but_never_the_default() {
        let a = claude_args(None, None, None, None, None);
        assert!(a.iter().any(|x| x == "--allow-dangerously-skip-permissions"));
        assert!(!a.iter().any(|x| x == "--dangerously-skip-permissions"));
        assert!(!a.iter().any(|x| x == "--permission-mode"));
    }

    #[test]
    fn resume_takes_only_a_session_id() {
        let id = "de9012c2-dbee-439e-b96c-52bf6e7efaf6";
        let a = claude_args(Some(id), None, None, None, None);
        assert!(a.windows(2).any(|w| w[0] == "--resume" && w[1] == id));
        let bad = claude_args(Some("x; rm -rf ~"), Some("y"), Some("opus; ls"), Some("high; ls"), Some("$(id)"));
        assert!(!bad.iter().any(|x| x == "--resume" || x == "--model" || x == "--permission-mode"));
    }

    #[test]
    fn a_fork_needs_a_session_and_a_uuid() {
        let id = "de9012c2-dbee-439e-b96c-52bf6e7efaf6";
        let at = "f3260f77-33f5-4cde-88d7-0612fa243d6b";
        let a = claude_args(Some(id), Some(at), None, None, None);
        assert!(a.iter().any(|x| x == "--fork-session"));
        assert!(a.windows(2).any(|w| w[0] == "--resume-session-at" && w[1] == at));
        // not a uuid, or nothing to resume: no fork flags
        assert!(!claude_args(Some(id), Some("x; ls"), None, None, None).iter().any(|x| x == "--fork-session"));
        assert!(!claude_args(None, Some(at), None, None, None).iter().any(|x| x == "--resume-session-at"));
    }

    /// The command gets a `claude` that prints what it was given.
    #[cfg(unix)]
    #[test]
    fn runs_the_claude_a_terminal_would_with_its_environment() {
        use std::os::unix::fs::PermissionsExt;
        let d = std::env::temp_dir().join(format!("pd-claude-env-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let bin = d.join("claude");
        std::fs::write(&bin, "#!/bin/sh\necho \"$PD_TOKEN|$1|$2\"\n").unwrap();
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        let vars = |path: &std::path::Path| -> crate::shell_env::Vars {
            Arc::new(vec![("PATH".into(), path.into()), ("PD_TOKEN".into(), "a b".into())])
        };
        let args = ["-p".to_string(), "x $HOME `y`".to_string()];
        let out = unix_command(&args, Some(vars(&d))).output().unwrap();
        assert_eq!(String::from_utf8_lossy(&out.stdout), "a b|-p|x $HOME `y`\n");
        // Not on that PATH: through the login shell, as without an answer.
        for env in [None, Some(vars(&d.join("nowhere")))] {
            assert_ne!(unix_command(&args, env).get_program(), bin.as_os_str());
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn model_and_mode_pass_when_plain() {
        let a = claude_args(None, None, Some("claude-opus-5-5[1m]"), Some("high"), Some("acceptEdits"));
        assert!(a.windows(2).any(|w| w[0] == "--model" && w[1] == "claude-opus-5-5[1m]"));
        assert!(a.windows(2).any(|w| w[0] == "--effort" && w[1] == "high"));
        assert!(a.windows(2).any(|w| w[0] == "--permission-mode" && w[1] == "acceptEdits"));
    }

    /// A stand-in for claude: the real one is not run in tests. Checks that
    /// ending a session takes its whole group down and reaps it.
    #[cfg(unix)]
    #[test]
    fn ending_a_session_kills_its_group() {
        use std::os::unix::process::CommandExt;
        let mut cmd = Command::new("/bin/sh");
        cmd.arg("-c")
            .arg("sleep 30 & echo $!; wait")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .process_group(0);
        let mut child = cmd.spawn().unwrap();
        let mut out = BufReader::new(child.stdout.take().unwrap());
        let mut line = String::new();
        out.read_line(&mut line).unwrap();
        let grandchild: i32 = line.trim().parse().unwrap();
        let stdin = child.stdin.take();
        end(
            Proc {
                child,
                stdin: Arc::new(Mutex::new(stdin)),
                window: "main".into(),
                gen: 0,
            },
            true,
        );
        std::thread::sleep(Duration::from_millis(100));
        // SAFETY: probing a pid with signal 0.
        let alive = unsafe { libc::kill(grandchild, 0) } == 0;
        assert!(!alive, "background child survived");
    }

    // ---- start / reap / write, with a stand-in process ---------------------

    #[cfg(unix)]
    fn sh(script: &str) -> Command {
        let mut c = Command::new("/bin/sh");
        c.arg("-c").arg(script);
        c
    }

    /// An `Emit` that collects `(event, payload)` on a channel.
    #[cfg(unix)]
    fn collector() -> (Emit, std::sync::mpsc::Receiver<(String, serde_json::Value)>) {
        let (tx, rx) = std::sync::mpsc::channel();
        let tx = Mutex::new(tx);
        let emit: Emit = Arc::new(move |e, v| {
            let _ = tx.lock().unwrap().send((e.to_string(), v));
        });
        (emit, rx)
    }

    /// Wait for the `claude-exit://` event; returns the lines seen before it
    /// and its payload.
    #[cfg(unix)]
    fn wait_exit(
        rx: &std::sync::mpsc::Receiver<(String, serde_json::Value)>,
    ) -> (Vec<String>, serde_json::Value) {
        let mut lines = vec![];
        loop {
            let (ev, v) = rx.recv_timeout(Duration::from_secs(10)).expect("no exit event");
            if ev.starts_with("claude-exit://") {
                return (lines, v);
            }
            lines.push(v.as_str().unwrap_or("").to_string());
        }
    }

    /// A process that dies at once (as when `claude` is not on PATH) is reaped,
    /// its real exit code is reported, and the same id can be opened again.
    #[cfg(unix)]
    #[test]
    fn a_process_that_exits_at_once_is_reaped_and_the_id_reusable() {
        let state = ClaudeState::default();
        for round in 0..20 {
            let (emit, rx) = collector();
            assert!(spawn_session(&state, "a", "main", sh("echo $$; exit 127"), emit).unwrap());
            let (lines, exit) = wait_exit(&rx);
            assert_eq!(exit["code"], 127, "round {round}: real exit code lost");
            let pid: i32 = lines[0].trim().parse().unwrap();
            // The exit event follows wait(), so the pid must be gone, not a zombie.
            // SAFETY: probing a pid with signal 0.
            assert_eq!(unsafe { libc::kill(pid, 0) }, -1, "round {round}: not reaped");
            assert!(state.0.lock().unwrap().is_empty(), "round {round}: entry left behind");
        }
        let (emit, rx) = collector();
        assert!(spawn_session(&state, "a", "main", sh("exit 3"), emit).unwrap());
        assert_eq!(wait_exit(&rx).1["code"], 3);
    }

    /// Two opens of one id never both spawn.
    #[cfg(unix)]
    #[test]
    fn concurrent_opens_of_one_id_start_one_process() {
        let state = ClaudeState::default();
        let started: usize = (0..8)
            .map(|_| {
                let st = state.clone();
                std::thread::spawn(move || {
                    spawn_session(&st, "same", "main", sh("sleep 30"), collector().0).unwrap()
                })
            })
            .collect::<Vec<_>>()
            .into_iter()
            .map(|h| h.join().unwrap() as usize)
            .sum();
        assert_eq!(started, 1);
        assert_eq!(state.0.lock().unwrap().len(), 1);
        state.shutdown_all();
    }

    /// A session that is not reading blocks only its own write: the map lock
    /// stays free, and ending the session releases the stuck writer.
    #[cfg(unix)]
    #[test]
    fn a_stuck_write_does_not_hold_the_map_lock() {
        let state = ClaudeState::default();
        assert!(spawn_session(&state, "busy", "main", sh("sleep 30"), collector().0).unwrap());
        let stdin = state.0.lock().unwrap().get("busy").unwrap().stdin.clone();
        // Far more than a pipe holds; `sleep` never reads it.
        let big = "x".repeat(4 << 20);
        let writer = std::thread::spawn(move || write_line(&stdin, &big));
        std::thread::sleep(Duration::from_millis(300));
        assert!(!writer.is_finished(), "write should be blocked");
        // The map is usable meanwhile (this is what froze the app before).
        assert!(state.0.try_lock().is_ok(), "map lock held during a write");
        let p = state.0.lock().unwrap().remove("busy").unwrap();
        end(p, true);
        assert!(writer.join().unwrap().is_err());
    }

    /// When claude exits by itself, what it started must not outlive it, even
    /// a child that ignores SIGTERM.
    #[cfg(unix)]
    #[test]
    fn children_left_behind_by_a_self_exit_are_killed() {
        let state = ClaudeState::default();
        let (emit, rx) = collector();
        // The leader prints the pid of a TERM-proof child (own stdio, so it
        // does not hold our pipe open) and exits at once.
        let script = "trap '' TERM; (trap '' TERM; exec sleep 60) >/dev/null 2>&1 </dev/null & echo $!; exit 0";
        assert!(spawn_session(&state, "orphan", "main", sh(script), emit).unwrap());
        let (lines, exit) = wait_exit(&rx);
        assert_eq!(exit["code"], 0);
        let child: i32 = lines[0].trim().parse().unwrap();
        // It was killed before the exit event; init may take a moment to reap it.
        let gone = (0..50).any(|_| {
            // SAFETY: probing a pid with signal 0.
            let dead = unsafe { libc::kill(child, 0) } == -1;
            if !dead {
                std::thread::sleep(Duration::from_millis(20));
            }
            dead
        });
        assert!(gone, "child outlived its session");
    }

    /// A child that still holds claude's stderr (as an MCP server that inherited
    /// it does) must not stop the cleanup: it is killed, and the exit is reported.
    #[cfg(unix)]
    #[test]
    fn a_child_holding_stderr_is_killed_and_the_exit_reported() {
        let state = ClaudeState::default();
        let (emit, rx) = collector();
        // The child keeps the inherited stderr; only stdout and stdin are its own.
        // It does not ignore SIGTERM: what is tested is the held pipe, and a
        // quick death keeps it from delaying tests that run alongside.
        let script = "sleep 60 >/dev/null </dev/null & echo $!; exit 0";
        assert!(spawn_session(&state, "stderr-held", "main", sh(script), emit).unwrap());
        let (lines, exit) = wait_exit(&rx);
        assert_eq!(exit["code"], 0);
        let child: i32 = lines[0].trim().parse().unwrap();
        let gone = (0..50).any(|_| {
            // SAFETY: probing a pid with signal 0.
            let dead = unsafe { libc::kill(child, 0) } == -1;
            if !dead {
                std::thread::sleep(Duration::from_millis(20));
            }
            dead
        });
        assert!(gone, "child holding stderr outlived its session");
    }

    /// Ended on request, the id is free for the next process at once. An exit
    /// event of the old one would come after that and be taken for the new one's.
    #[cfg(unix)]
    #[test]
    fn a_session_ended_on_request_reports_no_exit() {
        let state = ClaudeState::default();
        let (emit, rx) = collector();
        assert!(spawn_session(&state, "asked", "main", sh("echo up; sleep 30"), emit).unwrap());
        assert_eq!(rx.recv_timeout(Duration::from_secs(10)).unwrap().1, "up");
        let p = state.0.lock().unwrap().remove("asked").unwrap();
        end(p, true);
        // The reader is done: its sender is gone, and nothing was sent before.
        assert!(matches!(rx.recv_timeout(Duration::from_secs(10)), Err(std::sync::mpsc::RecvTimeoutError::Disconnected)));
    }

    /// A normal self-exit with nothing left behind does not wait for the grace period.
    #[cfg(unix)]
    #[test]
    fn a_clean_self_exit_is_not_delayed() {
        let state = ClaudeState::default();
        let (emit, rx) = collector();
        let t = Instant::now();
        assert!(spawn_session(&state, "clean", "main", sh("exit 0"), emit).unwrap());
        assert_eq!(wait_exit(&rx).1["code"], 0);
        assert!(t.elapsed() < Duration::from_millis(800), "took {:?}", t.elapsed());
    }
}
