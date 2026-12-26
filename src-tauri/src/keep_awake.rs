//! Keep awake (macOS): hold the Mac out of idle sleep during a long run.
//!
//! One choice for the whole app: it lives here, every window shows it and may
//! change it, and all of them hear of a change (`keep-awake://changed`).
//!
//! An IOKit power assertion, the same thing `caffeinate` takes, without a
//! child process: the system lists it in `pmset -g assertions` as
//! "Playdown: keep awake" and drops it by itself if Playdown quits or
//! crashes, so nothing is left behind. A timer, when needed, is a tokio task
//! that ends with the session; a newer choice makes an older timer a no-op.
//!
//! Closing the lid still sleeps the Mac (unless it runs on power with an
//! external display): stopping that needs `pmset disablesleep` and an
//! administrator password, which Playdown does not ask for.

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter};

/// As the windows say it: `"off"`, `"agents"`, `"until-off"` or minutes.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(untagged)]
pub enum Mode {
    Minutes(u32),
    Named(Named),
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum Named {
    Off,
    /// While an agent works in any window, and a while after the last one.
    Agents,
    UntilOff,
}

/// What the windows show.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct KeepAwake {
    pub mode: Mode,
    /// The Mac is held awake right now ("agents" does it only while needed).
    pub held: bool,
    /// The screen is kept on too (otherwise it may dim and sleep as usual).
    pub display: bool,
    /// Unix seconds when it ends by itself; None = until turned off.
    pub until: Option<u64>,
    /// Counts the changes, so that a window can tell an older one that
    /// arrives late.
    pub rev: u64,
}

const MAX_MINUTES: u32 = 24 * 60;
/// After the last agent stops, stay awake this long (a follow-up prompt often
/// comes right after).
const AGENT_GRACE: Duration = Duration::from_secs(5 * 60);

struct State {
    mode: Mode,
    display: bool,
    until: Option<u64>,
    /// The windows in which an agent is working.
    working: BTreeSet<String>,
    /// The assertions held: one, or two with the screen.
    ids: Vec<u32>,
    /// The timer that counts; an older one finds another number here.
    timer: u64,
    rev: u64,
}

static STATE: Mutex<State> = Mutex::new(State::new());

/// A timer to start: its number, and how long it runs.
type Timer = Option<(u64, Duration)>;

impl State {
    const fn new() -> Self {
        State {
            mode: Mode::Named(Named::Off),
            display: false,
            until: None,
            working: BTreeSet::new(),
            ids: Vec::new(),
            timer: 0,
            rev: 0,
        }
    }

    fn snapshot(&self) -> KeepAwake {
        KeepAwake {
            mode: self.mode,
            held: !self.ids.is_empty(),
            display: self.display,
            until: self.until,
            rev: self.rev,
        }
    }

    /// A choice made in a window. What is `None` stays as it is; a mode, also
    /// the same one again, starts anew.
    fn choose(&mut self, mode: Option<Mode>, display: Option<bool>) -> Result<Timer, String> {
        self.display = display.unwrap_or(self.display);
        let Some(mode) = mode else {
            let held = !self.ids.is_empty();
            return self.hold(held).map(|_| None);
        };
        self.timer += 1;
        self.until = None;
        self.mode = mode;
        match mode {
            Mode::Named(Named::Off) => self.hold(false)?,
            Mode::Named(Named::Agents) => self.hold(!self.working.is_empty())?,
            Mode::Named(Named::UntilOff) => self.hold(true)?,
            Mode::Minutes(m) => {
                let time = Duration::from_secs(u64::from(m.clamp(1, MAX_MINUTES)) * 60);
                self.hold(true)?;
                self.until = Some(now_secs() + time.as_secs());
                return Ok(Some((self.timer, time)));
            }
        }
        Ok(None)
    }

    /// An agent started working in a window, or the last one there stopped.
    fn agents(&mut self, window: &str, working: bool) -> Result<Timer, String> {
        let before = !self.working.is_empty();
        if working {
            self.working.insert(window.to_string());
        } else {
            self.working.remove(window);
        }
        let now = !self.working.is_empty();
        if self.mode != Mode::Named(Named::Agents) || now == before {
            return Ok(None);
        }
        self.timer += 1; // working again: not over yet
        if now {
            return self.hold(true).map(|_| None);
        }
        Ok(Some((self.timer, AGENT_GRACE)))
    }

