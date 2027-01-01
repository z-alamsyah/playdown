//! How much of the processor and of the memory each session took, and the whole
//! computer, over the last week: the graphs of Session Detail and of Meters.
//!
//! Every five seconds a look at the processes, while there is a session or someone
//! who looks at the computer. Once a minute it is written to `state.db`. Without
//! either of them nothing runs here.

mod family;
pub mod kept;

use crate::api::{For, News};
use crate::meters::computer::{self, Ticks};
use crate::procs;
use crate::remote::bridge::Hub;
use crate::remote::devices;
use crate::store::Store;
use family::{Family, Used};
use kept::{Point, Sample, Waits, COMPUTER, TIERS};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const EVERY: i64 = TIERS[0].0;
const WRITES_EVERY: i64 = 60;
const NOT_READ: &str = "the history cannot be read right now";

/// A session that is measured.
#[derive(Debug, Clone)]
pub struct Measured {
    pub id: String,
    /// Under what its points are kept.
    pub key: String,
    /// The process that it began with, as long as that runs.
    pub leader: Option<libc::pid_t>,
}

/// Who is told of new points (`usage_watch`), and whether anyone is.
#[derive(Default)]
pub struct Watched {
    /// How many clients, by session. `None`: the whole computer.
    by: Mutex<HashMap<Option<String>, usize>>,
    /// There is something to measure that was not there before.
    pub begun: tokio::sync::Notify,
}

impl Watched {
    pub fn begin(&self, of: &Option<String>) {
        *self.by.lock().unwrap().entry(of.clone()).or_default() += 1;
        self.begun.notify_one();
    }

    pub fn end(&self, of: &Option<String>) {
        let mut by = self.by.lock().unwrap();
        if let Some(count) = by.get_mut(of) {
            *count -= 1;
            if *count == 0 {
                by.remove(of);
            }
        }
    }

    pub fn is(&self, of: &Option<String>) -> bool {
        self.by.lock().unwrap().contains_key(of)
    }
}

pub struct History {
    store: Arc<Store>,
    hub: Arc<Hub>,
    inner: Mutex<Inner>,
}

#[derive(Default)]
struct Inner {
    families: HashMap<String, Family>,
    ticks: Option<Ticks>,
    waits: Waits,
    /// When it was last written down.
    written: i64,
}

/// Until it is time for the next look: at the same moments for everything, on
/// whole five seconds.
pub fn next() -> Duration {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    let every = EVERY as u64 * 1000;
    let into = now.map_or(0, |now| now.as_millis() as u64 % every);
    Duration::from_millis(every - into)
}

/// The step of a range that a client names.
fn tier(range: &str) -> Option<usize> {
    ["1h", "24h", "7d"].iter().position(|known| *known == range)
}

fn sample(used: &Used) -> Sample {
    let (cpu, mem) = (
        |cores: f64| (cores * 10_000.0).round() as i64,
        |bytes: u64| (bytes / 1024) as i64,
    );
    Sample {
        cpu: cpu(used.cpu),
        mem: mem(used.mem),
        tools: used.tools.map(|(cores, bytes)| (cpu(cores), mem(bytes))),
    }
}

impl History {
    pub fn new(store: Arc<Store>, hub: Arc<Hub>) -> History {
        History {
            store,
            hub,
            inner: Mutex::default(),
        }
    }

    /// Measure what is open, tell who watches it, and once a minute write it
    /// down. Reads from the system, and may wait for the disk.
    pub fn look(&self, open: &[Measured]) {
        self.look_at(open, devices::now() as i64);
    }

    fn look_at(&self, open: &[Measured], now: i64) {
        let t = now - now % EVERY;
        let mut inner = self.inner.lock().unwrap();
        let ids: HashSet<&str> = open.iter().map(|session| &*session.id).collect();
        inner.families.retain(|id, _| ids.contains(&**id));
        let everyone = if open.is_empty() {
            Vec::new()
        } else {
            procs::kin()
        };
        for session in open {
            let family = inner.families.entry(session.id.clone()).or_default();
            let look = family.look(&everyone, session.leader, now.max(0) as u64);
            let used = family.last.as_ref().map(|before| look.since(before));
            family.last = Some(look);
            // How busy it is takes two looks.
            if let Some(used) = used {
                self.add(
                    &mut inner,
                    &session.key,
                    Some(&session.id),
                    t,
                    sample(&used),
                );
            }
        }
        let ticks = Ticks::now();
        let before = std::mem::replace(&mut inner.ticks, ticks);
        let busy = ticks
            .zip(before)
            .and_then(|(now, then)| now.busy_since(then));
        if let (Some(busy), (_, Some(mem))) = (busy, computer::memory()) {
            let used = Used {
                cpu: busy * computer::cores() as f64,
                mem,
                tools: None,
            };
            self.add(&mut inner, COMPUTER, None, t, sample(&used));
        }
        if (now - inner.written).abs() >= WRITES_EVERY {
            self.write(&mut inner, now);
        }
    }

