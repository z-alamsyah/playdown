use base64::Engine;
use portable_pty::{native_pty_system, Child, CommandBuilder, MasterPty, PtySize};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use tauri::{AppHandle, Emitter, Manager, State};

use crate::servers::{Conn, Servers};

enum Kind {
    /// A shell on this computer.
    Local {
        master: Box<dyn MasterPty + Send>,
        writer: Box<dyn Write + Send>,
        child: Box<dyn Child + Send + Sync>,
    },
    /// A shell on a server (see servers.rs); output arrives through it.
    Remote(Arc<Conn>),
}

struct Session {
    kind: Kind,
    /// Label of the window showing it: closing the window closes it.
    window: String,
}

/// Arc-shared so the remote bridge's socket tasks can write to PTYs too.
#[derive(Default, Clone)]
pub struct TerminalState(Arc<Mutex<HashMap<String, Session>>>);

impl TerminalState {
    /// Write raw bytes to a session's PTY (used by term_write and the bridge).
    pub fn write_bytes(&self, id: &str, data: &[u8]) -> Result<(), String> {
        let mut map = self.0.lock().unwrap();
        let s = map.get_mut(id).ok_or_else(|| format!("no session {id}"))?;
        match &mut s.kind {
            Kind::Local { writer, .. } => {
                writer.write_all(data).map_err(|e| e.to_string())?;
                writer.flush().map_err(|e| e.to_string())
            }
            Kind::Remote(c) => {
                c.input(id, data);
                Ok(())
            }
        }
    }

    /// Resize a session's PTY (used by term_resize and the bridge — remote
    /// clients resize to their own viewport, tmux-style "last client wins").
    pub fn resize_pty(&self, id: &str, cols: u16, rows: u16) -> Result<(), String> {
        let map = self.0.lock().unwrap();
        let s = map.get(id).ok_or_else(|| format!("no session {id}"))?;
        match &s.kind {
            Kind::Local { master, .. } => master
                .resize(PtySize {
                    rows: rows.max(1),
                    cols: cols.max(1),
                    pixel_width: 0,
                    pixel_height: 0,
                })
                .map_err(|e| e.to_string()),
            Kind::Remote(c) => {
                c.resize(id, cols, rows);
                Ok(())
            }
        }
    }

    /// Stop what runs in a session, as Ctrl+C would even when the program
    /// reads its keys raw (a TUI): SIGINT to the terminal's foreground process
    /// group. Where that group is not known (or on a server), the Ctrl+C byte
    /// is typed instead.
    pub fn interrupt(&self, id: &str) -> Result<(), String> {
        let mut map = self.0.lock().unwrap();
        let s = map.get_mut(id).ok_or_else(|| format!("no session {id}"))?;
        match &mut s.kind {
            Kind::Local { master, writer, .. } => {
                #[cfg(unix)]
                {
                    // SAFETY: plain getters and a signal to a process group; never our own group.
                    let own = unsafe { libc::getpgrp() };
                    if let Some(pg) = master.process_group_leader().filter(|pg| *pg > 1 && *pg != own) {
                        if unsafe { libc::killpg(pg, libc::SIGINT) } == 0 {
                            return Ok(());
                        }
                    }
                }
                #[cfg(not(unix))]
                let _ = &master;
                writer.write_all(b"\x03").map_err(|e| e.to_string())?;
                writer.flush().map_err(|e| e.to_string())
            }
            Kind::Remote(c) => {
                c.input(id, b"\x03");
                Ok(())
            }
        }
    }

    /// Ask what runs in a session to draw its screen again, as a window
    /// resize would, without changing the size: SIGWINCH to the terminal's
    /// foreground process group. `Ok(false)` when there is nobody to tell
    /// (that group is not known, it is our own, or a server terminal).
    pub fn redraw(&self, id: &str) -> Result<bool, String> {
        let map = self.0.lock().unwrap();
        let s = map.get(id).ok_or_else(|| format!("no session {id}"))?;
        match &s.kind {
            Kind::Local { master, .. } => {
                #[cfg(unix)]
                {
                    // SAFETY: plain getters and a signal to a process group; never our own group.
                    let own = unsafe { libc::getpgrp() };
                    if let Some(pg) = master.process_group_leader().filter(|pg| *pg > 1 && *pg != own) {
                        return Ok(unsafe { libc::killpg(pg, libc::SIGWINCH) } == 0);
                    }
                }
                #[cfg(not(unix))]
                let _ = &master;
                Ok(false)
            }
            Kind::Remote(_) => Ok(false),
        }
    }

    /// Pid of a local terminal's shell (None for a server terminal or one
    /// that is closed).
    pub fn shell_pid(&self, id: &str) -> Option<i32> {
        let map = self.0.lock().unwrap();
        match &map.get(id)?.kind {
            Kind::Local { child, .. } => child.process_id().and_then(|p| i32::try_from(p).ok()),
            Kind::Remote(_) => None,
        }
    }

