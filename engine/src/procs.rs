//! The programs of this person on this computer: how much of the processor and of
//! the memory each takes, who started whom, and ending one.
//!
//! Read from the system itself, no other program is run for it. Those of others
//! are left out: a person cannot read all of them, nor end any. Nothing happens
//! between two readings. How busy a program is takes two of them.

use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// A process: one that has the number of another that ended began later.
pub type Who = (libc::pid_t, u64);

/// One process at one moment.
#[derive(Debug, Default, Clone, Copy)]
pub struct Proc {
    /// How long it was at work until now, in nanoseconds of one core.
    pub worked: u64,
    /// The same of those it started that have ended, with all that they started.
    /// The system adds it when it learns of their end.
    pub ended: u64,
    /// In bytes, as Activity Monitor has it. On Linux what is its own alone.
    pub mem: u64,
}

/// One process, whoever's it is, and where it belongs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Kin {
    /// When it began is 0 where only the system knows.
    pub who: Who,
    pub parent: libc::pid_t,
    /// The number of the process that its session began with.
    pub session: libc::pid_t,
}

/// All of the computer that have not ended.
pub fn kin() -> Vec<Kin> {
    crate::proc::all().into_iter().filter_map(os::kin).collect()
}

/// `None`: it has ended, or is someone else's.
pub fn one(pid: libc::pid_t) -> Option<(Who, Proc)> {
    os::one(pid)
}

/// What a program is called for short. It is another one after an `exec`.
pub fn short_name(pid: libc::pid_t) -> Option<String> {
    os::name(pid)
}

/// The words it was started with. Only of one's own.
pub fn args(pid: libc::pid_t) -> Option<Vec<String>> {
    os::args(pid)
}

/// The folder it is in. Only of one's own.
pub fn cwd(pid: libc::pid_t) -> Option<std::path::PathBuf> {
    os::cwd(pid).filter(|cwd| cwd.is_absolute())
}

/// Where the program is that it runs.
pub fn program(pid: libc::pid_t) -> Option<String> {
    os::path(pid)
}

pub struct Reading {
    pub at: Instant,
    pub all: HashMap<Who, Proc>,
}

impl Reading {
    pub fn now() -> Reading {
        Reading {
            at: Instant::now(),
            all: os::all(),
        }
    }

    /// How many cores `who` kept busy since `before`. `None`: it was not there.
    pub fn cores(&self, who: Who, before: &Reading) -> Option<f64> {
        let (now, then) = (self.all.get(&who)?, before.all.get(&who)?);
        let passed = self.at.duration_since(before.at).as_nanos() as f64;
        (passed > 0.0).then(|| now.worked.saturating_sub(then.worked) as f64 / passed)
    }
}

/// Of one that is shown.
pub struct Row {
    pub who: Who,
    pub cpu: Option<f64>,
    pub mem: u64,
}

/// A reading that is older says nothing about now.
const STALE: Duration = Duration::from_secs(10);
/// Over less than this, how busy one is jumps about.
pub const APART: Duration = Duration::from_millis(500);

#[derive(Default)]
pub struct Procs {
    last: Mutex<Option<Arc<Reading>>>,
}

impl Procs {
    /// The programs that take the most of the processor, or of the memory. Takes
    /// a moment when nobody asked just before.
    pub fn top(&self, by: &str, most: usize) -> Value {
        let (before, now) = self.two();
        let row = |(who, proc): (&Who, &Proc)| Row {
            who: *who,
            cpu: now.cores(*who, &before),
            mem: proc.mem,
        };
        json!({ "supported": true, "rows": top(now.all.iter().map(row).collect(), by, most) })
    }

    /// Two readings, the second of them from now.
    fn two(&self) -> (Arc<Reading>, Arc<Reading>) {
        let last = self.last.lock().unwrap().clone();
        let before = last
            .filter(|last| last.at.elapsed() < STALE)
            .unwrap_or_else(|| Arc::new(Reading::now()));
        std::thread::sleep(APART.saturating_sub(before.at.elapsed()));
        let now = Arc::new(Reading::now());
        *self.last.lock().unwrap() = Some(now.clone());
        (before, now)
    }
}

