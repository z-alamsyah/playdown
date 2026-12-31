//! One engine per folder. The engine holds a lock on `engine.lock` for as long
//! as it lives, and the system lets go of it however the engine ends, so
//! nothing has to be cleaned up after a crash. What runs is written inside.

use serde_json::{json, Value};
use std::fs::{File, OpenOptions, TryLockError};
use std::io::{Read, Seek, SeekFrom, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::Path;
use std::time::{Duration, Instant};

/// The engine that holds the lock.
#[derive(Debug, Clone, PartialEq)]
pub struct Running {
    pub pid: u32,
    pub version: String,
    /// Empty: from before there was one.
    pub build: String,
    pub mode: String,
}

#[derive(Debug, PartialEq)]
pub enum Seen {
    Off,
    /// Someone holds the lock, and is not ready yet.
    Starting,
    On(Running),
}

pub struct Lock(File);

impl Lock {
    /// `None`: another engine has it.
    pub fn take(path: &Path) -> std::io::Result<Option<Lock>> {
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .mode(0o600)
            .open(path)?;
        // `look` holds it for an instant as well: that is not an engine.
        for _ in 0..25 {
            match file.try_lock() {
                Ok(()) => {
                    file.set_len(0)?;
                    return Ok(Some(Lock(file)));
                }
                Err(TryLockError::WouldBlock) => std::thread::sleep(Duration::from_millis(10)),
                Err(TryLockError::Error(e)) => return Err(e),
            }
        }
        Ok(None)
    }

    /// Ready: say who we are.
    pub fn write(&mut self, on: &Running) -> std::io::Result<()> {
        let text = json!({
            "pid": on.pid, "version": on.version, "build": on.build, "mode": on.mode
        });
        let text = text.to_string();
        self.0.set_len(0)?;
        self.0.seek(SeekFrom::Start(0))?;
        self.0.write_all(text.as_bytes())
    }

    /// Whether the file at `path` is still the one that is locked. It is not
    /// when someone removed the engine's folder: nobody could find this engine
    /// any more, and another one may be running in a new folder of that name.
    pub fn is_at(&self, path: &Path) -> bool {
        let id = |meta: std::fs::Metadata| (meta.dev(), meta.ino());
        match (self.0.metadata(), std::fs::metadata(path)) {
            (Ok(ours), Ok(there)) => id(ours) == id(there),
            _ => false,
        }
    }

    /// Stopping: nobody should count on us any more.
    pub fn clear(&mut self) {
        let _ = self.0.set_len(0);
    }
}

/// One `start` at a time: held until the file is dropped. The second would take
/// what the first one is just starting for something left behind.
pub fn turn(path: &Path, within: Duration) -> Result<File, String> {
    let no = |e: &dyn std::fmt::Display| format!("cannot lock {}: {e}", path.display());
    let file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .open(path)
        .map_err(|e| no(&e))?;
    let end = Instant::now() + within;
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(file),
            Err(TryLockError::WouldBlock) if Instant::now() < end => {
                std::thread::sleep(Duration::from_millis(20))
            }
            Err(e) => return Err(no(&e)),
        }
    }
}

/// Is an engine running, going by its lock?
pub fn look(path: &Path) -> Seen {
    let Ok(mut file) = File::open(path) else {
        return Seen::Off;
    };
    match file.try_lock_shared() {
        Err(TryLockError::WouldBlock) => {}
        _ => return Seen::Off,
    }
    let mut text = String::new();
    let _ = file.read_to_string(&mut text);
    let Ok(on) = serde_json::from_str::<Value>(&text) else {
        return Seen::Starting;
    };
    let word = |key: &str| on[key].as_str().unwrap_or_default().to_string();
    match on["pid"]
        .as_u64()
        .and_then(|pid| u32::try_from(pid).ok())
        .filter(|pid| *pid > 1)
    {
        Some(pid) => Seen::On(Running {
            pid,
            version: word("version"),
            build: word("build"),
            mode: word("mode"),
        }),
        None => Seen::Starting,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_holds_it_until_it_is_gone() {
        let path = crate::home::of_a_test("lock").join("engine.lock");
        assert_eq!(look(&path), Seen::Off);
        let mut lock = Lock::take(&path).unwrap().expect("free");
        assert_eq!(look(&path), Seen::Starting);
        assert!(
            Lock::take(&path).unwrap().is_none(),
            "a second engine got the lock"
        );
        let me = Running {
            pid: std::process::id(),
            version: "1.2.3".into(),
            build: "0123456789ab".into(),
            mode: "engine".into(),
        };
        lock.write(&me).unwrap();
        assert_eq!(look(&path), Seen::On(me));
        assert!(lock.is_at(&path));
        std::fs::rename(&path, path.with_extension("moved")).unwrap();
        assert!(!lock.is_at(&path), "its file is gone");
        std::fs::write(&path, "").unwrap();
        assert!(!lock.is_at(&path), "that is another file");
        std::fs::rename(path.with_extension("moved"), &path).unwrap();
        // Gone without a word, as in a crash: what it wrote is not believed.
        // A program that another test starts at this very moment has the lock as
        // well, until it is that program.
        drop(lock);
        let end = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while look(&path) != Seen::Off {
            assert!(std::time::Instant::now() < end, "still held");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        // And the next one starts with an empty page.
        let lock = Lock::take(&path).unwrap().expect("free again");
        assert_eq!(look(&path), Seen::Starting);
        drop(lock);
        std::fs::remove_file(&path).unwrap();
    }
}