    /// End a session: kill the local shell, or hang it up on the server.
    fn end(id: &str, s: Session) {
        match s.kind {
            // SIGHUP, SIGKILL after 200 ms, then reap so no zombie is left.
            // Off the caller's thread: the grace period sleeps.
            Kind::Local { mut child, .. } => {
                std::thread::spawn(move || {
                    let _ = child.kill();
                    let _ = child.wait();
                });
            }
            Kind::Remote(c) => c.close(id),
        }
    }

    /// A window closed: end the sessions it showed.
    pub fn release_window(&self, window: &str) {
        let gone: Vec<(String, Session)> = {
            let mut map = self.0.lock().unwrap();
            let ids: Vec<String> = map
                .iter()
                .filter(|(_, s)| s.window == window)
                .map(|(id, _)| id.clone())
                .collect();
            ids.into_iter()
                .filter_map(|id| map.remove(&id).map(|s| (id, s)))
                .collect()
        };
        for (id, s) in gone {
            Self::end(&id, s);
        }
    }
}

/// The zsh startup file that reports each command's exit code (OSC 133). See
/// the comments in it; it hands ZDOTDIR straight back to the user.
const ZSH_SHIM: &str = include_str!("../shell-integration/zshenv");

fn wants_zsh_shim(shell: &str) -> bool {
    Path::new(shell).file_name().is_some_and(|n| n == "zsh")
}

/// Folder holding the shim as `.zshenv`, written the first time it is needed.
/// None = it could not be written: the shell then starts as it always did.
fn zsh_shim_dir(app: &AppHandle) -> Option<PathBuf> {
    static DIR: OnceLock<Option<PathBuf>> = OnceLock::new();
    DIR.get_or_init(|| {
        let dir = app
            .path()
            .app_data_dir()
            .ok()?
            .join("shell-integration")
            .join("zsh");
        std::fs::create_dir_all(&dir).ok()?;
        let file = dir.join(".zshenv");
        if std::fs::read_to_string(&file).ok().as_deref() != Some(ZSH_SHIM) {
            // Temp + rename: a shell starting meanwhile never reads half a file.
            let tmp = dir.join(".zshenv.tmp");
            std::fs::write(&tmp, ZSH_SHIM).ok()?;
            std::fs::rename(&tmp, &file).ok()?;
        }
        Some(dir)
    })
    .clone()
}

fn default_shell_path() -> String {
    std::env::var("SHELL").unwrap_or_else(|_| {
        if cfg!(windows) {
            "powershell.exe".into()
        } else {
            "/bin/zsh".into()
        }
    })
}

/// Basename of the user's shell (for tab labels).
#[tauri::command]
pub fn default_shell() -> String {
    let s = default_shell_path();
    s.rsplit(['/', '\\']).next().unwrap_or("shell").to_string()
}

