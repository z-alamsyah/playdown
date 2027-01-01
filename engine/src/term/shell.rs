//! The shell a terminal runs, and what it finds around it.

use std::ffi::{CStr, OsString};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use tokio::process::Command;

/// The startup file that has zsh say how each command ended. The person's own
/// files are read as ever, see the comments in it.
const ZSHENV: &str = include_str!("../../shell/zshenv");

/// About another terminal than the one that opens: the engine may have been
/// started in one. `CLAUDECODE` makes Claude Code refuse to start.
pub const NOT_PASSED_ON: &[&str] = &[
    "CLAUDECODE",
    "CLAUDE_CODE_ENTRYPOINT",
    "COLUMNS",
    "INVOCATION_ID",
    "ITERM_PROFILE",
    "ITERM_SESSION_ID",
    "JOURNAL_STREAM",
    "LINES",
    "LC_TERMINAL",
    "LC_TERMINAL_VERSION",
    "MANAGERPID",
    "MANAGERPIDFDID",
    "MEMORY_PRESSURE_WATCH",
    "MEMORY_PRESSURE_WRITE",
    "NOTIFY_SOCKET",
    "OLDPWD",
    "PLAYDOWN_METER_DIR",
    "PWD",
    "SHLVL",
    "SSH_CLIENT",
    "SSH_CONNECTION",
    "SSH_TTY",
    "STY",
    "SYSTEMD_EXEC_PID",
    "TERMCAP",
    "TERMINFO",
    "TERM_PROGRAM",
    "TERM_PROGRAM_VERSION",
    "TERM_SESSION_ID",
    "TMUX",
    "TMUX_PANE",
    "VTE_VERSION",
    "WINDOWID",
    "XPC_FLAGS",
    "XPC_SERVICE_NAME",
];

/// What makes text UTF-8 when nothing says so: an engine that the system
/// started knows no language, and a shell then takes a letter like \u{e9} apart.
const UTF8: &str = if cfg!(target_os = "macos") {
    "en_US.UTF-8"
} else {
    "C.UTF-8"
};

#[derive(Clone)]
pub struct Shell {
    program: PathBuf,
    /// The folder with `ZSHENV`, for a zsh that is to say how commands ended.
    zdotdir: Option<PathBuf>,
    /// Where `pd-meter` puts what Claude Code says of itself (`meters/`).
    meters: Option<PathBuf>,
}

impl Shell {
    /// The person's own shell. `reports`: a folder for `ZSHENV`, if commands are
    /// to say how they ended. Without that file the shell just starts as ever.
    pub fn of_person(reports: Option<PathBuf>) -> Shell {
        let program = std::env::var_os("SHELL")
            .map(PathBuf::from)
            .filter(|shell| is_program(shell))
            .or_else(|| from_the_system().filter(|shell| is_program(shell)))
            .unwrap_or_else(|| "/bin/sh".into());
        let zsh = program.file_name().is_some_and(|name| name == "zsh");
        let zdotdir =
            reports
                .filter(|_| zsh)
                .filter(|folder| match keep(folder, ".zshenv", ZSHENV) {
                    Ok(()) => true,
                    Err(e) => {
                        crate::log::line(&format!("[terminal] {}: {e}", folder.display()));
                        false
                    }
                });
        Shell {
            program,
            zdotdir,
            meters: None,
        }
    }

    pub fn with_meters(mut self, folder: &Path) -> Shell {
        self.meters = Some(folder.into());
        self
    }

    pub fn program(&self) -> &std::ffi::OsStr {
        self.program.as_os_str()
    }

    /// What a new terminal is called until its program says a title.
    pub fn name(&self) -> String {
        self.program.file_name().map_or_else(
            || "shell".into(),
            |name| name.to_string_lossy().into_owned(),
        )
    }

    pub fn command(&self, id: &str, folder: &Path) -> Command {
        let mut command = Command::new(&self.program);
        // A login shell reads the person's profile: the system starts the engine
        // with hardly a PATH.
        command.arg("-l").current_dir(folder);
        for name in NOT_PASSED_ON {
            command.env_remove(name);
        }
        command
            .env("TERM", "xterm-256color")
            .env("COLORTERM", "truecolor")
            .env("PLAYDOWN_TERM_ID", id);
        if let Some(folder) = &self.meters {
            command.env("PLAYDOWN_METER_DIR", folder);
        }
        let says_letters = |name| std::env::var_os(name).is_some_and(|value| !value.is_empty());
        if !["LC_ALL", "LC_CTYPE", "LANG"].into_iter().any(says_letters) {
            command.env("LANG", UTF8);
        }
        if let Some(folder) = &self.zdotdir {
            let own: Option<OsString> = std::env::var_os("ZDOTDIR");
            if let Some(own) = own {
                command.env("PLAYDOWN_USER_ZDOTDIR", own);
            }
            command.env("ZDOTDIR", folder);
        }
        command
    }
}

fn is_program(path: &Path) -> bool {
    path.is_absolute()
        && std::fs::metadata(path)
            .is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
}

/// The login shell that the system has for this person.
fn from_the_system() -> Option<PathBuf> {
    // SAFETY: a structure of numbers and pointers, filled in below.
    let mut entry: libc::passwd = unsafe { std::mem::zeroed() };
    let mut found = std::ptr::null_mut();
    let mut text = vec![0 as libc::c_char; 16 * 1024];
    // SAFETY: writes into `entry` and at most the length of `text`.
    unsafe {
        libc::getpwuid_r(
            libc::getuid(),
            &mut entry,
            text.as_mut_ptr(),
            text.len(),
            &mut found,
        );
    }
    if found.is_null() || entry.pw_shell.is_null() {
        return None;
    }
    // SAFETY: a text that ends, inside `text`, which is still there.
    let shell = unsafe { CStr::from_ptr(entry.pw_shell) };
    Some(PathBuf::from(shell.to_str().ok()?))
}

/// See to it that `folder` has a file with this in it. A shell that starts at
/// this moment never reads half of it.
fn keep(folder: &Path, name: &str, text: &str) -> std::io::Result<()> {
    let file = folder.join(name);
    if std::fs::read_to_string(&file).is_ok_and(|there| there == text) {
        return Ok(());
    }
    crate::home::private_dir(folder)?;
    crate::remote::devices::write_private(&file, text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shell_is_there_and_has_a_name() {
        let shell = Shell::of_person(None);
        assert!(is_program(&shell.program), "{}", shell.program.display());
        assert!(!shell.name().is_empty());
        assert!(from_the_system().is_some_and(|shell| shell.is_absolute()));
    }

    #[test]
    fn the_startup_file_is_written_once_and_is_good_zsh() {
        let dir = std::env::temp_dir().join(format!("pd-shell-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        keep(&dir, ".zshenv", "old").unwrap();
        keep(&dir, ".zshenv", ZSHENV).unwrap();
        let written = || {
            std::fs::metadata(dir.join(".zshenv"))
                .unwrap()
                .modified()
                .unwrap()
        };
        let first = written();
        keep(&dir, ".zshenv", ZSHENV).unwrap();
        assert_eq!(written(), first);
        if Path::new("/bin/zsh").exists() {
            let good = std::process::Command::new("/bin/zsh")
                .arg("-n")
                .arg(dir.join(".zshenv"))
                .status();
            assert!(good.unwrap().success());
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
