//! Keep the computer awake: always, for a while, or as long as an agent works.
//!
//! On a Mac, with what `caffeinate` takes as well, but without a program for it: an
//! assertion of the system, which lists it in `pmset -g assertions` and drops it by
//! itself when the engine is gone, however that ends. A closed lid still means sleep:
//! only an administrator can change that. On Linux there is nothing like it that
//! every computer has, and a server does not sleep.

use crate::settings::Settings;
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::sync::Notify;

pub const KNOWN: bool = cfg!(target_os = "macos");

/// The setting in which the choice is kept. A time is not kept.
const KEPT: &str = "keepAwake";
const LONGEST: u64 = 24 * 60;
/// So long after the last agent stopped, in seconds: often there is more to do.
const REST: u64 = 5 * 60;
/// While the computer sleeps this clock stands still, and the one of the wall does
/// not. So it looks more often than once.
const LOOK: Duration = Duration::from_secs(60);
/// As the system lists it.
const NAME: &str = "Playdown: keep awake";
const REFUSED: &str = "macOS refused the keep-awake request";

#[derive(Debug, Clone, Copy, PartialEq, Default)]
enum Mode {
    #[default]
    Off,
    /// While an agent works, and a little longer.
    Agents,
    UntilOff,
    Minutes(u64),
}

impl Mode {
    fn of(said: &Value) -> Option<Mode> {
        match said.as_str() {
            Some("off") => Some(Mode::Off),
            Some("agents") => Some(Mode::Agents),
            Some("until-off") => Some(Mode::UntilOff),
            Some(_) => None,
            None => {
                let minutes = said.as_u64()?;
                (1..=LONGEST)
                    .contains(&minutes)
                    .then_some(Mode::Minutes(minutes))
            }
        }
    }

    fn said(self) -> Value {
        match self {
            Mode::Off => "off".into(),
            Mode::Agents => "agents".into(),
            Mode::UntilOff => "until-off".into(),
            Mode::Minutes(minutes) => minutes.into(),
        }
    }
}

#[derive(Default)]
struct State {
    mode: Mode,
    display: bool,
    /// When the minutes are over, in Unix seconds.
    until: Option<u64>,
    working: bool,
    /// No agent works any more, but it is awake until then.
    rests: Option<u64>,
    held: Vec<os::Held>,
    /// What clients were told last.
    told: Value,
}

impl State {
    fn says(&self) -> Value {
        json!({
            "mode": self.mode.said(), "held": !self.held.is_empty(),
            "display": self.display, "until": self.until,
        })
    }

    fn choose(&mut self, mode: Option<Mode>, display: Option<bool>, now: u64) {
        self.display = display.unwrap_or(self.display);
        if let Some(mode) = mode {
            // The same one once more begins anew.
            self.mode = mode;
            self.rests = None;
            self.until = match mode {
                Mode::Minutes(minutes) => Some(now + minutes * 60),
                _ => None,
            };
        }
    }

    fn works(&mut self, working: bool, now: u64) {
        if self.working && !working && self.mode == Mode::Agents {
            self.rests = Some(now + REST);
        }
        self.working = working;
    }

    /// Hold the computer awake, or let it go, as it should be now. When the system
    /// refuses, it is off.
    fn settle(&mut self, now: u64) -> Result<(), String> {
        if self.until.is_some_and(|until| until <= now) {
            (self.mode, self.until) = (Mode::Off, None);
        }
        self.rests.take_if(|until| *until <= now || self.working);
        let on = match self.mode {
            Mode::Off => false,
            Mode::Agents => self.working || self.rests.is_some(),
            Mode::UntilOff | Mode::Minutes(_) => true,
        };
        let kinds: &[&str] = match (on, self.display) {
            (false, _) => &[],
            (true, false) => &["PreventUserIdleSystemSleep"],
            (true, true) => &["PreventUserIdleSystemSleep", "PreventUserIdleDisplaySleep"],
        };
        if kinds.len() == self.held.len() {
            return Ok(());
        }
        // The new ones first, so that there is no moment without any.
        let new: Vec<_> = kinds
            .iter()
            .map_while(|kind| os::hold(kind, NAME))
            .collect();
        let refused = new.len() < kinds.len();
        self.held = new;
        if refused {
            self.held.clear();
            (self.mode, self.until) = (Mode::Off, None);
            return Err(REFUSED.into());
        }
        Ok(())
    }

    /// There is something to wait for.
    fn ends(&self) -> bool {
        self.until.is_some() || self.rests.is_some()
    }
}