/// Spawn a shell in a new PTY; stream its output via `term://{id}` events.
/// With `server`, the shell runs there instead (`attach`: take over one that
/// already runs; its recent output arrives as a `term-replay://{id}` event).
#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub async fn term_open(
    app: AppHandle,
    window: tauri::Window,
    state: State<'_, TerminalState>,
    hub: State<'_, crate::bridge::Hub>,
    servers: State<'_, Arc<Servers>>,
    id: String,
    cwd: Option<String>,
    cols: u16,
    rows: u16,
    server: Option<String>,
    attach: Option<bool>,
    integrate: Option<bool>,
) -> Result<(), String> {
    let label = window.label().to_string();
    let Some(host) = server else {
        let integrate = integrate == Some(true);
        return open_local(&app, &state, &hub, &id, cwd, cols, rows, &label, integrate);
    };
    let conn = servers
        .conn(&host)
        .ok_or_else(|| format!("Not connected to {host}."))?;
    let (c, sid, win) = (conn.clone(), id.clone(), label.clone());
    tauri::async_runtime::spawn_blocking(move || {
        if attach == Some(true) {
            c.attach(&sid, &win, cols, rows)
        } else {
            c.open(&sid, &win, cwd.as_deref().unwrap_or("~"), cols, rows)
        }
    })
    .await
    .map_err(|e| e.to_string())??;
    state.0.lock().unwrap().insert(
        id,
        Session {
            kind: Kind::Remote(conn),
            window: label,
        },
    );
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn open_local(
    app: &AppHandle,
    state: &TerminalState,
    hub: &crate::bridge::Hub,
    id: &str,
    cwd: Option<String>,
    cols: u16,
    rows: u16,
    window: &str,
    integrate: bool,
) -> Result<(), String> {
    let pty_system = native_pty_system();
    let pair = pty_system
        .openpty(PtySize {
            rows: rows.max(1),
            cols: cols.max(1),
            pixel_width: 0,
            pixel_height: 0,
        })
        .map_err(|e| e.to_string())?;

    let shell = default_shell_path();
    let mut cmd = CommandBuilder::new(&shell);
    // Spawn a login shell so it sources the user's profile (~/.zprofile etc.).
    // A GUI app inherits launchd's minimal PATH, so without this, Homebrew tools
    // (tmux, etc.) in /opt/homebrew/bin wouldn't resolve. Matches Terminal.app.
    #[cfg(unix)]
    cmd.arg("-l");
    if let Some(dir) = cwd {
        if std::path::Path::new(&dir).is_dir() {
            cmd.cwd(dir);
        }
    }
    cmd.env("TERM", "xterm-256color");
    // Lets the opt-in status line bridge (meter_bridge.rs) file what Claude
    // Code reports under this terminal's id.
    if let Some(dir) = crate::meter_bridge::dir() {
        cmd.env("PLAYDOWN_TERM_ID", id);
        cmd.env("PLAYDOWN_METER_DIR", dir);
    }
    // Exit-code reporting, zsh only. If the shim can't be set up, the shell
    // simply starts without it.
    if integrate && wants_zsh_shim(&shell) {
        if let Some(dir) = zsh_shim_dir(app) {
            if let Some(user) = std::env::var_os("ZDOTDIR") {
                cmd.env("PLAYDOWN_USER_ZDOTDIR", user);
            }
            cmd.env("ZDOTDIR", dir);
        }
    }

    let child = pair.slave.spawn_command(cmd).map_err(|e| e.to_string())?;
    drop(pair.slave);

    let mut reader = pair.master.try_clone_reader().map_err(|e| e.to_string())?;
    let writer = pair.master.take_writer().map_err(|e| e.to_string())?;

    let app2 = app.clone();
    let hub2 = hub.clone();
    let sid = id.to_string();
    let out_event = format!("term://{id}");
    let exit_event = format!("term-exit://{id}");
    std::thread::spawn(move || {
        let mut buf = [0u8; 8192];
        loop {
            match reader.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    // Emit raw bytes (base64) — decoding UTF-8 per chunk would
                    // corrupt multi-byte glyphs split across read boundaries.
                    // xterm.write(Uint8Array) decodes statefully across writes.
                    let b64 = base64::engine::general_purpose::STANDARD.encode(&buf[..n]);
                    let _ = app2.emit(&out_event, b64);
                    // Tee to the remote bridge (scrollback + live stream).
                    crate::bridge::push_output(&hub2, &sid, &buf[..n]);
                }
            }
        }
        let _ = app2.emit(&exit_event, ());
    });

    state.0.lock().unwrap().insert(
        id.to_string(),
        Session {
            kind: Kind::Local {
                master: pair.master,
                writer,
                child,
            },
            window: window.to_string(),
        },
    );
    Ok(())
}

#[tauri::command]
pub fn term_write(state: State<TerminalState>, id: String, data: String) -> Result<(), String> {
    // Ignore "no session" (a late write after close is harmless).
    let _ = state.write_bytes(&id, data.as_bytes());
    Ok(())
}

#[tauri::command]
pub fn term_resize(
    state: State<TerminalState>,
    id: String,
    cols: u16,
    rows: u16,
) -> Result<(), String> {
    let _ = state.resize_pty(&id, cols, rows); // late resize after close is harmless
    Ok(())
}

#[tauri::command]
pub fn term_close(
    state: State<TerminalState>,
    hub: State<crate::bridge::Hub>,
    id: String,
) -> Result<(), String> {
    close_session(&state, &hub, &id);
    Ok(())
}