    /// A timer ran out. `false`: it does not count any more.
    fn time_is_up(&mut self, timer: u64) -> bool {
        if timer != self.timer {
            return false;
        }
        self.release();
        self.until = None;
        if matches!(self.mode, Mode::Minutes(_)) {
            self.mode = Mode::Named(Named::Off);
        }
        true
    }

    /// Hold the Mac awake, with the screen or without, or let it go. When
    /// macOS refuses, keep awake is off.
    fn hold(&mut self, on: bool) -> Result<(), String> {
        let kinds: &[&str] = match (on, self.display) {
            (false, _) => &[],
            (true, false) => &["PreventUserIdleSystemSleep"],
            (true, true) => &["PreventUserIdleSystemSleep", "PreventUserIdleDisplaySleep"],
        };
        if kinds.len() == self.ids.len() {
            return Ok(());
        }
        // The new ones first, so that there is no moment without any.
        let new: Vec<u32> = kinds
            .iter()
            .map_while(|kind| os::take(kind, "Playdown: keep awake"))
            .collect();
        let refused = new.len() < kinds.len();
        self.release();
        self.ids = new;
        if refused {
            self.release();
            self.mode = Mode::Named(Named::Off);
            self.until = None;
            return Err("macOS refused the keep-awake request".into());
        }
        Ok(())
    }

    fn release(&mut self) {
        self.ids.drain(..).for_each(os::release);
    }
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// After a change: start its timer, and tell every window.
fn changed(app: &AppHandle, mut state: MutexGuard<State>, timer: Timer) -> KeepAwake {
    state.rev += 1;
    let now = state.snapshot();
    drop(state);
    if let Some((timer, time)) = timer {
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(time).await;
            let mut state = STATE.lock().unwrap();
            if state.time_is_up(timer) {
                changed(&app, state, None);
            }
        });
    }
    let _ = app.emit("keep-awake://changed", &now);
    now
}

/// For a window that just opened.
#[tauri::command]
pub fn keep_awake_get() -> KeepAwake {
    STATE.lock().unwrap().snapshot()
}

/// Choose when to keep the Mac awake, and whether the screen too; what is not
/// given stays as it is.
#[tauri::command]
pub fn keep_awake_set(
    app: AppHandle,
    mode: Option<Mode>,
    display: Option<bool>,
) -> Result<KeepAwake, String> {
    if !cfg!(target_os = "macos") {
        return Err("keep awake is available on macOS only".into());
    }
    let mut state = STATE.lock().unwrap();
    let done = state.choose(mode, display);
    let now = changed(&app, state, done.clone().unwrap_or(None));
    done.map(|_| now)
}

/// A window says whether an agent is working in it.
#[tauri::command]
pub fn keep_awake_agents(
    app: AppHandle,
    window: tauri::WebviewWindow,
    working: bool,
) -> Result<(), String> {
    report(&app, window.label(), working)
}

/// A closed window has no agents any more.
pub fn window_closed(app: &AppHandle, window: &str) {
    let _ = report(app, window, false);
}

fn report(app: &AppHandle, window: &str, working: bool) -> Result<(), String> {
    let mut state = STATE.lock().unwrap();
    let before = state.snapshot();
    let done = state.agents(window, working);
    let timer = done.clone().unwrap_or(None);
    if timer.is_some() || state.snapshot() != before {
        changed(app, state, timer);
    }
    done.map(|_| ())
}

#[cfg(target_os = "macos")]
mod os {
    use std::ffi::{c_char, c_void, CString};

    type CFStringRef = *const c_void;
    const UTF8: u32 = 0x0800_0100; // kCFStringEncodingUTF8
    const LEVEL_ON: u32 = 255; // kIOPMAssertionLevelOn

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFStringCreateWithCString(
            alloc: *const c_void,
            s: *const c_char,
            encoding: u32,
        ) -> CFStringRef;
        fn CFRelease(cf: *const c_void);
    }

    #[link(name = "IOKit", kind = "framework")]
    extern "C" {
        fn IOPMAssertionCreateWithName(
            kind: CFStringRef,
            level: u32,
            name: CFStringRef,
            id: *mut u32,
        ) -> i32;
        fn IOPMAssertionRelease(id: u32) -> i32;
    }

    /// An owned CFString, released on drop.
    struct CfStr(CFStringRef);

    impl CfStr {
        fn new(s: &str) -> Option<Self> {
            let c = CString::new(s).ok()?;
            let r = unsafe { CFStringCreateWithCString(std::ptr::null(), c.as_ptr(), UTF8) };
            (!r.is_null()).then_some(CfStr(r))
        }
    }

    impl Drop for CfStr {
        fn drop(&mut self) {
            unsafe { CFRelease(self.0) };
        }
    }

    pub fn take(kind: &str, name: &str) -> Option<u32> {
        let (kind, name) = (CfStr::new(kind)?, CfStr::new(name)?);
        let mut id = 0u32;
        let rc = unsafe { IOPMAssertionCreateWithName(kind.0, LEVEL_ON, name.0, &mut id) };
        (rc == 0).then_some(id)
    }

    pub fn release(id: u32) {
        unsafe { IOPMAssertionRelease(id) };
    }
}

