//! `engine.log`: what went wrong, for people to read. The engine's stderr is
//! that file, so the last words of a crash are in it too.
//!
//! Never what people type or read: no chat, no terminal text, no token or code,
//! no environment.

use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// The log never stays larger than this; when it gets there, the older half goes.
pub const MOST: u64 = 1 << 20;

/// How often the engine looks after its files: a log that others write to as
/// well, and whether its folder is still there.
pub const LOOK_EVERY: Duration = Duration::from_secs(10);

static PATH: OnceLock<PathBuf> = OnceLock::new();

/// For adding lines at the end, whoever else writes to it.
pub fn open(path: &Path) -> std::io::Result<File> {
    OpenOptions::new()
        .append(true)
        .create(true)
        .mode(0o600)
        .open(path)
}

/// A line of the command line's own, while no engine runs.
#[cfg(target_os = "macos")]
pub fn note(home: &crate::home::Home, text: &str) {
    if let Ok(mut file) = open(&home.log()) {
        let _ = writeln!(file, "{} {text}", stamp(SystemTime::now()));
    }
}

/// From here on stderr is the log, `line` keeps it small, and a panic is one
/// line in it.
pub fn init(path: PathBuf) -> std::io::Result<()> {
    let file = open(&path)?;
    // SAFETY: both are open; dup2 leaves `file` as it is.
    if unsafe { libc::dup2(file.as_raw_fd(), libc::STDERR_FILENO) } == -1 {
        return Err(std::io::Error::last_os_error());
    }
    let _ = trim(&path, MOST);
    let _ = PATH.set(path);
    std::panic::set_hook(Box::new(|panic| {
        let at = panic
            .location()
            .map(|l| format!("{}:{}", l.file(), l.line()))
            .unwrap_or_default();
        // A message put together at run time can quote what was being worked
        // on, a chat for one. Only text from the source code is written.
        let what = panic
            .payload()
            .downcast_ref::<&'static str>()
            .copied()
            .unwrap_or("(message left out)");
        write(&format!("[engine] panic at {at}: {what}"));
    }));
    Ok(())
}

/// One line. Never fails: a full disk must not take the engine down.
pub fn line(text: &str) {
    write(text);
    tidy();
}

fn write(text: &str) {
    let _ = writeln!(std::io::stderr(), "{} {text}", stamp(SystemTime::now()));
}

/// Cut the log back if it grew too large.
pub fn tidy() {
    if let Some(path) = PATH.get() {
        let _ = trim(path, MOST);
    }
}

/// Keep the newest half of `most` once a file is larger than `most`. Whoever
/// has it open for appending goes on at its new end.
pub fn trim(path: &Path, most: u64) -> std::io::Result<()> {
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let len = std::fs::metadata(path)?.len();
    if len <= most {
        return Ok(());
    }
    let mut file = OpenOptions::new().read(true).append(true).open(path)?;
    file.seek(SeekFrom::Start(len - most / 2))?;
    let mut newest = Vec::with_capacity(most as usize / 2);
    Read::take(&file, most / 2).read_to_end(&mut newest)?;
    // From the start of a line on.
    let from = newest.iter().position(|b| *b == b'\n').map_or(0, |i| i + 1);
    file.set_len(0)?;
    file.write_all(&newest[from..])
}

/// The last lines of the log. The file stays small, so all of it is read.
pub fn last(path: &Path, lines: usize) -> std::io::Result<String> {
    let bytes = match std::fs::read(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        read => read?,
    };
    let text = String::from_utf8_lossy(&bytes);
    let all: Vec<&str> = text.lines().collect();
    Ok(all[all.len().saturating_sub(lines)..].join("\n"))
}

/// `2026-12-30T09:05:07Z`.
fn stamp(at: SystemTime) -> String {
    let secs = at.duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
    let (days, rest) = ((secs / 86_400) as i64, secs % 86_400);
    // Days to a date, with years that start in March (Howard Hinnant's
    // `civil_from_days`), so a leap day is the last day of a year.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rest / 3_600,
        rest / 60 % 60,
        rest % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_are_written_as_dates() {
        let at = |secs| stamp(UNIX_EPOCH + Duration::from_secs(secs));
        assert_eq!(at(0), "1970-01-01T00:00:00Z");
        assert_eq!(at(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(at(1_735_689_599), "2024-12-31T23:59:59Z");
        assert_eq!(at(1_772_323_200), "2026-03-01T00:00:00Z");
    }

    #[test]
    fn a_log_that_is_too_large_keeps_its_newest_lines() {
        let path = std::env::temp_dir().join(format!("pde-log-{}", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let mut writer = open(&path).unwrap();
        for n in 0..200 {
            writeln!(writer, "line {n:03}").unwrap(); // 9 bytes
        }
        trim(&path, 10_000).unwrap();
        assert_eq!(
            std::fs::metadata(&path).unwrap().len(),
            1_800,
            "small enough: left alone"
        );
        trim(&path, 900).unwrap();
        // The one who had it open goes on at the end, with no hole in between.
        writeln!(writer, "line 200").unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert!(text.len() <= 460, "{}", text.len());
        assert_eq!(lines.last(), Some(&"line 200"));
        assert_eq!(lines[lines.len() - 2], "line 199");
        assert!(
            lines.iter().all(|l| l.len() == 8 && l.starts_with("line ")),
            "{:?}",
            lines[0]
        );
        assert_eq!(last(&path, 2).unwrap(), "line 199\nline 200");
        assert_eq!(last(&path, 0).unwrap(), "");
        assert_eq!(last(&path, 9_999).unwrap(), text.trim_end());
        std::fs::remove_file(&path).unwrap();
        assert_eq!(last(&path, 5).unwrap(), "", "no log yet");
    }
}