/// Those that take the most of the processor, or of `mem`, as a client gets them.
pub fn top(rows: Vec<Row>, by: &str, most: usize) -> Vec<Value> {
    first(rows, by, most).iter().filter_map(said).collect()
}

/// The first `most` by the processor, or by `mem`.
fn first(mut rows: Vec<Row>, by: &str, most: usize) -> Vec<Row> {
    rows.sort_by(|a, b| {
        let busy = |row: &Row| row.cpu.unwrap_or(0.0);
        let cpu = busy(b).total_cmp(&busy(a));
        let mem = b.mem.cmp(&a.mem);
        if by == "mem" {
            mem
        } else {
            cpu.then(mem)
        }
    });
    rows.truncate(most);
    rows
}

/// What a client gets of one. `None`: it has just ended.
fn said(row: &Row) -> Option<Value> {
    let (pid, started) = row.who;
    let (name, app) = names(pid)?;
    Some(json!({
        "pid": pid,
        "started": started,
        "name": name,
        "app": app,
        "cpu": row.cpu,
        "mem": row.mem,
        "own": pid == std::process::id() as libc::pid_t,
    }))
}

/// What a program is called, and the app it belongs to.
fn names(pid: libc::pid_t) -> Option<(String, Option<String>)> {
    let short = os::name(pid)?;
    let path = os::path(pid).unwrap_or_default();
    // The system only keeps the beginning of a long one.
    let file = path.rsplit('/').next().unwrap_or_default();
    let name = match file.len() > short.len() && file.starts_with(&short) {
        true => file.to_string(),
        false => short,
    };
    Some((name, app_of(&path)))
}

/// "/Applications/Google Chrome.app/Contents/.../Helper": "Google Chrome". The
/// outermost one is what people know.
fn app_of(path: &str) -> Option<String> {
    let (before, _) = path.split_once(".app/")?;
    let name = before.rsplit('/').next()?;
    (!name.is_empty()).then(|| name.to_string())
}

/// End one, if it still is the one that a client was shown.
pub fn end(pid: i64, started: u64, force: bool) -> Result<(), String> {
    let pid = libc::pid_t::try_from(pid).unwrap_or(0);
    if pid <= 1 || pid == std::process::id() as libc::pid_t {
        return Err("that process cannot be ended from here".into());
    }
    let (now, _) = os::one(pid).ok_or("the process has already ended, or is not yours")?;
    if now != (pid, started) {
        return Err("the process has already ended".into());
    }
    let signal = if force { libc::SIGKILL } else { libc::SIGTERM };
    // SAFETY: a signal to a process of this person.
    match unsafe { libc::kill(pid, signal) } {
        0 => Ok(()),
        _ => Err(std::io::Error::last_os_error().to_string()),
    }
}

#[cfg(target_os = "macos")]
mod os {
    use super::{Kin, Proc, Who};
    use std::collections::HashMap;
    use std::ffi::{CStr, OsStr};
    use std::mem::{size_of, zeroed};
    use std::os::unix::ffi::OsStrExt;
    use std::path::PathBuf;
    use std::sync::OnceLock;

    fn about(pid: libc::pid_t) -> Option<libc::proc_bsdinfo> {
        // SAFETY: a structure of plain numbers, filled in by the system.
        let mut info: libc::proc_bsdinfo = unsafe { zeroed() };
        let size = size_of::<libc::proc_bsdinfo>() as libc::c_int;
        let to = std::ptr::from_mut(&mut info).cast();
        // SAFETY: fills in at most `size` bytes.
        let got = unsafe { libc::proc_pidinfo(pid, libc::PROC_PIDTBSDINFO, 0, to, size) };
        (got == size).then_some(info)
    }