pub struct Awake {
    state: Mutex<State>,
    changed: Notify,
    settings: Arc<Settings>,
}

fn now() -> u64 {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    now.map_or(0, |now| now.as_secs())
}

impl Awake {
    /// As it was chosen before.
    pub fn new(settings: Arc<Settings>) -> Awake {
        let kept = settings.get(KEPT);
        let mut state = State::default();
        if KNOWN {
            state.choose(Mode::of(&kept["mode"]), kept["display"].as_bool(), now());
            let _ = state.settle(now());
        }
        state.told = state.says();
        Awake {
            state: Mutex::new(state),
            changed: Notify::new(),
            settings,
        }
    }

    pub fn says(&self) -> Value {
        self.state.lock().unwrap().says()
    }

    /// `keep_awake_set`. `None`: it does not say what.
    pub fn set(&self, args: &Value) -> Option<Result<Value, String>> {
        let mode = match args.get("mode").filter(|mode| !mode.is_null()) {
            Some(mode) => Some(Mode::of(mode)?),
            None => None,
        };
        let display = match args.get("display").filter(|display| !display.is_null()) {
            Some(display) => Some(display.as_bool()?),
            None => None,
        };
        if mode.is_none() && display.is_none() {
            return None;
        }
        let mut state = self.state.lock().unwrap();
        state.choose(mode, display, now());
        let done = state.settle(now());
        let kept = match state.mode {
            Mode::Minutes(_) => Mode::Off,
            mode => mode,
        };
        let kept = json!({ "mode": kept.said(), "display": state.display });
        // It holds for now also when it could not be written down.
        if let Err(e) = self.settings.set(KEPT, &kept) {
            crate::log::line(&format!("[awake] {e}"));
        }
        self.changed.notify_one();
        Some(done.map(|()| state.says()))
    }

    /// Whether an agent works.
    pub fn works(&self, working: bool) {
        let mut state = self.state.lock().unwrap();
        if KNOWN && state.working != working {
            state.works(working, now());
            self.changed.notify_one();
        }
    }

    /// Resolves with what clients have to be told.
    pub async fn news(&self) -> Value {
        loop {
            let waits = {
                let mut state = self.state.lock().unwrap();
                if let Err(e) = state.settle(now()) {
                    crate::log::line(&format!("[awake] {e}"));
                }
                let says = state.says();
                if says != state.told {
                    state.told = says.clone();
                    return says;
                }
                state.ends()
            };
            tokio::select! {
                () = self.changed.notified() => {}
                () = tokio::time::sleep(LOOK), if waits => {}
            }
        }
    }
}

/// What the setting may be.
pub fn is_choice(kept: &Value) -> bool {
    let mode = Mode::of(&kept["mode"]).is_some_and(|mode| !matches!(mode, Mode::Minutes(_)));
    mode && kept["display"].is_boolean()
}

#[cfg(target_os = "macos")]
mod os {
    use std::ffi::{c_char, c_void, CString};

    type Text = *const c_void;
    const UTF8: u32 = 0x0800_0100;
    const ON: u32 = 255;

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFStringCreateWithCString(with: *const c_void, text: *const c_char, is: u32) -> Text;
        fn CFRelease(what: *const c_void);
    }

    #[link(name = "IOKit", kind = "framework")]
    unsafe extern "C" {
        fn IOPMAssertionCreateWithName(kind: Text, level: u32, name: Text, id: *mut u32) -> i32;
        fn IOPMAssertionRelease(id: u32) -> i32;
    }

    /// Until it is dropped.
    pub struct Held(u32);

    pub fn hold(kind: &str, name: &str) -> Option<Held> {
        let text = |text: &str| {
            let text = CString::new(text).ok()?;
            // SAFETY: the text ends with a zero, and is copied.
            let text = unsafe { CFStringCreateWithCString(std::ptr::null(), text.as_ptr(), UTF8) };
            (!text.is_null()).then_some(text)
        };
        let (kind, name) = (text(kind)?, text(name));
        let mut id = 0;
        // SAFETY: both texts are there until they are released, once, below.
        let done = name.is_some_and(|name| unsafe {
            let done = IOPMAssertionCreateWithName(kind, ON, name, &mut id) == 0;
            CFRelease(name);
            done
        });
        // SAFETY: as above.
        unsafe { CFRelease(kind) };
        done.then_some(Held(id))
    }

    impl Drop for Held {
        fn drop(&mut self) {
            // SAFETY: it was given to us, and is given back once.
            unsafe { IOPMAssertionRelease(self.0) };
        }
    }
}

#[cfg(not(target_os = "macos"))]
mod os {
    pub struct Held;

