//! The engine's port: phones, tablets and browsers come in here, what Tailscale
//! passes on from the HTTPS address, and the computers of the group.
//!
//! It is open only while the person wants it (`remoteAccess`) and Tailscale
//! runs, on the addresses that Tailscale gave this computer and on loopback.
//! No other network gets in, and there is no setting for one.

use crate::api::Api;
use crate::home::BESIDE;
use crate::link::master::Computers;
use crate::remote::https::{self, State};
use crate::remote::web::{routes, AppState};
use axum::serve::{Listener, ListenerExt};
use std::future::Future;
use std::io::{Error, ErrorKind};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::{Duration, Instant};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{mpsc, watch};
use tokio::task::{JoinHandle, JoinSet};

/// Phones know the one of the Playdown before 2.0, which is 7423.
const PORT: u16 = if BESIDE { 7424 } else { 7423 };

/// How often it is looked at whether Tailscale came or went.
const LOOK_EVERY: Duration = Duration::from_secs(3);
/// How soon Tailscale is asked again when that did not get the port open.
const ASK_AGAIN: Duration = Duration::from_secs(5);

/// For the tests, in development builds only: another port, and a folder with a
/// made-up Tailscale in it (`addresses`, one a line, and the command).
pub const PORT_ENV: &str = "PLAYDOWN_ENGINE_PORT";
pub const TAILNET_ENV: &str = "PLAYDOWN_ENGINE_TAILNET";

pub fn made_up() -> Option<PathBuf> {
    let dir = std::env::var_os(TAILNET_ENV).filter(|_| cfg!(feature = "demo"));
    dir.map(PathBuf::from)
}

fn port() -> u16 {
    let given = std::env::var(PORT_ENV).ok();
    let given = given.filter(|_| cfg!(feature = "demo"));
    given.and_then(|port| port.parse().ok()).unwrap_or(PORT)
}

/// Where another engine is: at the port of this one, when that is not said.
pub fn with_port(addr: &str) -> String {
    if let Ok(ip) = addr.parse::<IpAddr>() {
        return SocketAddr::new(ip, port()).to_string();
    }
    match addr.rsplit_once(':') {
        Some((_, port)) if port.parse::<u16>().is_ok() => addr.into(),
        _ => format!("{addr}:{}", port()),
    }
}

/// An address Tailscale gives out: 100.64.0.0/10 or fd7a:115c:a1e0::/48. Others
/// use the first one too, so an address of this computer has to be known to
/// Tailscale as well.
pub fn in_tailnet(ip: IpAddr) -> bool {
    match ip.to_canonical() {
        IpAddr::V4(ip) => ip.octets()[0] == 100 && (64..128).contains(&ip.octets()[1]),
        IpAddr::V6(ip) => ip.segments()[..3] == [0xfd7a, 0x115c, 0xa1e0],
    }
}

/// The addresses of this computer that can be Tailscale's.
fn own() -> Vec<IpAddr> {
    let mut all: Vec<IpAddr> = match made_up() {
        Some(dir) => {
            let text = std::fs::read_to_string(dir.join("addresses")).unwrap_or_default();
            text.lines().filter_map(|ip| ip.parse().ok()).collect()
        }
        // On a link of its own, not on a network that hands these out.
        None => crate::remote::own_addrs()
            .into_iter()
            .filter(|(ip, p2p)| *p2p && in_tailnet(*ip))
            .map(|(ip, _)| ip)
            .collect(),
    };
    all.sort();
    all
}

fn error(error: &str, hint: &str) -> State {
    State::Error {
        error: error.into(),
        hint: hint.into(),
    }
}

fn no_tailscale() -> State {
    if https::is_installed() {
        error(
            "Tailscale is not running.",
            "Start Tailscale on this computer. Remote access comes back by itself once it is up.",
        )
    } else {
        error(
            "Tailscale is not installed on this computer.",
            "Install Tailscale and sign in. Remote access turns on by itself after that.",
        )
    }
}

