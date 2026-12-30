//! The engine's folder and what is in it.

use crate::remote::devices::write_private;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};

/// Names the engine's folder.
pub const ENV: &str = "PLAYDOWN_ENGINE_HOME";

/// The longest path a unix socket may have on macOS (Linux takes 4 more).
const SOCK_MOST: usize = 103;

#[derive(Debug, Clone, PartialEq)]
pub struct Home {
    dir: PathBuf,
}

impl Home {
    /// The folder from the environment, or the usual one. While the Playdown
    /// before 2.0 is still in use the engine has a folder beside `~/.playdown`.
    pub fn find(demo: bool) -> Result<Home, String> {
        let person = std::env::var_os("HOME")
            .map(PathBuf::from)
            .filter(|h| h.is_absolute());
        let given = std::env::var_os(ENV)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from);
        Home::choose(given, person, demo)
    }

    pub fn choose(
        given: Option<PathBuf>,
        person: Option<PathBuf>,
        demo: bool,
    ) -> Result<Home, String> {
        let dir = match (given, &person) {
            (Some(dir), _) => dir,
            (None, Some(person)) => person.join(if demo {
                ".playdown-demo"
            } else {
                ".playdown-next"
            }),
            (None, None) => {
                return Err(format!(
                    "HOME is not set: name the engine's folder in {ENV}"
                ))
            }
        };
        if !dir.is_absolute() {
            return Err(format!(
                "{ENV} must be a full path, not \"{}\"",
                dir.display()
            ));
        }
        // It is made private (0700): never the home folder, or one around it.
        if person.is_some_and(|person| person.starts_with(&dir)) {
            return Err(format!(
                "{ENV} must be a folder of the engine's own, not {}",
                dir.display()
            ));
        }
        let home = Home { dir };
        let long = home.sock().as_os_str().len();
        if long > SOCK_MOST {
            return Err(format!("the engine's folder has too long a path: its socket would take {long} of {SOCK_MOST} characters"));
        }
        Ok(home)
    }

    /// Make the folder, for this person only.
    pub fn create(&self) -> Result<(), String> {
        let no = |e: std::io::Error| format!("cannot use {}: {e}", self.dir.display());
        private_dir(&self.dir).map_err(no)?;
        let meta = std::fs::metadata(&self.dir).map_err(no)?;
        // SAFETY: only reads this process's user.
        if meta.uid() != unsafe { libc::geteuid() } {
            return Err(format!("{} belongs to someone else", self.dir.display()));
        }
        if meta.mode() & 0o077 != 0 {
            std::fs::set_permissions(&self.dir, std::fs::Permissions::from_mode(0o700))
                .map_err(no)?;
        }
        Ok(())
    }

    /// This computer's ID in a group: made up once, and then the same for good.
    pub fn node(&self) -> std::io::Result<String> {
        let path = self.dir.join("node");
        let is_one = |id: &str| id.len() == 16 && id.bytes().all(|b| b.is_ascii_hexdigit());
        match std::fs::read_to_string(&path) {
            Ok(text) if is_one(text.trim()) => return Ok(text.trim().to_string()),
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
        let id = format!("{:016x}", rand::random::<u64>());
        write_private(&path, &format!("{id}\n"))?;
        Ok(id)
    }

    /// A folder inside this one that is empty at every start.
    #[cfg(feature = "demo")]
    pub fn anew(&self, name: &str) -> Result<Home, String> {
        let home = self.inside(name);
        match std::fs::remove_dir_all(&home.dir) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                return Err(format!("cannot empty {}: {e}", home.dir.display()))
            }
            _ => home.create()?,
        }
        Ok(home)
    }

    /// The folder of a made-up computer inside this one.
    #[cfg(feature = "demo")]
    pub fn inside(&self, name: &str) -> Home {
        Home {
            dir: self.dir.join(name),
        }
    }

    pub fn group(&self) -> PathBuf {
        self.dir.join("group.json")
    }
    pub fn dir(&self) -> &Path {
        &self.dir
    }
    pub fn sock(&self) -> PathBuf {
        self.dir.join("engine.sock")
    }
    pub fn lock(&self) -> PathBuf {
        self.dir.join("engine.lock")
    }
    /// Held by whoever is just starting an engine here.
    pub fn starting(&self) -> PathBuf {
        self.dir.join("start.lock")
    }
    pub fn log(&self) -> PathBuf {
        self.dir.join("engine.log")
    }
    pub fn devices(&self) -> PathBuf {
        self.dir.join("devices.json")
    }
    /// What is open, for after a restart (`store.rs`).
    pub fn state(&self) -> PathBuf {
        self.dir.join("state.db")
    }
    pub fn settings(&self) -> PathBuf {
        self.dir.join("settings.json")
    }
    /// What a shell in a terminal reads first.
    pub fn shell(&self) -> PathBuf {
        self.dir.join("shell")
    }
    pub fn web_profile(&self) -> PathBuf {
        self.dir.join("web-profile")
    }
}

