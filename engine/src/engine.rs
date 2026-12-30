//! The running engine: takes the lock, opens the socket, says that it is ready
//! and serves until it is told to stop.

use crate::api::{Api, Parts};
use crate::desk::{self, Desk};
use crate::group::Group;
use crate::home::Home;
use crate::life::Life;
use crate::lock::Lock;
use crate::remote::bridge::Hub;
use crate::remote::control::Control;
use crate::remote::devices::Devices;
use crate::remote::https;
use crate::remote::web::AppState;
use crate::remote::webtab::WebTab;
use crate::scenario::Scenario;
use crate::settings::Settings;
use crate::{launch, local, log, port};
use rand::RngCore;
use serde_json::json;
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::signal::unix::{signal, SignalKind};

/// What the engine says to the `start` that waits for it, on its stdout: one of
/// these, or why it cannot run.
pub const READY: &str = "ready";
pub const BUSY: &str = "busy";

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Mode {
    /// Lives as long as Playdown Desktop holds it (`life.rs`).
    Default,
    /// Runs until it is told to stop.
    Engine,
    /// Made-up content, no port.
    Demo,
}

impl Mode {
    pub fn name(self) -> &'static str {
        match self {
            Mode::Default => "default",
            Mode::Engine => "engine",
            Mode::Demo => "demo",
        }
    }
}