    pub fn hold(_: &str, _: &str) -> Option<Held> {
        None
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;

    fn is(state: &mut State, now: u64) -> (Mode, bool) {
        state.settle(now).unwrap();
        (state.mode, !state.held.is_empty())
    }

    #[test]
    fn a_time_ends_by_itself() {
        let mut state = State::default();
        state.choose(Some(Mode::Minutes(60)), None, 1_000);
        assert_eq!(is(&mut state, 1_000), (Mode::Minutes(60), true));
        assert_eq!(state.until, Some(4_600));
        // The screen on top: the end stays.
        state.choose(None, Some(true), 2_000);
        assert_eq!(is(&mut state, 4_599), (Mode::Minutes(60), true));
        assert_eq!((state.held.len(), state.until), (2, Some(4_600)));
        assert_eq!(is(&mut state, 4_600), (Mode::Off, false));
        assert_eq!((state.until, state.display), (None, true));
        // Another choice before that counts instead.
        state.choose(Some(Mode::Minutes(1)), None, 5_000);
        state.choose(Some(Mode::UntilOff), None, 5_001);
        assert_eq!(is(&mut state, 9_000), (Mode::UntilOff, true));
        state.choose(Some(Mode::Off), None, 9_001);
        assert_eq!(is(&mut state, 9_001), (Mode::Off, false));
    }

    #[test]
    fn it_is_awake_while_an_agent_works_and_a_little_longer() {
        let mut state = State::default();
        // Known before it is asked for.
        state.works(true, 10);
        assert_eq!(is(&mut state, 10), (Mode::Off, false));
        state.choose(Some(Mode::Agents), None, 20);
        assert_eq!(is(&mut state, 20), (Mode::Agents, true));
        state.works(false, 100);
        assert_eq!(is(&mut state, 100 + REST - 1), (Mode::Agents, true));
        // There was more to do.
        state.works(true, 300);
        assert_eq!(is(&mut state, 5_000), (Mode::Agents, true));
        state.works(false, 6_000);
        assert!(state.ends());
        assert_eq!(is(&mut state, 6_000 + REST), (Mode::Agents, false));
        assert!(!state.ends());
        state.works(true, 9_000);
        assert_eq!(is(&mut state, 9_000), (Mode::Agents, true));
    }

    /// The system knows of it while it is held.
    #[test]
    fn it_is_the_system_that_is_held_awake() {
        let name = "Playdown test: keep awake";
        let listed = || {
            let said = std::process::Command::new("/usr/bin/pmset")
                .args(["-g", "assertions"])
                .output()
                .unwrap();
            let mine = format!("pid {}(", std::process::id());
            let said = String::from_utf8_lossy(&said.stdout);
            let mut lines = said.lines();
            lines.any(|line| line.contains(&mine) && line.contains(name))
        };
        let held = os::hold("PreventUserIdleSystemSleep", name).unwrap();
        assert!(listed());
        drop(held);
        assert!(!listed());
    }

    #[tokio::test]
    async fn what_was_chosen_is_kept_and_told() {
        let path = crate::home::of_a_test("awake").join("settings.json");
        let settings = || Arc::new(Settings::load(path.clone()));
        let awake = Awake::new(settings());
        let state = |mode: Value, held: bool, display: bool| json!({ "mode": mode, "held": held, "display": display, "until": null });
        assert_eq!(awake.says(), state(json!("off"), false, false));
        for bad in [
            json!({}),
            json!({ "mode": 0 }),
            json!({ "mode": 1441 }),
            json!({ "mode": "on" }),
            json!({ "mode": 1.5 }),
            json!({ "display": 1 }),
            json!({ "mode": null }),
        ] {
            assert_eq!(awake.set(&bad), None, "{bad}");
        }
        let on = state(json!("until-off"), true, false);
        assert_eq!(
            awake.set(&json!({ "mode": "until-off" })),
            Some(Ok(on.clone()))
        );
        assert_eq!(awake.news().await, on);
        // The same once more is no news.
        awake.set(&json!({ "mode": "until-off" })).unwrap().unwrap();
        let news = tokio::time::timeout(Duration::from_millis(50), awake.news());
        assert!(news.await.is_err());
        assert_eq!(Awake::new(settings()).says(), on);
        // An hour is over when the engine is.
        let hour = awake.set(&json!({ "mode": 60, "display": true })).unwrap();
        assert!(hour.unwrap()["until"].as_u64().unwrap() >= now() + 3_598);
        assert_eq!(
            Awake::new(settings()).says(),
            state(json!("off"), false, true)
        );
    }
}
