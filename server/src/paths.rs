//! Where the daemon keeps its socket, lock and log, and a few lookups that
//! must not trust the environment an SSH command starts with.

use std::ffi::CStr;
use std::fs::{self, File, OpenOptions};
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

pub const SOCKET: &str = "daemon.sock";
pub const LOCK: &str = "daemon.lock";
pub const LOG: &str = "daemon.log";
/// Link to the SSH agent of the latest `connect`, for sessions' SSH_AUTH_SOCK.
pub const AGENT: &str = "agent.sock";
const LOG_MAX: u64 = 1024 * 1024;

/// `~/.playdown/server/<host>` (or `PLAYDOWN_SERVER_DIR`), created
/// owner-only. Per host because a home folder shared over NFS would
/// otherwise make machines fight over one lock. Not `$XDG_RUNTIME_DIR`:
/// logind deletes it when the user's last login session ends, which is
/// exactly when sessions must live on.
pub fn base_dir() -> io::Result<PathBuf> {
    let dir = match std::env::var_os("PLAYDOWN_SERVER_DIR") {
        Some(d) if !d.is_empty() => PathBuf::from(d),
        _ => {
            let host: String = hostname()
                .chars()
                .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | '_'))
                .take(40)
                .collect();
            let host = if host.is_empty() {
                "local".into()
            } else {
                host
            };
            home()?.join(".playdown").join("server").join(host)
        }
    };
    fs::create_dir_all(&dir)?;
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o700))?;
    // sun_path is 104 bytes on macOS, 108 on Linux.
    if dir.join(SOCKET).as_os_str().len() >= 104 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!(
                "state folder path is too long for a socket: {}",
                dir.display()
            ),
        ));
    }
    Ok(dir)
}

/// The daemon's log (its stderr), cut back when it grows past 1 MiB.
pub fn open_log(dir: &Path) -> io::Result<File> {
    let path = dir.join(LOG);
    if fs::metadata(&path)
        .map(|m| m.len() > LOG_MAX)
        .unwrap_or(false)
    {
        let _ = fs::remove_file(&path);
    }
    let f = OpenOptions::new().create(true).append(true).open(&path)?;
    let _ = fs::set_permissions(&path, fs::Permissions::from_mode(0o600));
    Ok(f)
}

/// The passwd entry for this user, for when HOME or SHELL are missing.
fn passwd_field(pick: fn(&libc::passwd) -> *const libc::c_char) -> Option<String> {
    let mut pw: libc::passwd = unsafe { std::mem::zeroed() };
    let mut out: *mut libc::passwd = std::ptr::null_mut();
    let mut buf = vec![0 as libc::c_char; 16 * 1024];
    let rc = unsafe {
        libc::getpwuid_r(
            libc::getuid(),
            &mut pw,
            buf.as_mut_ptr(),
            buf.len(),
            &mut out,
        )
    };
    if rc != 0 || out.is_null() {
        return None;
    }
    let p = pick(&pw);
    if p.is_null() {
        return None;
    }
    let s = unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned();
    (!s.is_empty()).then_some(s)
}

pub fn home() -> io::Result<PathBuf> {
    if let Some(h) = std::env::var_os("HOME").filter(|h| !h.is_empty()) {
        return Ok(PathBuf::from(h));
    }
    passwd_field(|pw| pw.pw_dir)
        .map(PathBuf::from)
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "cannot find the home folder"))
}

/// The user's login shell: `$SHELL`, else the passwd entry, else /bin/sh.
pub fn login_shell() -> String {
    std::env::var("SHELL")
        .ok()
        .filter(|s| !s.is_empty() && Path::new(s).exists())
        .or_else(|| passwd_field(|pw| pw.pw_shell))
        .unwrap_or_else(|| "/bin/sh".into())
}

/// `~` and `~/x` relative to the home folder; anything else as given.
pub fn expand_home(p: &str) -> PathBuf {
    let home = home().unwrap_or_else(|_| "/".into());
    if p.is_empty() || p == "~" {
        home
    } else if let Some(rest) = p.strip_prefix("~/") {
        home.join(rest)
    } else {
        PathBuf::from(p)
    }
}

pub fn hostname() -> String {
    let mut buf = [0 as libc::c_char; 256];
    if unsafe { libc::gethostname(buf.as_mut_ptr(), buf.len()) } != 0 {
        return String::new();
    }
    buf[buf.len() - 1] = 0;
    unsafe { CStr::from_ptr(buf.as_ptr()) }
        .to_string_lossy()
        .into_owned()
}