#[cfg(not(target_os = "macos"))]
mod os {
    pub fn take(_: &str, _: &str) -> Option<u32> {
        None
    }

    pub fn release(_: u32) {}
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;

    const AGENTS: Mode = Mode::Named(Named::Agents);
    const OFF: Mode = Mode::Named(Named::Off);

    /// The assertion shows up in `pmset -g assertions` while held and is gone
    /// after release.
    #[test]
    fn assertion_is_taken_and_released() {
        let listed = || {
            let out = std::process::Command::new("pmset")
                .args(["-g", "assertions"])
                .output()
                .unwrap();
            String::from_utf8_lossy(&out.stdout).contains("Playdown test: keep awake")
        };
        let id = os::take("PreventUserIdleSystemSleep", "Playdown test: keep awake").unwrap();
        assert!(listed());
        os::release(id);
        assert!(!listed());
    }

    #[test]
    fn a_mode_is_said_as_the_windows_say_it() {
        for (json, mode) in [
            (r#""off""#, OFF),
            (r#""agents""#, AGENTS),
            (r#""until-off""#, Mode::Named(Named::UntilOff)),
            ("120", Mode::Minutes(120)),
        ] {
            assert_eq!(serde_json::from_str::<Mode>(json).unwrap(), mode);
            assert_eq!(serde_json::to_string(&mode).unwrap(), json);
        }
        assert!(serde_json::from_str::<Mode>(r#""soon""#).is_err());
    }

    #[test]
    fn a_time_ends_by_itself_unless_something_else_was_chosen() {
        let mut s = State::new();
        let (first, time) = s.choose(Some(Mode::Minutes(60)), None).unwrap().unwrap();
        assert_eq!(time, Duration::from_secs(3600));
        // Another window chooses another time: one for all, and the older
        // timer does not end it.
        let (second, _) = s.choose(Some(Mode::Minutes(240)), None).unwrap().unwrap();
        let end = s.until;
        assert!(end.unwrap() >= now_secs() + 4 * 3600 - 2);
        assert!(!s.time_is_up(first));
        assert_eq!((s.mode, s.snapshot().held), (Mode::Minutes(240), true));
        // The screen on top: the end stays.
        assert_eq!(s.choose(None, Some(true)).unwrap(), None);
        assert_eq!((s.ids.len(), s.until), (2, end));
        assert!(s.time_is_up(second));
        assert_eq!((s.mode, s.snapshot().held, s.until), (OFF, false, None));
        // Off: the screen is only remembered.
        s.choose(None, Some(false)).unwrap();
        s.choose(None, Some(true)).unwrap();
        assert!(s.ids.is_empty() && s.display);
    }

    #[test]
    fn agents_of_all_windows_count() {
        let mut s = State::new();
        // Known before it is asked for.
        s.agents("main", true).unwrap();
        assert!(!s.snapshot().held);
        s.choose(Some(AGENTS), None).unwrap();
        assert!(s.snapshot().held);
        s.agents("win-1", true).unwrap();
        // The first window is done, the second is not.
        assert_eq!(s.agents("main", false).unwrap(), None);
        assert!(s.snapshot().held);
        let (early, time) = s.agents("win-1", false).unwrap().unwrap();
        assert_eq!(time, AGENT_GRACE);
        assert!(s.snapshot().held);
        // A follow-up prompt within the grace: that timer counts no more.
        s.agents("main", true).unwrap();
        assert!(!s.time_is_up(early));
        assert!(s.snapshot().held);
        let (last, _) = s.agents("main", false).unwrap().unwrap();
        // Said again: nothing starts anew.
        assert_eq!(s.agents("main", false).unwrap(), None);
        assert!(s.time_is_up(last));
        // It waits for the next agent, in any window.
        assert_eq!((s.mode, s.snapshot().held), (AGENTS, false));
        s.agents("win-2", true).unwrap();
        assert!(s.snapshot().held);
        s.choose(Some(OFF), None).unwrap();
        assert!(!s.snapshot().held);
    }
}