/// Keep the port as the settings say, until the task is aborted: every
/// connection ends then.
pub fn keep(api: Arc<Api>, state: AppState, computers: Arc<Computers>) -> JoinHandle<()> {
    let mut keeper = Keeper {
        api,
        state,
        computers,
        port: port(),
        open: None,
        asked: None,
        said: State::Off,
        https: Https::Off,
        in_tailscale: false,
        job: JoinSet::new(),
    };
    tokio::spawn(async move {
        let mut access = keeper.api.access();
        loop {
            keeper.look().await;
            let again = async {
                match keeper.said {
                    State::Off => std::future::pending().await,
                    _ => tokio::time::sleep(LOOK_EVERY).await,
                }
            };
            tokio::select! {
                _ = access.changed() => {}
                _ = again => {}
            }
        }
    })
}

struct Keeper {
    api: Arc<Api>,
    state: AppState,
    computers: Arc<Computers>,
    port: u16,
    open: Option<Open>,
    /// Tailscale was asked about these addresses, then.
    asked: Option<(Vec<IpAddr>, Instant)>,
    said: State,
    https: Https,
    /// The HTTPS address was set up, and not taken away again.
    in_tailscale: bool,
    /// The `tailscale` command at work for it.
    job: JoinSet<()>,
}

/// What the HTTPS address should be.
#[derive(Debug, Clone, PartialEq)]
enum Https {
    Off,
    /// Wanted, but the port is not open, and this is why.
    Down(State),
    On,
}

impl Keeper {
    async fn look(&mut self) {
        // A Member has no port, whatever its settings say.
        let on = self.api.settings.is_on("remoteAccess") && self.api.master().is_none();
        let (now, at) = if on {
            self.opened().await
        } else {
            (self.open, self.asked) = (None, None);
            (State::Off, Vec::new())
        };
        let https = match &now {
            _ if !on || !self.api.settings.is_on("remoteHttps") => Https::Off,
            State::Ready { .. } => Https::On,
            why => Https::Down(why.clone()),
        };
        let gone = !matches!(now, State::Ready { .. });
        if gone {
            self.turn_https(https.clone()).await;
        }
        if now != self.said {
            self.said = now.clone();
            self.api.set_network(now, at);
        }
        self.turn_https(https).await;
    }

