//! The engine's own socket, `engine.sock`: for Playdown Desktop, the menu bar
//! and the command line on this computer. Whoever can open it is the person the
//! engine runs as, so there is no token and nothing to pair.
//!
//! The same HTTP and WebSocket messages as for a phone, answered by the same
//! code (`remote::web::client`).

use crate::remote::web::{asks_for_more, client, info, split_ws, AppState, Who};
use crate::scenario::Scenario;
use axum::extract::ws::WebSocketUpgrade;
use axum::extract::{Query, State};
use axum::response::Response;
use axum::routing::get;
use axum::serve::Listener;
use axum::Router;
use std::collections::HashMap;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use tokio::net::unix::SocketAddr;
use tokio::net::UnixListener;

/// The demo can make a connection worse than it is.
#[cfg(feature = "demo")]
use crate::scenario::line::{line, Line};
#[cfg(not(feature = "demo"))]
type Line = tokio::net::UnixStream;
#[cfg(not(feature = "demo"))]
fn line(stream: Line, _: Option<Scenario>) -> Line {
    stream
}

/// Listen on `path`. The caller holds the engine's lock, so a socket that is
/// there already was left by an engine that is gone.
pub fn bind(path: &Path, scenario: Option<Scenario>) -> std::io::Result<OwnersOnly> {
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    let listener = UnixListener::bind(path)?;
    // Its folder is closed to others already; this closes the socket as well.
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
    Ok(OwnersOnly(listener, scenario))
}

pub async fn serve(listener: OwnersOnly, state: AppState) -> std::io::Result<()> {
    let app = Router::new()
        .route("/info", get(info))
        .route("/ws", get(ws))
        .with_state(state);
    axum::serve(listener, app).await
}

async fn ws(
    ws: WebSocketUpgrade,
    Query(q): Query<HashMap<String, String>>,
    State(st): State<AppState>,
) -> Response {
    let more = asks_for_more(&q);
    ws.on_upgrade(move |socket| client(split_ws(socket), st, Who::Owner, "local", true, more))
}

/// Takes connections from programs of this person only, should the file
/// permissions ever let another one through.
pub struct OwnersOnly(UnixListener, Option<Scenario>);

impl Listener for OwnersOnly {
    type Io = Line;
    type Addr = SocketAddr;

    async fn accept(&mut self) -> (Line, SocketAddr) {
        // SAFETY: only reads this process's user.
        let me = unsafe { libc::geteuid() };
        loop {
            let (stream, addr) = Listener::accept(&mut self.0).await;
            if stream.peer_cred().is_ok_and(|other| other.uid() == me) {
                return (line(stream, self.1), addr);
            }
            crate::log::line("[local] refused a connection of another user");
        }
    }

    fn local_addr(&self) -> std::io::Result<SocketAddr> {
        self.0.local_addr()
    }
}
