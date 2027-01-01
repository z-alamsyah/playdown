//! A terminal of the system (a pseudoterminal), and a program in it.
//!
//! Straight from the system's own calls: opening one, giving it a size and
//! making it the terminal of a program is all that is needed of them.

use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::process::Stdio;
use tokio::process::{Child, Command};

/// Columns and rows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Size {
    pub cols: u16,
    pub rows: u16,
}

impl Size {
    /// The largest that a client gets.
    pub fn new(cols: u64, rows: u64) -> Size {
        Size {
            cols: cols.clamp(1, 500) as u16,
            rows: rows.clamp(1, 300) as u16,
        }
    }

    fn system(self) -> libc::winsize {
        libc::winsize {
            ws_row: self.rows,
            ws_col: self.cols,
            ws_xpixel: 0,
            ws_ypixel: 0,
        }
    }
}

/// Our end of a terminal. Reading and writing never wait.
pub struct Pty(OwnedFd);

impl AsRawFd for Pty {
    fn as_raw_fd(&self) -> RawFd {
        self.0.as_raw_fd()
    }
}

fn done(result: libc::c_int) -> io::Result<libc::c_int> {
    if result == -1 {
        Err(io::Error::last_os_error())
    } else {
        Ok(result)
    }
}

impl Pty {
    /// Opens a terminal and starts `command` in it, as the leader of a session
    /// of its own.
    pub fn start(mut command: Command, size: Size) -> io::Result<(Pty, Child)> {
        let (mut ours, mut theirs) = (-1, -1);
        let mut size = size.system();
        // SAFETY: two numbers to fill in, and a size to read.
        done(unsafe {
            libc::openpty(
                &mut ours,
                &mut theirs,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                &raw mut size,
            )
        })?;
        // SAFETY: just opened, and nobody else's.
        let (ours, theirs) = unsafe { (OwnedFd::from_raw_fd(ours), OwnedFd::from_raw_fd(theirs)) };
        // SAFETY: flags of a file that is ours.
        unsafe {
            done(libc::fcntl(
                ours.as_raw_fd(),
                libc::F_SETFD,
                libc::FD_CLOEXEC,
            ))?;
            done(libc::fcntl(
                theirs.as_raw_fd(),
                libc::F_SETFD,
                libc::FD_CLOEXEC,
            ))?;
            let flags = done(libc::fcntl(ours.as_raw_fd(), libc::F_GETFL))?;
            done(libc::fcntl(
                ours.as_raw_fd(),
                libc::F_SETFL,
                flags | libc::O_NONBLOCK,
            ))?;
        }
        command
            .stdin(Stdio::from(theirs.try_clone()?))
            .stdout(Stdio::from(theirs.try_clone()?))
            .stderr(Stdio::from(theirs))
            .kill_on_drop(true);
        crate::proc::before_fork();
        // SAFETY: only calls that are allowed between fork and exec.
        unsafe { command.pre_exec(become_its_own) };
        let child = command.spawn()?;
        // `command` still has their end open; without this the terminal would
        // never end.
        drop(command);
        Ok((Pty(ours), child))
    }

    pub fn resize(&self, size: Size) -> io::Result<()> {
        let size = size.system();
        // SAFETY: reads a size.
        done(unsafe { libc::ioctl(self.as_raw_fd(), libc::TIOCSWINSZ, &size) }).map(|_| ())
    }

    /// The process group that has the screen and the keyboard now.
    pub fn in_front(&self) -> Option<libc::pid_t> {
        // SAFETY: a plain question.
        let group = unsafe { libc::tcgetpgrp(self.as_raw_fd()) };
        (group > 1).then_some(group)
    }

    /// `Ok(0)`: every program has let go of the terminal.
    pub fn read(&self, buf: &mut [u8]) -> io::Result<usize> {
        // SAFETY: writes at most the length of `buf`.
        let n = unsafe { libc::read(self.as_raw_fd(), buf.as_mut_ptr().cast(), buf.len()) };
        match usize::try_from(n) {
            Ok(n) => Ok(n),
            Err(_) => match io::Error::last_os_error() {
                // How Linux says so.
                e if e.raw_os_error() == Some(libc::EIO) => Ok(0),
                e => Err(e),
            },
        }
    }

    pub fn write(&self, data: &[u8]) -> io::Result<usize> {
        // SAFETY: reads at most the length of `data`.
        let n = unsafe { libc::write(self.as_raw_fd(), data.as_ptr().cast(), data.len()) };
        usize::try_from(n).map_err(|_| io::Error::last_os_error())
    }
}

/// In the new process, right before the program: a session of its own with this
/// terminal, and nothing that is the engine's.
fn become_its_own() -> io::Result<()> {
    // SAFETY: calls that are allowed here, with plain values.
    unsafe {
        done(libc::setsid())?;
        done(libc::ioctl(0, libc::TIOCSCTTY as _, 0))?;
        for signal in [
            libc::SIGHUP,
            libc::SIGINT,
            libc::SIGQUIT,
            libc::SIGTERM,
            libc::SIGCHLD,
            libc::SIGALRM,
            libc::SIGTSTP,
            libc::SIGTTIN,
            libc::SIGTTOU,
        ] {
            libc::signal(signal, libc::SIG_DFL);
        }
        // What the engine opens closes by itself. This is for what a library
        // opened without saying so, and for one opened this very moment.
        let most = match libc::sysconf(libc::_SC_OPEN_MAX) {
            n if (3..=4096).contains(&n) => n as libc::c_int,
            _ => 4096,
        };
        for fd in 3..most {
            let flags = libc::fcntl(fd, libc::F_GETFD);
            if flags != -1 {
                libc::fcntl(fd, libc::F_SETFD, flags | libc::FD_CLOEXEC);
            }
        }
    }
    Ok(())
}