/// Be the engine, until it is told to stop. `for_desktop`: or until Playdown
/// Desktop lets go of it.
pub fn run(demo: bool, for_desktop: bool, scenario: Option<Scenario>) -> Result<(), String> {
    let ran = Home::find(demo).and_then(|home| {
        home.create()?;
        let lock = Lock::take(&home.lock())
            .map_err(|e| format!("cannot lock {}: {e}", home.lock().display()))?;
        let Some(lock) = lock else {
            tell(BUSY);
            launch::leave(&home);
            return Ok(());
        };
        log::init(home.log()).map_err(|e| format!("cannot write {}: {e}", home.log().display()))?;
        std::env::set_current_dir(home.dir())
            .map_err(|e| format!("cannot use {}: {e}", home.dir().display()))?;
        let mode = match (demo, for_desktop) {
            (true, _) => Mode::Demo,
            (_, true) => Mode::Default,
            _ => Mode::Engine,
        };
        hold(home, lock, mode, for_desktop, scenario)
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

fn hold(
    home: Home,
    lock: Lock,
    mode: Mode,
    for_desktop: bool,
    scenario: Option<Scenario>,
) -> Result<(), String> {
    let lock = Arc::new(Mutex::new(lock));
    let cores = std::thread::available_parallelism().map_or(2, usize::from);
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(cores.clamp(2, 4))
        .enable_all()
        .build()
        .map_err(|e| format!("cannot start: {e}"))?;
    let served = runtime.block_on(serve(&home, &lock, mode, for_desktop, scenario));
    // Whoever looks from here on finds no engine they could still use.
    lock.lock().unwrap().clear();
    runtime.shutdown_timeout(Duration::from_secs(1));
    // Still with the lock: until this is done nobody starts another one.
    launch::leave(&home);
    served
}

async fn serve(
    home: &Home,
    lock: &Arc<Mutex<Lock>>,
    mode: Mode,
    for_desktop: bool,
    scenario: Option<Scenario>,
) -> Result<(), String> {
    // Before anything is started, so nothing is left behind by a stop that
    // comes early.
    let no = |e: std::io::Error| format!("cannot listen for signals: {e}");
    let mut stop = signal(SignalKind::terminate()).map_err(no)?;
    let mut interrupt = signal(SignalKind::interrupt()).map_err(no)?;

    #[cfg(feature = "demo")]
    let anew = scenario.map(|scenario| crate::pretend_group::set(home, scenario));
    #[cfg(feature = "demo")]
    let anew = anew.transpose()?;
    // Where the engine keeps what it knows. A scenario begins without anything.
    #[cfg(feature = "demo")]
    let data = anew.as_ref().unwrap_or(home);
    #[cfg(not(feature = "demo"))]
    let data = home;
    let node = data
        .node()
        .map_err(|e| format!("cannot keep this computer's ID: {e}"))?;
    let (settings, broken) = read(data.settings(), Settings::load);
    let settings = Arc::new(settings);
    if mode != Mode::Demo {
        look_at_login(home, &settings);
    }
    let source = Source::start(data, mode, scenario, &settings).await?;
    let (mut state, broken_too) = state(data, &source.hub, source.person.clone());
    for old in [broken, broken_too].into_iter().flatten() {
        let trouble = json!({ "ev": "trouble", "kind": "data_reset", "path": old });
        source.hub.stand(trouble);
    }
    // Only the demo has other computers yet.
    let (group, wants) = Group::load(
        node.clone(),
        source.groups,
        data.group(),
        source.hub.clone(),
    );
    let in_group = source.groups.contains(&"group").then(|| group.clone());
    let life = Life::new(for_desktop, settings.is_on("keep"));
    let control = state.control();
    let api = Api::new(Parts {
        mode,
        groups: source.groups,
        node,
        home: home.clone(),
        lock: lock.clone(),
        hub: source.hub.clone(),
        control,
        settings,
        life,
        group: in_group,
    });
    api.control.start();
    state.api = Some(api.clone());
    #[cfg(feature = "demo")]
    let pretending = if mode == Mode::Demo {
        match Pretending::start(&api, &group, wants, data, scenario).await {
            Ok(pretending) => Some(pretending),
            Err(why) => {
                source.stop(true).await;
                return Err(why);
            }
        }
    } else {
        None
    };
    #[cfg(not(feature = "demo"))]
    drop((group, wants));
    let port = (mode != Mode::Demo).then(|| port::keep(api.clone(), state.clone()));
    let sock = home.sock();
    let listener = match local::bind(&sock, scenario) {
        Ok(listener) => listener,
        Err(e) => {
            source.stop(true).await;
            return Err(format!("cannot open {}: {e}", sock.display()));
        }
    };
    let ready = api
        .sign()
        .map_err(|e| format!("cannot write {}: {e}", home.lock().display()));
    let ended = match ready {
        Err(why) => Err(why),
        Ok(()) => {
            log::line(&format!(
                "[engine] {} started, {} mode",
                env!("CARGO_PKG_VERSION"),
                api.mode().name()
            ));
            tell(READY);
            let mut look = tokio::time::interval(log::LOOK_EVERY);
            let serving = local::serve(listener, state);
            tokio::pin!(serving);
            loop {
                tokio::select! {
                    _ = stop.recv() => break Ok(()),
                    _ = interrupt.recv() => break Ok(()),
                    _ = api.ended() => break Ok(()),
                    _ = api.life.over() => {
                        log::line("[engine] no Playdown Desktop holds it any more");
                        break Ok(());
                    }
                    ended = &mut serving => break Err(format!("the socket closed: {ended:?}")),
                    _ = look.tick() => {
                        log::tidy();
                        if !lock.lock().unwrap().is_at(&home.lock()) {
                            break Err("its folder was removed".into());
                        }
                    }
                }
            }
        }
    };
    // Nobody new comes in any more; whoever is there hears that this is no
    // crash.
    api.say_goodbye().await;
    if let Some(port) = port {
        port.abort();
        let _ = port.await;
    }
    // Not what another engine has in a new folder of that name.
    let ours = lock.lock().unwrap().is_at(&home.lock());
    #[cfg(feature = "demo")]
    if let Some(pretending) = pretending {
        pretending.stop(ours).await;
    }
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

/// "Start at login" is what the system has: the person can take it away there.
/// It also has to know the program under the name it goes by now.
fn look_at_login(home: &Home, settings: &Settings) {
    let on = launch::at_login(home).unwrap_or(false);
    let kept = if on {
        launch::set_at_login(home, true)
    } else {
        Ok(())
    };
    let set = settings.set("login", &on.into()).map(|_| ());
    if let Err(why) = kept.and(set) {
        log::line(&format!("[engine] start at login: {why}"));
    }
}

/// What the demo makes up around its content: phones, and other computers.
#[cfg(feature = "demo")]
struct Pretending {
    phones: tokio::task::JoinHandle<()>,
    others: crate::pretend_group::Others,
}

#[cfg(feature = "demo")]
impl Pretending {
    async fn start(
        api: &Arc<Api>,
        group: &Arc<Group>,
        wants: tokio::sync::mpsc::UnboundedReceiver<crate::group::Wanted>,
        home: &Home,
        scenario: Option<Scenario>,
    ) -> Result<Pretending, String> {
        use crate::{pretend::pretend, pretend_group::Others};
        let others = Others::start(api.clone(), group.clone(), wants, home, scenario).await?;
        let phones = pretend(api.clone(), group.clone(), others.server.clone());
        Ok(Pretending { phones, others })
    }

    async fn stop(self, tidy: bool) {
        self.phones.abort();
        self.others.stop(tidy).await;
    }
}

/// Where the sessions come from.
struct Source {
    hub: Arc<Hub>,
    /// What there is of CONTRACT.md K6 with these sessions.
    groups: &'static [&'static str],
    /// The home folder that clients are told.
    person: Option<String>,
    /// The engine's own.
    desk: Option<desk::Running>,
    #[cfg(feature = "demo")]
    demo: Option<crate::demo::Demo>,
}

impl Source {
    #[cfg_attr(not(feature = "demo"), allow(unused_variables))]
    async fn start(
        home: &Home,
        mode: Mode,
        scenario: Option<Scenario>,
        settings: &Arc<Settings>,
    ) -> Result<Source, String> {
        match mode {
            #[cfg(feature = "demo")]
            Mode::Demo => {
                crate::remote::set_name("demo-mac");
                let demo = crate::demo::Demo::start(crate::demo::Content {
                    dir: home.dir().join("demo"),
                    sock: home.dir().join("demo.sock"),
                    script: home.dir().join("demo.py"),
                    env: crate::scenario::switches(scenario),
                })
                .await?;
                Ok(Source {
                    hub: demo.hub.clone(),
                    groups: crate::demo::groups(scenario),
                    person: Some(demo.dir.display().to_string()),
                    desk: None,
                    demo: Some(demo),
                })
            }
            _ => {
                let person = std::env::var("HOME").ok().filter(|h| h.starts_with('/'));
                let at = person.clone().unwrap_or_else(|| "/".into());
                let desk = Desk::start(settings.clone(), home.shell(), at.into(), home.state())?;
                Ok(Source {
                    hub: desk.desk.hub().clone(),
                    groups: &["engine", "hold", "lost", "remote", "settings", "terminal"],
                    person,
                    desk: Some(desk),
                    #[cfg(feature = "demo")]
                    demo: None,
                })
            }
        }
    }

    /// `tidy`: also remove the files it made to run.
    #[cfg_attr(not(feature = "demo"), allow(unused_variables))]
    async fn stop(self, tidy: bool) {
        if let Some(desk) = self.desk {
            desk.end().await;
        }
        #[cfg(feature = "demo")]
        if let Some(demo) = self.demo {
            demo.stop(tidy).await;
        }
    }
}

/// Read one of its files. The path: where it is now, as it could not be read.
fn read<T>(path: PathBuf, load: impl FnOnce(PathBuf) -> T) -> (T, Option<PathBuf>) {
    let there = path.exists();
    let loaded = load(path.clone());
    let aside = path.with_extension("json.unreadable");
    let moved = there && !path.exists() && aside.exists();
    (loaded, moved.then_some(aside))
}

/// What the connections of an engine share, still without its `api`. The path is
/// that of [`read`], for the list of devices.
pub(crate) fn state(
    home: &Home,
    hub: &Arc<Hub>,
    person: Option<String>,
) -> (AppState, Option<PathBuf>) {
    let mut bytes = [0u8; 16];
    rand::thread_rng().fill_bytes(&mut bytes);
    let token: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    let (devices, broken) = read(home.devices(), Devices::load);
    // Port 0: where it is comes from whoever opens one (`Control::is_at`).
    let control = Control::new(true, false, token.clone(), 0, devices, https::State::Off);
    // Nothing runs until a browser page opens an address in it.
    let web = WebTab::new(home.web_profile(), None);
    let state = AppState::new(token, hub.clone(), false, control, web, person);
    (state, broken)
}