    /// The port is open, or this is why it cannot be. With the addresses for
    /// an app.
    async fn opened(&mut self) -> (State, Vec<(String, &'static str)>) {
        let there = own();
        let as_before = match (&self.open, &self.asked) {
            (Some(open), _) => open.of == there,
            (None, Some((asked, when))) => *asked == there && when.elapsed() < ASK_AGAIN,
            (None, None) => false,
        };
        if as_before {
            return (self.said.clone(), Vec::new());
        }
        (self.open, self.asked) = (None, None);
        if there.is_empty() {
            return (no_tailscale(), Vec::new());
        }
        self.asked = Some((there.clone(), Instant::now()));
        let at = match https::addresses().await {
            Ok(known) => {
                let known = there.iter().filter(|ip| known.contains(ip));
                known.copied().collect::<Vec<_>>()
            }
            Err(why) => return (why, Vec::new()),
        };
        let Some(first) = at.first() else {
            return (no_tailscale(), Vec::new());
        };
        let first = SocketAddr::new(*first, self.port);
        match Open::at(there, &at, self.port, &self.state, &self.computers).await {
            Ok(open) => {
                self.open = Some(open);
                let apps = at.iter().filter(|ip| ip.is_ipv4()).map(|ip| {
                    let addr = SocketAddr::new(*ip, self.port);
                    (addr.to_string(), "tailscale")
                });
                let url = format!("http://{first}/");
                (State::Ready { url }, apps.collect())
            }
            Err(e) if e.kind() == ErrorKind::AddrInUse => {
                let what = format!("Port {} is used by another program.", self.port);
                (error(&what, "Close that program."), Vec::new())
            }
            Err(e) => {
                let what = format!("Port {} cannot be opened: {e}", self.port);
                (error(&what, "It is tried again."), Vec::new())
            }
        }
    }

    async fn turn_https(&mut self, want: Https) {
        if want == self.https {
            return;
        }
        // Dropping it ends the command it waits for.
        self.job.shutdown().await;
        self.https = want;
        let (control, port) = (self.api.control.clone(), self.port);
        match &self.https {
            Https::Down(why) => control.set_https(why.clone()),
            Https::On => {
                self.in_tailscale = true;
                control.set_https(State::Starting);
                self.job.spawn(async move {
                    let now = https::ensure(port).await;
                    control.set_https(now);
                });
            }
            Https::Off => {
                control.set_https(State::Off);
                if !std::mem::take(&mut self.in_tailscale) {
                    return;
                }
                self.job.spawn(async move {
                    if let Err(why) = https::off(port).await {
                        let what = "The HTTPS address is still set up in Tailscale.";
                        control.set_https(error(what, &why));
                    }
                });
            }
        }
    }
}

/// The open port. Dropping it closes the port, and every connection with it.
struct Open {
    /// The addresses of this computer it was opened for.
    of: Vec<IpAddr>,
    _serving: JoinSet<()>,
    _held: watch::Sender<()>,
}

impl Open {
    async fn at(
        of: Vec<IpAddr>,
        at: &[IpAddr],
        port: u16,
        state: &AppState,
        computers: &Arc<Computers>,
    ) -> Result<Open, Error> {
        let (held, holds) = watch::channel(());
        let mut serving = JoinSet::new();
        let mut all = vec![IpAddr::V4(Ipv4Addr::LOCALHOST)];
        all.extend(at.iter().filter(|ip| !ip.is_loopback()));
        for ip in all {
            let door = Door {
                listener: TcpListener::bind((ip, port)).await?,
                holds: holds.clone(),
            };
            let at = door.listener.local_addr()?;
            let (devices, come) = mpsc::channel(16);
            serving.spawn(door.sort(computers.clone(), devices));
            // A page is many small messages: they are not held back to fill a
            // packet.
            let devices = Devices { at, come }.tap_io(Held::at_once);
            let app = routes(state.clone()).into_make_service_with_connect_info::<SocketAddr>();
            serving.spawn(async move {
                let _ = axum::serve(devices, app).await;
            });
        }
        Ok(Open {
            of,
            _serving: serving,
            _held: held,
        })
    }
}

/// Lets in who comes over Tailscale, or from this computer itself. Someone on
/// the same Wi-Fi can send to an address of Tailscale too.
struct Door {
    listener: TcpListener,
    holds: watch::Receiver<()>,
}

impl Door {
    async fn next(&mut self) -> (Held, SocketAddr) {
        loop {
            let (stream, peer) = Listener::accept(&mut self.listener).await;
            if peer.ip().is_loopback() || in_tailnet(peer.ip()) {
                let held = Held {
                    stream,
                    reading: Until::over(self.holds.clone()),
                    writing: Until::over(self.holds.clone()),
                };
                return (held, peer);
            }
        }
    }

    /// Computers of the group speak TLS here, devices HTTP. What a device gets
    /// is the same as if there were only devices.
    async fn sort(mut self, computers: Arc<Computers>, devices: mpsc::Sender<(Held, SocketAddr)>) {
        /// Of TLS. No HTTP request begins with it.
        const HANDSHAKE: u8 = 0x16;
        let mut coming = JoinSet::new();
        loop {
            tokio::select! {
                (mut held, peer) = self.next() => {
                    let (computers, devices) = (computers.clone(), devices.clone());
                    coming.spawn(async move {
                        let mut first = [0];
                        match held.stream.peek(&mut first).await {
                            Ok(1) if first[0] == HANDSHAKE => {
                                held.at_once();
                                computers.come_in(held).await;
                            }
                            Ok(1) => {
                                let _ = devices.send((held, peer)).await;
                            }
                            _ => {}
                        }
                    });
                }
                Some(_) = coming.join_next() => {}
            }
        }
    }
}

/// The connections that are not for the group.
struct Devices {
    at: SocketAddr,
    come: mpsc::Receiver<(Held, SocketAddr)>,
}

impl Listener for Devices {
    type Io = Held;
    type Addr = SocketAddr;

