//! The processes that a session of the engine has running, and whether one that
//! talks to the engine is among them.

use std::time::Duration;

/// How long they get to end by themselves.
pub const GRACE: Duration = Duration::from_secs(3);

/// To be called before a program is started with a step of our own in between
/// (`pre_exec`), which takes a `fork`. A Mac sets its notifications up when
/// something in the process first needs them. A `fork` by another thread at that
/// very moment makes a process that the system ends before the program runs, and
/// nobody is told why. Once they are there, it cannot happen.
pub fn before_fork() {
    #[cfg(target_os = "macos")]
    {
        unsafe extern "C" {
            fn notify_is_valid_token(token: libc::c_int) -> bool;
        }
        // SAFETY: a plain question, which sets them up or waits until they are.
        unsafe { notify_is_valid_token(0) };
    }
}

/// Everything in the session that process `leader` began, but not what has
/// already ended. That also has the jobs a shell put in the background, and
/// those it left behind when it ended. A program that began a session of its
/// own, as a server does that is meant to stay, is not in it.
pub fn of_session(leader: libc::pid_t) -> Vec<libc::pid_t> {
    all()
        .into_iter()
        // SAFETY: a plain question.
        .filter(|pid| *pid > 1 && unsafe { libc::getsid(*pid) } == leader && !has_ended(*pid))
        .collect()
}

pub fn tell(pids: &[libc::pid_t], signal: libc::c_int) {
    for pid in pids {
        // SAFETY: a signal to a process of a session that is ours.
        unsafe { libc::kill(*pid, signal) };
    }
}

/// End a session: ask everything in it, and make sure of it.
pub async fn end_session(leader: libc::pid_t) {
    let asked = of_session(leader);
    tell(&asked, libc::SIGHUP);
    // One that is stopped (Ctrl+Z) only hears it when it goes on.
    tell(&asked, libc::SIGCONT);
    let end = tokio::time::Instant::now() + GRACE;
    let mut wait = Duration::from_millis(5);
    loop {
        // Only as long as something is there can the number not be another's.
        let left = of_session(leader);
        if left.is_empty() {
            return;
        }
        if tokio::time::Instant::now() >= end {
            tell(&left, libc::SIGKILL);
            return;
        }
        tokio::time::sleep(wait).await;
        wait = (wait * 2).min(Duration::from_millis(100));
    }
}

/// Whether `pid` runs in a session of the engine `engine`: an agent, or what it
/// started. One that was let go of in both ways (another parent, and a session
/// of its own) is not found.
pub fn is_inside(pid: libc::pid_t, engine: libc::pid_t) -> bool {
    // Nothing can be said of one that is gone already: not trusted either.
    let Some(below) = is_below(pid, engine) else {
        return true;
    };
    // What a shell left in the background when it ended has another parent,
    // but is still in its session.
    // SAFETY: a plain question.
    below || is_below(unsafe { libc::getsid(pid) }, engine).unwrap_or(false)
}

/// `None`: there is no such process.
fn is_below(pid: libc::pid_t, engine: libc::pid_t) -> Option<bool> {
    // One on the way up can end while it is looked at: its children have
    // another parent then.
    for _ in 0..3 {
        parent(pid)?;
        let mut at = Some(pid);
        while let Some(pid) = at.filter(|pid| *pid > 1) {
            if pid == engine {
                return Some(true);
            }
            at = parent(pid);
        }
        if at.is_some() {
            return Some(false);
        }
    }
    None
}

/// Who started this process. `None`: there is no such process.
#[cfg(target_os = "macos")]
fn parent(pid: libc::pid_t) -> Option<libc::pid_t> {
    // SAFETY: a structure of plain numbers, filled in by the system.
    let mut info: libc::proc_bsdshortinfo = unsafe { std::mem::zeroed() };
    let size = std::mem::size_of_val(&info) as libc::c_int;
    // The short one is also told of what runs as root, as `login` and `sudo`.
    let what = libc::PROC_PIDT_SHORTBSDINFO;
    // SAFETY: fills in at most `size` bytes.
    let got =
        unsafe { libc::proc_pidinfo(pid, what, 0, std::ptr::from_mut(&mut info).cast(), size) };
    (got == size).then_some(info.pbsi_ppid as libc::pid_t)
}

#[cfg(target_os = "linux")]
fn parent(pid: libc::pid_t) -> Option<libc::pid_t> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    // "pid (name) state parent ...": the name can have anything in it.
    let mut rest = stat.rsplit(')').next()?.split_whitespace();
    rest.nth(1)?.parse().ok()
}

#[cfg(target_os = "macos")]
pub fn all() -> Vec<libc::pid_t> {
    // SAFETY: without a buffer it only says how many there are.
    let count = unsafe { libc::proc_listallpids(std::ptr::null_mut(), 0) };
    // Room for some that begin right now.
    let mut pids = vec![0 as libc::pid_t; count.max(0) as usize + 64];
    let size = std::mem::size_of_val(&pids[..]) as libc::c_int;
    // SAFETY: fills in at most `size` bytes.
    let count = unsafe { libc::proc_listallpids(pids.as_mut_ptr().cast(), size) };
    pids.truncate(count.max(0) as usize);
    pids
}

/// Has it ended, and only waits for whoever started it to notice?
#[cfg(target_os = "macos")]
pub fn has_ended(pid: libc::pid_t) -> bool {
    // SAFETY: a structure of plain numbers, filled in by the system.
    let mut info: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
    let size = std::mem::size_of_val(&info) as libc::c_int;
    // SAFETY: fills in at most `size` bytes.
    let got = unsafe {
        libc::proc_pidinfo(
            pid,
            libc::PROC_PIDTBSDINFO,
            0,
            std::ptr::from_mut(&mut info).cast(),
            size,
        )
    };
    got != size || info.pbi_status == libc::SZOMB
}

#[cfg(target_os = "linux")]
pub fn all() -> Vec<libc::pid_t> {
    let Ok(dir) = std::fs::read_dir("/proc") else {
        return Vec::new();
    };
    dir.flatten()
        .filter_map(|entry| entry.file_name().to_str()?.parse().ok())
        .collect()
}

#[cfg(target_os = "linux")]
pub fn has_ended(pid: libc::pid_t) -> bool {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap_or_default();
    // "pid (name) state ...": the name can have anything in it.
    let state = stat
        .rsplit(')')
        .next()
        .and_then(|rest| rest.trim_start().chars().next());
    matches!(state, None | Some('Z' | 'X'))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    #[test]
    fn who_is_below_an_engine_is_inside_of_it() {
        let me = std::process::id() as libc::pid_t;
        let mut child = Command::new("sleep").arg("30").spawn().unwrap();
        let pid = child.id() as libc::pid_t;
        assert_eq!(parent(pid), Some(me));
        assert!(is_inside(pid, me));
        assert!(is_inside(me, parent(me).unwrap()));
        // The other way round, and a stranger.
        assert!(!is_inside(me, pid));
        assert!(!is_inside(1, me));
        child.kill().unwrap();
        child.wait().unwrap();
        assert!(is_inside(pid, me), "gone: nothing can be said of it");
    }
}
