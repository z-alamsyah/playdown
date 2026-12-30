//! The running engine: takes the lock, opens the socket, says that it is ready
//! and serves until it is told to stop.

use crate::home::Home;
use crate::lock::{Lock, Running};
use crate::remote::bridge::{self, Hub};
use crate::remote::control::Control;
use crate::remote::devices::Devices;
use crate::remote::https;
use crate::remote::web::AppState;
use crate::remote::webtab::WebTab;
use crate::{local, log};
use rand::RngCore;
use std::io::Write;
use std::sync::Arc;
use std::time::Duration;
use tokio::signal::unix::{signal, SignalKind};

/// What the engine says to the `start` that waits for it, on its stdout: one of
/// these, or why it cannot run.
pub const READY: &str = "ready";
pub const BUSY: &str = "busy";

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Mode {
    /// Runs until it is told to stop.
    Engine,
    /// Made-up content, no port.
    Demo,
}

impl Mode {
    pub fn name(self) -> &'static str {
        match self {
            Mode::Engine => "engine",
            Mode::Demo => "demo",
        }
    }
}

/// Be the engine, until it is told to stop.
pub fn run(demo: bool) -> Result<(), String> {
    let ran = Home::find(demo).and_then(|home| {
        home.create()?;
        let lock = Lock::take(&home.lock())
            .map_err(|e| format!("cannot lock {}: {e}", home.lock().display()))?;
        let Some(lock) = lock else {
            tell(BUSY);
            return Ok(());
        };
        log::init(home.log());
        hold(home, lock, if demo { Mode::Demo } else { Mode::Engine })
    });
    if let Err(why) = &ran {
        tell(why);
    }
    ran
}

/// To the waiting `start`. It may have gone: that is no reason to stop.
fn tell(word: &str) {
    let mut out = std::io::stdout();
    let _ = writeln!(out, "{}", word.replace('\n', " "));
    let _ = out.flush();
}

fn hold(home: Home, mut lock: Lock, mode: Mode) -> Result<(), String> {
    let cores = std::thread::available_parallelism().map_or(2, usize::from);
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(cores.clamp(2, 4))
        .enable_all()
        .build()
        .map_err(|e| format!("cannot start: {e}"))?;
    let served = runtime.block_on(serve(&home, &mut lock, mode));
    // Whoever looks from here on finds no engine they could still use.
    lock.clear();
    runtime.shutdown_timeout(Duration::from_secs(1));
    served
}

async fn serve(home: &Home, lock: &mut Lock, mode: Mode) -> Result<(), String> {
    // Before anything is started, so nothing is left behind by a stop that
    // comes early.
    let no = |e: std::io::Error| format!("cannot listen for signals: {e}");
    let mut stop = signal(SignalKind::terminate()).map_err(no)?;
    let mut interrupt = signal(SignalKind::interrupt()).map_err(no)?;

    let source = Source::start(home, mode).await?;
    let state = state(home, &source);
    let sock = home.sock();
    let listener = match local::bind(&sock) {
        Ok(listener) => listener,
        Err(e) => {
            source.stop(true).await;
            return Err(format!("cannot open {}: {e}", sock.display()));
        }
    };
    let me = Running {
        pid: std::process::id(),
        version: env!("CARGO_PKG_VERSION").into(),
        mode: mode.name().into(),
    };
    let ready = lock
        .write(&me)
        .map_err(|e| format!("cannot write {}: {e}", home.lock().display()));
    let ended = match ready {
        Err(why) => Err(why),
        Ok(()) => {
            log::line(&format!(
                "[engine] {} started, {} mode",
                me.version, me.mode
            ));
            tell(READY);
            let mut look = tokio::time::interval(log::LOOK_EVERY);
            let serving = local::serve(listener, state);
            tokio::pin!(serving);
            loop {
                tokio::select! {
                    _ = stop.recv() => break Ok(()),
                    _ = interrupt.recv() => break Ok(()),
                    ended = &mut serving => break Err(format!("the socket closed: {ended:?}")),
                    _ = look.tick() => {
                        log::tidy();
                        if !lock.is_at(&home.lock()) {
                            break Err("its folder was removed".into());
                        }
                    }
                }
            }
        }
    };
    // Not what another engine has in a new folder of that name.
    let ours = lock.is_at(&home.lock());
    if ours {
        let _ = std::fs::remove_file(&sock);
    }
    source.stop(ours).await;
    match &ended {
        Ok(()) => log::line("[engine] stopped"),
        Err(why) => log::line(&format!("[engine] stopped: {why}")),
    }
    ended
}

/// Where the sessions come from. None of the engine's own yet.
struct Source {
    hub: Arc<Hub>,
    /// The home folder that clients are told.
    person: Option<String>,
    #[cfg(feature = "demo")]
    demo: Option<crate::demo::Demo>,
}

impl Source {
    #[cfg_attr(not(feature = "demo"), allow(unused_variables))]
    async fn start(home: &Home, mode: Mode) -> Result<Source, String> {
        match mode {
            #[cfg(feature = "demo")]
            Mode::Demo => {
                let demo = crate::demo::Demo::start(home).await?;
                Ok(Source {
                    hub: demo.hub.clone(),
                    person: Some(demo.dir.display().to_string()),
                    demo: Some(demo),
                })
            }
            _ => Ok(Source {
                hub: bridge::without_sessions(),
                person: std::env::var("HOME").ok().filter(|h| h.starts_with('/')),
                #[cfg(feature = "demo")]
                demo: None,
            }),
        }
    }

    /// `tidy`: also remove the files it made to run.
    #[cfg_attr(not(feature = "demo"), allow(unused_variables))]
    async fn stop(self, tidy: bool) {
        #[cfg(feature = "demo")]
        if let Some(demo) = self.demo {
            demo.stop(tidy).await;
        }
    }
}

fn state(home: &Home, source: &Source) -> AppState {
    let mut bytes = [0u8; 16];
    rand::thread_rng().fill_bytes(&mut bytes);
    let token: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    // Port 0: none is open.
    let control = Control::new(
        false,
        false,
        token.clone(),
        0,
        Devices::load(home.devices()),
        https::State::Off,
    );
    // Nothing runs until a browser page opens an address in it.
    let web = WebTab::new(home.web_profile(), None);
    AppState::new(
        token,
        source.hub.clone(),
        false,
        control,
        web,
        source.person.clone(),
    )
}
