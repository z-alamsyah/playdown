use base64::Engine;
use portable_pty::{native_pty_system, Child, CommandBuilder, MasterPty, PtySize};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, State};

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
) -> Result<(), String> {
    let label = window.label().to_string();
    let Some(host) = server else {
        return open_local(&app, &state, &hub, &id, cwd, cols, rows, &label);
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

    let mut cmd = CommandBuilder::new(default_shell_path());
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
    let s = state.0.lock().unwrap().remove(&id);
    if let Some(s) = s {
        TerminalState::end(&id, s);
    }
    crate::bridge::drop_session(&hub, &id);
    Ok(())
}
