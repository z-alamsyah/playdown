//! The engine's own socket, `engine.sock`: for Playdown Desktop, the menu bar
//! and the command line on this computer. Whoever can open it is the person the
//! engine runs as, so there is no token and nothing to pair.
//!
//! The same HTTP and WebSocket messages as for a phone, answered by the same
//! code (`remote::web::client`).
//!
//! An agent runs as that person too. What comes from inside one of the engine's
//! own sessions may therefore look only: it cannot say yes to its own question,
//! or let someone in. This is a hurdle, not a wall: a program that takes care to
//! hide where it came from is not recognised, and can change the person's files
//! anyway.

use crate::remote::web::{asks_for_more, client, info, own_file, AppState, Who};
use crate::scenario::Scenario;
use crate::ws::Upgrade;
use axum::extract::connect_info::{ConnectInfo, Connected};
use axum::extract::{Query, State};
use axum::http::HeaderMap;
use axum::response::Response;
use axum::routing::get;
use axum::serve::{IncomingStream, Listener};
use axum::Router;
use std::collections::HashMap;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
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
        .route("/file", get(file))
        .with_state(state);
    let app = app.into_make_service_with_connect_info::<Peer>();
    axum::serve(listener, app).await
}

/// Which process connected, as the system says.
#[derive(Debug, Clone, Copy)]
pub struct Peer(Option<libc::pid_t>);

impl Peer {
    fn who(self) -> Who {
        let engine = std::process::id() as libc::pid_t;
        match self.0 {
            Some(pid) if !crate::proc::is_inside(pid, engine) => Who::Owner(pid),
            _ => Who::Session,
        }
    }
}

impl Connected<IncomingStream<'_, OwnersOnly>> for Peer {
    fn connect_info(stream: IncomingStream<'_, OwnersOnly>) -> Peer {
        *stream.remote_addr()
    }
}

async fn ws(
    ws: Upgrade,
    ConnectInfo(peer): ConnectInfo<Peer>,
    Query(q): Query<HashMap<String, String>>,
    State(st): State<AppState>,
) -> Response {
    let (more, who) = (asks_for_more(&q), peer.who());
    ws.on_upgrade(move |socket| client(socket, st, who, "local", true, more))
}

/// A file as it is, of any size: `GET /file?path=`, with `&node=` of another
/// computer of the group. A phone gets it with its token.
async fn file(
    ConnectInfo(peer): ConnectInfo<Peer>,
    Query(q): Query<HashMap<String, String>>,
    State(st): State<AppState>,
    headers: HeaderMap,
) -> Response {
    own_file(&st, matches!(peer.who(), Who::Session), &q, &headers).await
}

/// Takes connections from programs of this person only, should the file
/// permissions ever let another one through.
pub struct OwnersOnly(UnixListener, Option<Scenario>);

impl Listener for OwnersOnly {
    type Io = Line;
    type Addr = Peer;

    async fn accept(&mut self) -> (Line, Peer) {
        // SAFETY: only reads this process's user.
        let me = unsafe { libc::geteuid() };
        loop {
            let (stream, _) = Listener::accept(&mut self.0).await;
            let peer = stream.peer_cred();
            if let Some(peer) = peer.ok().filter(|peer| peer.uid() == me) {
                return (line(stream, self.1), Peer(peer.pid()));
            }
            crate::log::line("[local] refused a connection of another user");
        }
    }

    fn local_addr(&self) -> std::io::Result<Peer> {
        Ok(Peer(None))
    }
}