    fn add(&self, inner: &mut Inner, key: &str, id: Option<&str>, t: i64, sample: Sample) {
        let of = id.map(String::from);
        if self.hub.watched.is(&of) {
            let mut event = json!({ "ev": "usage", "point": Point::of(t, sample).said() });
            match id {
                Some(id) => event["id"] = id.into(),
                None => {
                    if let Some(swap) = computer::swap() {
                        event["point"]["swap"] = swap.into();
                    }
                }
            }
            let _ = self.hub.news.send(News {
                to: For::All,
                usage: Some(of),
                line: event.to_string(),
            });
        }
        let waits = inner.waits.entry(key.into()).or_default();
        waits.insert(t, sample);
    }

    /// False: it could not be written, and still waits.
    fn write(&self, inner: &mut Inner, now: i64) -> bool {
        inner.written = now;
        if inner.waits.is_empty() {
            return true;
        }
        let waits = std::mem::take(&mut inner.waits);
        let done = self.store.change(|tx| kept::write(tx, &waits, now));
        if done.is_none() {
            // For as long as there would be a place for them.
            inner.waits = waits;
            inner.waits.retain(|_, samples| {
                samples.retain(|t, _| *t > now - TIERS[0].1);
                !samples.is_empty()
            });
        }
        done.is_some()
    }

    /// Nothing is open any more: what was measured until now is written down.
    pub fn pause(&self) {
        let mut inner = self.inner.lock().unwrap();
        self.write(&mut inner, devices::now() as i64);
        inner.families.clear();
        // The next time begins with a new look.
        inner.ticks = None;
    }

    /// `usage_history`. `key`: of a session, or else the whole computer.
    pub fn history(&self, key: Option<&str>, range: &str) -> Result<Value, String> {
        let tier = tier(range).ok_or("bad arguments")?;
        let now = devices::now() as i64;
        {
            let mut inner = self.inner.lock().unwrap();
            self.write(&mut inner, now);
        }
        let key = key.unwrap_or(COMPUTER);
        let points = self.store.change(|tx| kept::read(tx, key, tier, now));
        let points = points.ok_or(NOT_READ)?;
        let points: Vec<Value> = points.iter().map(Point::said).collect();
        Ok(json!({
            "step": TIERS[tier].0,
            "cores": computer::cores(),
            "ram": computer::memory().0,
            "points": points,
        }))
    }

    /// Claude Code ran in a session when it was last looked at.
    pub fn has_claude(&self, id: &str) -> bool {
        let inner = self.inner.lock().unwrap();
        let family = inner.families.get(id);
        family.is_some_and(|family| family.last.as_ref().is_some_and(|look| look.has_claude()))
    }

    /// Forget all of it.
    pub fn clear(&self) -> Result<(), String> {
        let mut inner = self.inner.lock().unwrap();
        inner.waits.clear();
        let done = self.store.change(kept::clear);
        done.ok_or("the history cannot be removed right now".into())
    }