    /// `None`: it has ended, or is someone else's.
    pub fn one(pid: libc::pid_t) -> Option<(Who, Proc)> {
        let info = about(pid)?;
        // SAFETY: a plain question.
        if info.pbi_uid != unsafe { libc::getuid() } || info.pbi_status == libc::SZOMB {
            return None;
        }
        // SAFETY: the structure is plain numbers, of the version that is asked for.
        let usage = unsafe {
            let mut usage: libc::rusage_info_v2 = zeroed();
            let to = std::ptr::from_mut(&mut usage).cast();
            (libc::proc_pid_rusage(pid, libc::RUSAGE_INFO_V2, to) == 0).then_some(usage)
        }?;
        let time = |ticks: u64| (ticks as f64 * tick()) as u64;
        let proc = Proc {
            worked: time(usage.ri_user_time + usage.ri_system_time),
            ended: time(usage.ri_child_user_time + usage.ri_child_system_time),
            mem: usage.ri_phys_footprint,
        };
        Some(((pid, info.pbi_start_tvsec), proc))
    }

    pub fn kin(pid: libc::pid_t) -> Option<Kin> {
        // SAFETY: a plain question.
        let session = unsafe { libc::getsid(pid) };
        let kin = |started, parent: u32| Kin {
            who: (pid, started),
            parent: parent as libc::pid_t,
            session,
        };
        if let Some(info) = about(pid) {
            let lives = info.pbi_status != libc::SZOMB;
            return lives.then(|| kin(info.pbi_start_tvsec, info.pbi_ppid));
        }
        // What runs as someone else, as with `sudo`: the system says less of it.
        // SAFETY: a structure of plain numbers, filled in by the system.
        let mut info: libc::proc_bsdshortinfo = unsafe { zeroed() };
        let size = size_of::<libc::proc_bsdshortinfo>() as libc::c_int;
        let (what, to) = (
            libc::PROC_PIDT_SHORTBSDINFO,
            std::ptr::from_mut(&mut info).cast(),
        );
        // SAFETY: fills in at most `size` bytes.
        let got = unsafe { libc::proc_pidinfo(pid, what, 0, to, size) };
        (got == size && info.pbsi_status != libc::SZOMB).then(|| kin(0, info.pbsi_ppid))
    }

    pub fn args(pid: libc::pid_t) -> Option<Vec<String>> {
        let mut name = [libc::CTL_KERN, libc::KERN_PROCARGS2, pid];
        let mut most: libc::c_int = 0;
        let mut size = size_of::<libc::c_int>();
        let mut ask = [libc::CTL_KERN, libc::KERN_ARGMAX];
        let to = std::ptr::from_mut(&mut most).cast();
        // SAFETY: writes at most `size` bytes.
        unsafe { libc::sysctl(ask.as_mut_ptr(), 2, to, &mut size, std::ptr::null_mut(), 0) };
        // With less room than it needs there would be nothing at all.
        let mut text = vec![0u8; usize::try_from(most).ok().filter(|most| *most > 0)?];
        let mut size = text.len();
        let to = text.as_mut_ptr().cast();
        // SAFETY: writes at most `size` bytes, and says how many.
        let read =
            unsafe { libc::sysctl(name.as_mut_ptr(), 3, to, &mut size, std::ptr::null_mut(), 0) };
        (read == 0).then(|| super::words(&text[..size.min(text.len())]))?
    }

    pub fn all() -> HashMap<Who, Proc> {
        crate::proc::all().into_iter().filter_map(one).collect()
    }

    /// Nanoseconds in what the system counts in: 125/3 on Apple silicon.
    #[allow(deprecated)] // for a crate, which is much for one call
    fn tick() -> f64 {
        static TICK: OnceLock<f64> = OnceLock::new();
        *TICK.get_or_init(|| {
            let mut base = libc::mach_timebase_info { numer: 0, denom: 0 };
            // SAFETY: fills in the structure.
            unsafe { libc::mach_timebase_info(&mut base) };
            f64::from(base.numer) / f64::from(base.denom.max(1))
        })
    }

    pub fn name(pid: libc::pid_t) -> Option<String> {
        let info = about(pid)?;
        let text = |raw: &[libc::c_char]| {
            let bytes: Vec<u8> = raw.iter().map(|c| *c as u8).chain([0]).collect();
            let text = CStr::from_bytes_until_nul(&bytes).unwrap_or_default();
            text.to_string_lossy().into_owned()
        };
        let long = text(&info.pbi_name);
        Some(match long.is_empty() {
            true => text(&info.pbi_comm),
            false => long,
        })
    }