/// A folder only this person can open, with the ones above it.
pub fn private_dir(dir: &Path) -> std::io::Result<()> {
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)
}

/// An empty folder for a unit test. The next run has the same one again, so
/// they do not pile up.
#[cfg(test)]
pub fn of_a_test(name: &str) -> PathBuf {
    use std::hash::{BuildHasher, BuildHasherDefault, DefaultHasher};
    // One checkout does not take it from another.
    let tests = std::env::current_exe().unwrap();
    let of = BuildHasherDefault::<DefaultHasher>::default().hash_one(tests.parent());
    let dir = std::env::temp_dir().join(format!("pde-unit-{:08x}-{name}", of as u32));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir(&dir).unwrap();
    dir
}

#[cfg(test)]
mod tests {
    use super::*;

    fn choose(given: Option<&str>, demo: bool) -> Result<Home, String> {
        Home::choose(
            given.map(PathBuf::from),
            Some(PathBuf::from("/Users/me")),
            demo,
        )
    }

    #[test]
    fn the_usual_folders_stay_out_of_the_old_playdowns() {
        assert_eq!(
            choose(None, false).unwrap().sock(),
            Path::new("/Users/me/.playdown-next/engine.sock")
        );
        assert_eq!(
            choose(None, true).unwrap().sock(),
            Path::new("/Users/me/.playdown-demo/engine.sock")
        );
        assert_eq!(
            choose(Some("/tmp/e"), true).unwrap().sock(),
            Path::new("/tmp/e/engine.sock")
        );
    }

    #[test]
    fn a_folder_that_is_not_its_own_is_refused() {
        for dir in ["relative/dir", "/Users/me", "/Users/me/", "/Users", "/"] {
            assert!(choose(Some(dir), false).is_err(), "{dir}");
        }
        assert!(choose(Some("/Users/me/engine"), false).is_ok());
        assert!(Home::choose(None, None, false).is_err());
    }

    #[test]
    fn a_computer_keeps_its_id() {
        let dir = std::env::temp_dir().join(format!("pde-node-{}", std::process::id()));
        let home = choose(dir.to_str(), false).unwrap();
        home.create().unwrap();
        let id = home.node().unwrap();
        assert_eq!(id.len(), 16);
        assert_eq!(home.node().unwrap(), id);
        std::fs::write(dir.join("node"), "half").unwrap();
        assert_eq!(home.node().unwrap().len(), 16);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_path_too_long_for_a_socket_is_said_before_anything_starts() {
        let fits = format!("/{}", "x".repeat(SOCK_MOST - "/engine.sock".len() - 1));
        assert!(choose(Some(&fits), false).is_ok());
        assert!(choose(Some(&format!("{fits}x")), false)
            .unwrap_err()
            .contains("too long"));
    }
}
