//! The processes that a session of the engine has running.

use std::time::Duration;

/// How long they get to end by themselves.
pub const GRACE: Duration = Duration::from_secs(3);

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

#[cfg(target_os = "macos")]
fn all() -> Vec<libc::pid_t> {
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
fn has_ended(pid: libc::pid_t) -> bool {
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
fn all() -> Vec<libc::pid_t> {
    let Ok(dir) = std::fs::read_dir("/proc") else {
        return Vec::new();
    };
    dir.flatten()
        .filter_map(|entry| entry.file_name().to_str()?.parse().ok())
        .collect()
}

#[cfg(target_os = "linux")]
fn has_ended(pid: libc::pid_t) -> bool {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap_or_default();
    // "pid (name) state ...": the name can have anything in it.
    let state = stat
        .rsplit(')')
        .next()
        .and_then(|rest| rest.trim_start().chars().next());
    matches!(state, None | Some('Z' | 'X'))
}