/// Close a session (a late second close is harmless) and drop what the
/// remote bridge and the meters keep for it. False when it was not open.
pub fn close_session(state: &TerminalState, hub: &crate::bridge::Hub, id: &str) -> bool {
    let s = state.0.lock().unwrap().remove(id);
    let was_open = s.is_some();
    if let Some(s) = s {
        TerminalState::end(id, s);
    }
    crate::bridge::drop_session(hub, id);
    crate::meter_bridge::forget(id);
    was_open
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A program that reads its keys raw never sees Ctrl+C as a signal; the
    /// `interrupt` op signals the foreground process group itself.
    #[cfg(unix)]
    #[test]
    fn interrupt_signals_the_foreground_process_even_when_keys_are_raw() {
        let pair = native_pty_system()
            .openpty(PtySize { rows: 24, cols: 80, pixel_width: 0, pixel_height: 0 })
            .unwrap();
        let mut cmd = CommandBuilder::new("/bin/sh");
        // Raw keys (no ISIG): a typed Ctrl+C would be just a byte. Exit 7 on SIGINT.
        cmd.args(["-c", "stty raw -echo; trap 'exit 7' INT; echo ready; while :; do sleep 0.1; done"]);
        let child = pair.slave.spawn_command(cmd).unwrap();
        drop(pair.slave);
        let mut reader = pair.master.try_clone_reader().unwrap();
        let writer = pair.master.take_writer().unwrap();
        // Wait until the trap is set.
        let mut seen = Vec::new();
        let mut buf = [0u8; 256];
        while !String::from_utf8_lossy(&seen).contains("ready") {
            let n = reader.read(&mut buf).unwrap();
            assert!(n > 0, "the shell ended early");
            seen.extend_from_slice(&buf[..n]);
        }
        std::thread::spawn(move || while reader.read(&mut buf).is_ok_and(|n| n > 0) {});
        let state = TerminalState::default();
        state.0.lock().unwrap().insert(
            "t1".into(),
            Session { kind: Kind::Local { master: pair.master, writer, child }, window: "main".into() },
        );
        assert!(state.interrupt("nope").is_err());
        state.interrupt("t1").unwrap();
        let mut s = state.0.lock().unwrap().remove("t1").unwrap();
        let Kind::Local { child, .. } = &mut s.kind else { unreachable!() };
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        let status = loop {
            if let Some(st) = child.try_wait().unwrap() {
                break st;
            }
            if std::time::Instant::now() > deadline {
                let _ = child.kill();
                let _ = child.wait();
                panic!("SIGINT did not reach the program");
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        };
        assert_eq!(status.exit_code(), 7);
    }

    #[test]
    fn redraw_signals_the_foreground_process_without_a_size_change() {
        let pair = native_pty_system()
            .openpty(PtySize { rows: 24, cols: 80, pixel_width: 0, pixel_height: 0 })
            .unwrap();
        let mut cmd = CommandBuilder::new("/bin/sh");
        // Exit 9 on SIGWINCH, as a full-screen program would redraw.
        cmd.args(["-c", "trap 'exit 9' WINCH; echo ready; while :; do sleep 0.1; done"]);
        let child = pair.slave.spawn_command(cmd).unwrap();
        drop(pair.slave);
        let mut reader = pair.master.try_clone_reader().unwrap();
        let writer = pair.master.take_writer().unwrap();
        let mut seen = Vec::new();
        let mut buf = [0u8; 256];
        while !String::from_utf8_lossy(&seen).contains("ready") {
            let n = reader.read(&mut buf).unwrap();
            assert!(n > 0, "the shell ended early");
            seen.extend_from_slice(&buf[..n]);
        }
        std::thread::spawn(move || while reader.read(&mut buf).is_ok_and(|n| n > 0) {});
        let state = TerminalState::default();
        state.0.lock().unwrap().insert(
            "t1".into(),
            Session { kind: Kind::Local { master: pair.master, writer, child }, window: "main".into() },
        );
        assert!(state.redraw("nope").is_err());
        assert!(state.redraw("t1").unwrap(), "the foreground group got the signal");
        let mut s = state.0.lock().unwrap().remove("t1").unwrap();
        let Kind::Local { child, master, .. } = &mut s.kind else { unreachable!() };
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        let status = loop {
            if let Some(st) = child.try_wait().unwrap() {
                break st;
            }
            if std::time::Instant::now() > deadline {
                let _ = child.kill();
                let _ = child.wait();
                panic!("SIGWINCH did not reach the program");
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        };
        assert_eq!(status.exit_code(), 9);
        let size = master.get_size().unwrap();
        assert_eq!((size.cols, size.rows), (80, 24), "the size is left as it was");
    }

    #[test]
    fn only_zsh_gets_the_shim() {
        assert!(wants_zsh_shim("/bin/zsh"));
        assert!(wants_zsh_shim("/opt/homebrew/bin/zsh"));
        assert!(!wants_zsh_shim("/bin/bash"));
        assert!(!wants_zsh_shim("/usr/bin/fish"));
        assert!(!wants_zsh_shim("powershell.exe"));
    }

    #[test]
    fn the_embedded_shim_is_valid_zsh() {
        assert!(ZSH_SHIM.contains("133;D;"));
        // Never leave the shim's ZDOTDIR behind for the user's own startup files.
        assert!(ZSH_SHIM.contains("PLAYDOWN_USER_ZDOTDIR"));
        let Some(zsh) = crate::proc::find_tool("zsh") else {
            return;
        };
        let dir = std::env::temp_dir().join(format!("pdshim-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join(".zshenv");
        std::fs::write(&file, ZSH_SHIM).unwrap();
        let ok = std::process::Command::new(zsh)
            .arg("-n")
            .arg(&file)
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        let _ = std::fs::remove_dir_all(&dir);
        assert!(ok, "zsh -n rejected the shim");
    }
}