    async fn accept(&mut self) -> (Held, SocketAddr) {
        match self.come.recv().await {
            Some(come) => come,
            // The door is gone, and this with it.
            None => std::future::pending().await,
        }
    }

    fn local_addr(&self) -> std::io::Result<SocketAddr> {
        Ok(self.at)
    }
}

/// A connection for as long as the port is open.
struct Held {
    stream: TcpStream,
    // One each: they can be waited for in two tasks.
    reading: Until,
    writing: Until,
}

impl Held {
    fn at_once(&mut self) {
        let _ = self.stream.set_nodelay(true);
    }
}

struct Until(Option<Pin<Box<dyn Future<Output = ()> + Send>>>);

impl Until {
    fn over(mut holds: watch::Receiver<()>) -> Until {
        Until(Some(Box::pin(async move {
            while holds.changed().await.is_ok() {}
        })))
    }

    fn check(&mut self, cx: &mut Context<'_>) -> Result<(), Error> {
        if let Some(over) = &mut self.0 {
            if over.as_mut().poll(cx).is_pending() {
                return Ok(());
            }
            self.0 = None;
        }
        Err(Error::new(ErrorKind::ConnectionAborted, "the port closed"))
    }
}

impl AsyncRead for Held {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<Result<(), Error>> {
        self.reading.check(cx)?;
        Pin::new(&mut self.stream).poll_read(cx, buf)
    }
}

impl AsyncWrite for Held {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<Result<usize, Error>> {
        self.writing.check(cx)?;
        Pin::new(&mut self.stream).poll_write(cx, buf)
    }

    fn poll_write_vectored(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bufs: &[std::io::IoSlice<'_>],
    ) -> Poll<Result<usize, Error>> {
        self.writing.check(cx)?;
        Pin::new(&mut self.stream).poll_write_vectored(cx, bufs)
    }

    fn is_write_vectored(&self) -> bool {
        self.stream.is_write_vectored()
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Result<(), Error>> {
        Pin::new(&mut self.stream).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Result<(), Error>> {
        Pin::new(&mut self.stream).poll_shutdown(cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_without_a_port_has_that_of_an_engine() {
        for (addr, with) in [
            ("100.64.0.9", "100.64.0.9:"),
            ("mini", "mini:"),
            ("fd7a:115c:a1e0::1", "[fd7a:115c:a1e0::1]:"),
        ] {
            assert_eq!(with_port(addr), format!("{with}{PORT}"));
        }
        for addr in [
            "100.64.0.9:7",
            "mini.example.ts.net:7",
            "[fd7a:115c:a1e0::1]:9",
        ] {
            assert_eq!(with_port(addr), addr);
        }
    }

    #[test]
    fn only_what_tailscale_gives_out_is_let_in() {
        for (ip, is) in [
            ("100.64.0.1", true),
            ("100.127.255.254", true),
            ("::ffff:100.90.1.2", true),
            ("fd7a:115c:a1e0::1", true),
            ("100.63.0.1", false),
            ("100.128.0.1", false),
            ("192.168.1.20", false),
            ("10.0.0.7", false),
            ("169.254.7.7", false),
            ("fd7a:115c:a1e1::1", false),
            ("fe80::1", false),
        ] {
            assert_eq!(in_tailnet(ip.parse().unwrap()), is, "{ip}");
        }
    }
}
