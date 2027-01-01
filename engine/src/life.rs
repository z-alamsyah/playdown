//! How long the engine lives (CONTRACT.md, K7).
//!
//! In its default mode it lives as long as Playdown Desktop holds it: started
//! with `start --hold`, held with `engine_hold`, let go with `engine_quit`. In
//! Engine mode it goes on by itself.

use std::collections::HashSet;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tokio::sync::Notify;

/// How long an engine in its default mode waits for someone to hold it: after
/// `start --hold`, and after a Desktop that crashed.
const ALONE_FOR: Duration = Duration::from_secs(60);

struct Inner {
    /// Started for Desktop (`start --hold`). Otherwise it was started by a
    /// person, at login or by systemd, and stays for as long as it runs.
    for_desktop: bool,
    /// "Keep running after quitting": Engine mode as a setting.
    keep: bool,
    /// The connections that hold it.
    held: HashSet<u64>,
    /// Since when nobody has.
    alone: Option<Instant>,
}

pub struct Life {
    inner: Mutex<Inner>,
    changed: Notify,
    alone_for: Duration,
}

/// What came of a goodbye.
#[derive(Debug, PartialEq)]
pub enum Quit {
    /// That connection did not hold it.
    NotHeld,
    /// These sessions are at work, and nothing was changed.
    Busy(Vec<String>),
    /// It goes on: Engine mode, or someone else holds it.
    GoesOn,
    /// It has to end now.
    Ends,
}

impl Inner {
    fn stays(&self) -> bool {
        !self.for_desktop || self.keep
    }
}

impl Life {
    pub fn new(for_desktop: bool, keep: bool) -> Life {
        Life {
            inner: Mutex::new(Inner {
                for_desktop,
                keep,
                held: HashSet::new(),
                alone: Some(Instant::now()),
            }),
            changed: Notify::new(),
            alone_for: alone_for(),
        }
    }

    /// Engine mode: it goes on without Desktop.
    pub fn stays(&self) -> bool {
        self.inner.lock().unwrap().stays()
    }

    pub fn hold(&self, conn: u64) {
        let mut inner = self.inner.lock().unwrap();
        inner.held.insert(conn);
        inner.alone = None;
    }

    pub fn is_held(&self) -> bool {
        !self.inner.lock().unwrap().held.is_empty()
    }

    /// The connection says goodbye. `busy`: the sessions at work; they are
    /// only in the way when this would end the engine.
    pub fn quit(&self, conn: u64, force: bool, busy: impl FnOnce() -> Vec<String>) -> Quit {
        let mut inner = self.inner.lock().unwrap();
        if !inner.held.contains(&conn) {
            return Quit::NotHeld;
        }
        let ends = !inner.stays() && inner.held.len() == 1;
        if ends && !force {
            let busy = busy();
            if !busy.is_empty() {
                return Quit::Busy(busy);
            }
        }
        inner.held.remove(&conn);
        if inner.held.is_empty() {
            inner.alone = Some(Instant::now());
        }
        if ends {
            Quit::Ends
        } else {
            Quit::GoesOn
        }
    }

    /// The connection is gone. If it held the engine and did not say goodbye,
    /// Desktop has crashed and may come back.
    pub fn left(&self, conn: u64) {
        let mut inner = self.inner.lock().unwrap();
        if inner.held.remove(&conn) && inner.held.is_empty() {
            inner.alone = Some(Instant::now());
            self.changed.notify_one();
        }
    }

    pub fn keep(&self, keep: bool) {
        let mut inner = self.inner.lock().unwrap();
        if inner.keep != keep {
            inner.keep = keep;
            // Switched off with no Desktop there: one gets the full time to come.
            if inner.held.is_empty() {
                inner.alone = Some(Instant::now());
            }
            self.changed.notify_one();
        }
    }

    /// When it has been alone for too long. `None`: it is held, or stays.
    fn ends_at(&self) -> Option<Instant> {
        let inner = self.inner.lock().unwrap();
        inner
            .alone
            .filter(|_| !inner.stays())
            .map(|since| since + self.alone_for)
    }

    /// Resolves when nobody has held it for too long. In Engine mode, never.
    pub async fn over(&self) {
        loop {
            let ends = self.ends_at();
            if ends.is_some_and(|at| at <= Instant::now()) {
                return;
            }
            let wait = async {
                match ends {
                    Some(at) => tokio::time::sleep_until(at.into()).await,
                    None => std::future::pending().await,
                }
            };
            tokio::select! {
                _ = wait => {}
                _ = self.changed.notified() => {}
            }
        }
    }
}

/// Another time than `ALONE_FOR`, for the tests. Only in development builds.
pub const ALONE_ENV: &str = "PLAYDOWN_ENGINE_ALONE_MS";

fn alone_for() -> Duration {
    of_a_test(ALONE_ENV).unwrap_or(ALONE_FOR)
}

/// The time that a test has chosen with this variable, in milliseconds.
pub fn of_a_test(name: &str) -> Option<Duration> {
    let given = std::env::var(name).ok().filter(|_| cfg!(feature = "demo"));
    Some(Duration::from_millis(given?.parse().ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nobody() -> Vec<String> {
        Vec::new()
    }
    fn at_work() -> Vec<String> {
        vec!["s1".into()]
    }

    #[test]
    fn the_last_goodbye_ends_the_default_mode() {
        let life = Life::new(true, false);
        assert!(!life.stays());
        assert_eq!(life.quit(1, true, nobody), Quit::NotHeld);
        life.hold(1);
        life.hold(2);
        assert_eq!(
            life.quit(1, false, at_work),
            Quit::GoesOn,
            "another one holds it"
        );
        assert_eq!(life.quit(1, false, nobody), Quit::NotHeld);
        assert_eq!(life.quit(2, false, at_work), Quit::Busy(at_work()));
        assert!(life.ends_at().is_none(), "still held after `busy`");
        assert_eq!(life.quit(2, true, at_work), Quit::Ends);
    }

    #[test]
    fn engine_mode_outlives_every_goodbye() {
        for life in [Life::new(false, false), Life::new(true, true)] {
            assert!(life.stays());
            assert!(life.ends_at().is_none());
            life.hold(1);
            assert_eq!(life.quit(1, false, at_work), Quit::GoesOn);
            life.hold(2);
            life.left(2);
            assert!(life.ends_at().is_none());
        }
        // Started by a person: the setting does not take that back.
        let by_hand = Life::new(false, true);
        by_hand.keep(false);
        assert!(by_hand.stays());
    }

    #[test]
    fn a_crashed_desktop_has_a_minute_to_come_back() {
        let life = Life::new(true, false);
        let first = life
            .ends_at()
            .expect("alone from the start, after `start --hold`");
        life.hold(1);
        assert!(life.ends_at().is_none());
        life.left(7); // never held it
        assert!(life.ends_at().is_none());
        life.left(1);
        assert!(life.ends_at().expect("alone again") >= first);
        life.hold(2);
        assert!(life.ends_at().is_none());
    }

    #[test]
    fn engine_mode_switched_off_without_desktop_ends_it_after_the_same_time() {
        let life = Life::new(true, true);
        assert!(life.ends_at().is_none());
        life.keep(false);
        let ends = life.ends_at().expect("nobody holds it");
        assert!(ends > Instant::now() + ALONE_FOR - Duration::from_secs(5));
        life.keep(true);
        assert!(life.ends_at().is_none());
    }
}