    /// What a session takes at this moment, for Session Detail: `now`, `top`, and
    /// whether Claude Code runs in it. Takes a moment when it was opened just now.
    pub fn now(&self, session: &Measured) -> (Value, Vec<Value>, bool) {
        let mut family = {
            let inner = self.inner.lock().unwrap();
            inner.families.get(&session.id).cloned().unwrap_or_default()
        };
        let look = |family: &mut Family| family.look(&procs::kin(), session.leader, devices::now());
        if family.last.is_none() {
            family.last = Some(look(&mut family));
        }
        let before = family.last.clone().expect("looked at just now");
        std::thread::sleep(procs::APART.saturating_sub(before.at.elapsed()));
        let now = look(&mut family);
        let point = Point::of(0, sample(&now.since(&before))).said();
        let mut used = json!({ "cpu": point["cpu"], "mem": point["mem"] });
        for part in ["tool_cpu", "tool_mem"] {
            if let Some(value) = point.get(part) {
                used[part] = value.clone();
            }
        }
        (
            used,
            procs::top(now.rows(&before), "cpu", 5),
            now.has_claude(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::sync::broadcast::error::TryRecvError;

    struct Place(std::path::PathBuf);

    impl Drop for Place {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn history(name: &str) -> (Place, History) {
        let dir = std::env::temp_dir().join(format!("pde-history-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir(&dir).unwrap();
        let (hub, _) = crate::remote::bridge::of_the_engine(crate::chat::Chats::none());
        let (store, _) = Store::open(dir.join("state.db"), hub.clone()).unwrap();
        (Place(dir), History::new(Arc::new(store), hub))
    }

    #[test]
    fn who_watches_gets_the_points_and_everyone_the_history() {
        let (_place, history) = history("watch");
        let me = Measured {
            id: "c1".into(),
            key: "chat:me".into(),
            leader: Some(unsafe { libc::getsid(0) }),
        };
        let mut news = history.hub.news.subscribe();
        history.hub.watched.begin(&Some("c1".into()));
        let now = devices::now() as i64;
        history.look_at(std::slice::from_ref(&me), now - 5);
        assert_eq!(
            news.try_recv().unwrap_err(),
            TryRecvError::Empty,
            "it takes two"
        );
        std::thread::sleep(Duration::from_millis(20));
        history.look_at(std::slice::from_ref(&me), now);
        let event = news.try_recv().unwrap();
        assert_eq!(event.usage, Some(Some("c1".into())));
        let event: Value = serde_json::from_str(&event.line).unwrap();
        assert_eq!(
            (&event["ev"], &event["id"]),
            (&json!("usage"), &json!("c1"))
        );
        assert_eq!(event["point"]["t"], now - now % 5);
        assert!(event["point"]["mem"].as_u64().unwrap() > 500_000);
        assert_eq!(
            news.try_recv().unwrap_err(),
            TryRecvError::Empty,
            "of nothing else"
        );

        // A Mac that is asked often how busy it is says the same for a while.
        let is_there = || {
            let said = history.history(None, "24h").unwrap();
            !said["points"].as_array().unwrap().is_empty()
        };
        for _ in 0..30 {
            if is_there() {
                break;
            }
            std::thread::sleep(Duration::from_millis(300));
            history.look_at(std::slice::from_ref(&me), now);
        }
        for (key, range, step) in [
            (Some("chat:me"), "1h", 5),
            (None, "24h", 60),
            (None, "7d", 600),
        ] {
            let said = history.history(key, range).unwrap();
            assert_eq!(
                (
                    said["step"].as_i64(),
                    said["points"].as_array().unwrap().len()
                ),
                (Some(step), 1)
            );
            assert!(said["cores"].as_u64() > Some(0) && said["ram"].as_u64() > Some(0));
        }
        assert_eq!(
            history.history(None, "1h").unwrap()["points"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        assert!(history.history(None, "1y").is_err());
        history.clear().unwrap();
        assert_eq!(
            history.history(Some("chat:me"), "1h").unwrap()["points"],
            json!([])
        );
        assert_eq!(history.history(None, "7d").unwrap()["points"], json!([]));
        history.hub.watched.end(&Some("c1".into()));
        assert!(!history.hub.watched.is(&Some("c1".into())));
    }

    #[test]
    fn what_a_session_takes_now_is_known_at_once() {
        let (_place, history) = history("now");
        let me = Measured {
            id: "t1".into(),
            key: "term:t1".into(),
            leader: Some(unsafe { libc::getsid(0) }),
        };
        let (used, top, claude) = history.now(&me);
        assert!(
            used["mem"].as_u64().unwrap() > 500_000 && used["cpu"].is_f64(),
            "{used}"
        );
        assert!(
            (1..=5).contains(&top.len()) && top[0]["mem"].is_u64(),
            "{top:?}"
        );
        assert_eq!(claude, used.get("tool_cpu").is_some());
        // One that has ended takes nothing.
        let over = Measured { leader: None, ..me };
        let (used, top, claude) = history.now(&over);
        assert_eq!(
            (used, top.len(), claude),
            (json!({ "cpu": 0.0, "mem": 0 }), 0, false)
        );
    }

    #[test]
    fn looks_are_on_whole_five_seconds() {
        let next = next();
        assert!(next > Duration::ZERO && next <= Duration::from_secs(5));
        let at = SystemTime::now().duration_since(UNIX_EPOCH).unwrap() + next;
        assert!(at.as_millis() % 5000 < 100, "{at:?}");
    }
}