    pub fn cwd(pid: libc::pid_t) -> Option<PathBuf> {
        // SAFETY: a structure of plain numbers, filled in by the system.
        let mut info: libc::proc_vnodepathinfo = unsafe { zeroed() };
        let size = size_of::<libc::proc_vnodepathinfo>() as libc::c_int;
        let to = std::ptr::from_mut(&mut info).cast();
        // SAFETY: fills in at most `size` bytes.
        let got = unsafe { libc::proc_pidinfo(pid, libc::PROC_PIDVNODEPATHINFO, 0, to, size) };
        let path = info.pvi_cdir.vip_path.as_flattened();
        let path: Vec<u8> = path.iter().map(|c| *c as u8).collect();
        let path = CStr::from_bytes_until_nul(&path).ok()?;
        (got == size).then(|| OsStr::from_bytes(path.to_bytes()).into())
    }

    pub fn path(pid: libc::pid_t) -> Option<String> {
        let mut text = vec![0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
        // SAFETY: writes at most the length of `text`.
        let long = unsafe { libc::proc_pidpath(pid, text.as_mut_ptr().cast(), text.len() as u32) };
        text.truncate(usize::try_from(long).ok().filter(|long| *long > 0)?);
        String::from_utf8(text).ok()
    }
}

#[cfg(target_os = "linux")]
mod os {
    use super::{Kin, Proc, Who};
    use std::collections::HashMap;
    use std::fs;
    use std::os::unix::fs::MetadataExt;
    use std::sync::OnceLock;

    /// `None`: it has ended, or is someone else's.
    pub fn one(pid: libc::pid_t) -> Option<(Who, Proc)> {
        let at = format!("/proc/{pid}");
        // SAFETY: a plain question.
        if fs::metadata(&at).ok()?.uid() != unsafe { libc::getuid() } {
            return None;
        }
        let stat = fs::read_to_string(format!("{at}/stat")).ok()?;
        let statm = fs::read_to_string(format!("{at}/statm")).ok()?;
        let read = super::stat(&stat)?;
        let (second, page) = units();
        let mut parts = statm.split_whitespace().skip(1).map(str::parse::<u64>);
        let (resident, shared) = (parts.next()?.ok()?, parts.next()?.ok()?);
        let proc = Proc {
            worked: read.ticks * (1_000_000_000 / second),
            ended: read.ended * (1_000_000_000 / second),
            mem: resident.saturating_sub(shared) * page,
        };
        Some(((pid, booted() + read.started / second), proc))
    }

    pub fn kin(pid: libc::pid_t) -> Option<Kin> {
        let read = super::stat(&fs::read_to_string(format!("/proc/{pid}/stat")).ok()?)?;
        Some(Kin {
            who: (pid, booted() + read.started / units().0),
            parent: read.parent,
            session: read.session,
        })
    }

    pub fn args(pid: libc::pid_t) -> Option<Vec<String>> {
        let text = fs::read(format!("/proc/{pid}/cmdline")).ok()?;
        let words = text.split(|b| *b == 0).filter(|word| !word.is_empty());
        Some(
            words
                .map(|word| String::from_utf8_lossy(word).into_owned())
                .collect(),
        )
    }

    pub fn all() -> HashMap<Who, Proc> {
        crate::proc::all().into_iter().filter_map(one).collect()
    }

    /// Ticks in a second, and bytes in a page.
    fn units() -> (u64, u64) {
        // SAFETY: only reads constants of the system.
        let of = |name| unsafe { libc::sysconf(name) }.max(1) as u64;
        (of(libc::_SC_CLK_TCK), of(libc::_SC_PAGESIZE))
    }

    /// When the computer was started, in Unix seconds.
    fn booted() -> u64 {
        static BOOTED: OnceLock<u64> = OnceLock::new();
        *BOOTED.get_or_init(|| {
            let stat = fs::read_to_string("/proc/stat").unwrap_or_default();
            let line = stat.lines().find_map(|line| line.strip_prefix("btime "));
            line.and_then(|n| n.trim().parse().ok()).unwrap_or(0)
        })
    }

    pub fn name(pid: libc::pid_t) -> Option<String> {
        let name = fs::read_to_string(format!("/proc/{pid}/comm")).ok()?;
        Some(name.trim_end().to_string())
    }

    pub fn cwd(pid: libc::pid_t) -> Option<std::path::PathBuf> {
        fs::read_link(format!("/proc/{pid}/cwd")).ok()
    }

    pub fn path(pid: libc::pid_t) -> Option<String> {
        let path = fs::read_link(format!("/proc/{pid}/exe")).ok()?;
        path.into_os_string().into_string().ok()
    }
}

/// What a Mac says of how a program was started: how many words, the path of the
/// program, zeros, the words. Its environment follows, which is left alone.
#[cfg(any(target_os = "macos", test))]
fn words(text: &[u8]) -> Option<Vec<String>> {
    let (count, text) = text.split_first_chunk::<4>()?;
    let count = usize::try_from(i32::from_ne_bytes(*count)).ok()?;
    let path = text.iter().position(|b| *b == 0)?;
    let rest = &text[path..];
    let first = rest.iter().position(|b| *b != 0)?;
    let words = rest[first..].split(|b| *b == 0).take(count);
    Some(
        words
            .map(|word| String::from_utf8_lossy(word).into_owned())
            .collect(),
    )
}

/// What is read of `/proc/<pid>/stat`.
#[cfg(any(target_os = "linux", test))]
#[derive(Debug, PartialEq)]
struct Stat {
    parent: libc::pid_t,
    session: libc::pid_t,
    ticks: u64,
    /// Of those it started that have ended.
    ended: u64,
    /// In ticks after the computer was started.
    started: u64,
}

/// `None`: it is none, or of one that has ended and only waits for its parent.
#[cfg(any(target_os = "linux", test))]
fn stat(text: &str) -> Option<Stat> {
    // "pid (name) state parent ...": the name can have anything in it.
    let (_, rest) = text.rsplit_once(')')?;
    let parts: Vec<&str> = rest.split_whitespace().collect();
    let number = |at: usize| parts.get(at)?.parse::<u64>().ok();
    if matches!(*parts.first()?, "Z" | "X") {
        return None;
    }
    let id = |at: usize| parts.get(at)?.parse().ok();
    Some(Stat {
        parent: id(1)?,
        session: id(3)?,
        ticks: number(11)? + number(12)?,
        ended: number(13)? + number(14)?,
        started: number(19)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    fn row(pid: libc::pid_t, cpu: Option<f64>, mem: u64) -> Row {
        Row {
            who: (pid, 1),
            cpu,
            mem,
        }
    }

    #[test]
    fn the_first_ones_are_those_that_take_the_most() {
        let rows = || {
            vec![
                row(1, Some(0.1), 500),
                row(2, Some(2.5), 100),
                row(3, None, 900),
                row(4, Some(0.7), 300),
                row(5, None, 950),
            ]
        };
        let pids = |by, most| -> Vec<libc::pid_t> {
            let rows = first(rows(), by, most);
            rows.iter().map(|row| row.who.0).collect()
        };
        assert_eq!(pids("cpu", 4), [2, 4, 1, 5]);
        assert_eq!(pids("mem", 2), [5, 3]);
    }

    #[test]
    fn an_app_is_called_as_people_know_it() {
        let helper = "/Applications/Google Chrome.app/Contents/Frameworks/Google Chrome Framework.framework/Helpers/Google Chrome Helper.app/Contents/MacOS/Google Chrome Helper";
        assert_eq!(app_of(helper).as_deref(), Some("Google Chrome"));
        assert_eq!(app_of("/opt/homebrew/bin/node"), None);
        assert_eq!(app_of("/.app/x"), None);
    }

    #[test]
    fn a_line_of_linux_is_read_whatever_the_name_is() {
        let line = |state: &str| {
            format!("42 (a) (b c) {state} 7 42 41 0 -1 4194560 1 2 3 4 250 50 30 9 20 0 1 0 123456 1000 200 18446744073709551615\n")
        };
        let read = Stat {
            parent: 7,
            session: 41,
            ticks: 300,
            ended: 39,
            started: 123_456,
        };
        assert_eq!(stat(&line("S")), Some(read));
        assert_eq!(stat(&line("Z")), None);
        assert_eq!(stat("42 (a) S 7"), None);
    }

    #[test]
    fn the_words_of_a_mac_are_read_and_nothing_after_them() {
        let text = |count: i32| {
            let mut text = count.to_ne_bytes().to_vec();
            text.extend(b"/bin/x\0\0\0\0claude\0--resume\0\0TOKEN=1\0");
            text
        };
        assert_eq!(words(&text(3)).unwrap(), ["claude", "--resume", ""]);
        assert_eq!(words(&text(0)).unwrap(), [""; 0]);
        assert_eq!(words(&text(-1)), None);
        assert_eq!(words(b"\x01\0"), None);
    }

    #[test]
    fn who_started_whom_is_known_and_with_what() {
        let me = std::process::id() as libc::pid_t;
        let mut child = Command::new("sleep").arg("31").spawn().unwrap();
        let pid = child.id() as libc::pid_t;
        // A new program has its name a moment before its words.
        let (its, end) = (["sleep", "31"], Instant::now() + Duration::from_secs(10));
        while args(pid).is_none_or(|words| words != its) && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(args(pid).unwrap(), its);
        assert_eq!(short_name(pid).unwrap(), "sleep");
        let all = kin();
        let of = |pid| all.iter().find(|kin| kin.who.0 == pid).copied();
        let (mine, its) = (of(me).unwrap(), of(pid).unwrap());
        assert_eq!((its.parent, its.session), (me, mine.session));
        assert_eq!(its.who, one(pid).unwrap().0);
        // One that is not ours is there too.
        assert_eq!(of(1).unwrap().parent, 0);
        child.kill().unwrap();
        child.wait().unwrap();
        assert!(!kin().iter().any(|kin| kin.who == its.who));
    }

    #[test]
    fn this_one_is_there_and_is_not_ended() {
        let me = std::process::id() as libc::pid_t;
        let procs = Procs::default();
        let before = Instant::now();
        // At work until the second reading, in another thread.
        let top = std::thread::scope(|s| {
            let busy = s.spawn(|| {
                let mut x = 0u64;
                while before.elapsed() < Duration::from_millis(600) {
                    x = std::hint::black_box(x + 1);
                }
            });
            let top = procs.top("cpu", 100_000);
            busy.join().unwrap();
            top
        });
        assert_eq!(top["supported"], true);
        let rows = top["rows"].as_array().unwrap();
        let mine = rows.iter().find(|row| row["pid"] == me).expect("this one");
        assert_eq!(mine["own"], true);
        assert!(mine["mem"].as_u64().unwrap() > 500_000, "{mine}");
        let cpu = mine["cpu"].as_f64().unwrap();
        assert!((0.1..200.0).contains(&cpu), "{mine}");
        let started = mine["started"].as_u64().unwrap();
        let age = crate::remote::devices::now() as i64 - started as i64;
        assert!((0..3600).contains(&age), "{age}");
        for pid in [me.into(), 1, 0, -1, i64::MAX] {
            assert!(end(pid, started, false).is_err(), "{pid}");
        }
        // Again, right away: over a time that says something.
        let read = || procs.last.lock().unwrap().as_ref().unwrap().at;
        let first = read();
        assert_eq!(procs.top("mem", 1)["rows"].as_array().unwrap().len(), 1);
        assert!(read() - first >= APART);
    }

    #[test]
    fn only_the_one_that_was_shown_is_ended() {
        let mut child = Command::new("sleep").arg("30").spawn().unwrap();
        let pid = child.id() as libc::pid_t;
        // Until it is `sleep`.
        while os::name(pid).as_deref() != Some("sleep") {
            std::thread::sleep(Duration::from_millis(5));
        }
        let ((_, started), _) = os::one(pid).unwrap();
        let gone = "the process has already ended";
        assert_eq!(end(pid.into(), started + 1, true), Err(gone.into()));
        assert_eq!(end(pid.into(), started, false), Ok(()));
        // It has ended, but nobody has noticed yet.
        while os::one(pid).is_some() {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(end(pid.into(), started, false).is_err());
        assert!(!child.wait().unwrap().success());
    }
}
