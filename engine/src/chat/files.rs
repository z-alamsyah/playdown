//! Files that come with a message, and pictures small enough for a list.

use super::ops::Attached;
use crate::home::private_dir;
use crate::tool::Turn;
use base64::engine::general_purpose::STANDARD as B64;
use base64::read::DecoderReader;
use base64::Engine;
use std::fs::{File, OpenOptions};
use std::io;
use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::process::Command;

/// Older ones are removed when the next one is saved.
const KEPT: Duration = Duration::from_secs(3 * 24 * 3600);
/// The longer side of a picture in a list.
const SMALL: u32 = 144;
/// The same for a client that opens it.
const LARGE: u32 = 1600;
/// In base64. A larger one goes as a copy of that size.
pub const AS_IT_IS: usize = 1_200_000;
const WITHIN: Duration = Duration::from_secs(20);
const SIPS: &str = "/usr/bin/sips";

/// Where the files of messages go: Claude reads them from there.
#[derive(Clone)]
pub struct Uploads {
    dir: PathBuf,
}

/// A name that is safe to create: no folders, nothing hidden, no odd characters.
fn safe(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let good = |c: char| c.is_alphanumeric() || matches!(c, '.' | '-' | '_' | ' ');
    let clean: String = base
        .chars()
        .map(|c| if good(c) { c } else { '_' })
        .collect();
    let clean = clean.trim().trim_start_matches('.');
    let clean: String = clean.chars().take(100).collect();
    if clean.is_empty() {
        "file".into()
    } else {
        clean
    }
}

impl Uploads {
    pub fn new(dir: PathBuf) -> Uploads {
        Uploads { dir }
    }

    /// For the chats of somebody else, and tests.
    pub fn none() -> Uploads {
        // SAFETY: it only returns a number.
        let person = unsafe { libc::geteuid() };
        Uploads::new(std::env::temp_dir().join(format!("playdown-engine-{person}")))
    }

    /// A file that is gone as soon as nobody has it open.
    pub fn unseen(&self) -> io::Result<File> {
        let folder = self.folder()?;
        let mut file = OpenOptions::new();
        let file = file.read(true).write(true).create_new(true).mode(0o600);
        let file = file.open(folder.join("part"));
        std::fs::remove_dir_all(folder)?;
        file
    }

    /// A new folder in there that nobody else has, for one file.
    fn folder(&self) -> io::Result<PathBuf> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        private_dir(&self.dir)?;
        let meta = std::fs::symlink_metadata(&self.dir)?;
        // SAFETY: it only returns a number.
        if !meta.is_dir() || meta.uid() != unsafe { libc::geteuid() } {
            return Err(io::Error::other("the folder for uploads is not yours"));
        }
        if meta.permissions().mode() & 0o077 != 0 {
            std::fs::set_permissions(&self.dir, std::fs::Permissions::from_mode(0o700))?;
        }
        self.sweep();
        let now = SystemTime::now().duration_since(UNIX_EPOCH);
        let now = now.map_or(0, |now| now.as_nanos());
        let nth = NEXT.fetch_add(1, Ordering::Relaxed);
        let name = format!("{now:x}-{}-{nth}", std::process::id());
        let folder = self.dir.join(name);
        std::fs::DirBuilder::new().mode(0o700).create(&folder)?;
        Ok(folder)
    }

    fn sweep(&self) {
        let now = SystemTime::now();
        for folder in std::fs::read_dir(&self.dir).into_iter().flatten().flatten() {
            let meta = folder.path().symlink_metadata();
            let meta = meta.ok().filter(|meta| meta.is_dir());
            let age = meta.and_then(|meta| now.duration_since(meta.modified().ok()?).ok());
            if age.is_some_and(|age| age > KEPT) {
                let _ = std::fs::remove_dir_all(folder.path());
            }
        }
    }

    fn write(&self, name: &str, base64: &str) -> io::Result<PathBuf> {
        let folder = self.folder()?;
        let path = folder.join(safe(name));
        let mut to = OpenOptions::new();
        let mut to = to.write(true).create_new(true).mode(0o600).open(&path)?;
        let mut data = DecoderReader::new(base64.as_bytes(), &B64);
        if let Err(e) = io::copy(&mut data, &mut to) {
            let _ = std::fs::remove_dir_all(folder);
            return Err(e);
        }
        Ok(path)
    }

    pub fn save(&self, file: &Attached) -> Option<PathBuf> {
        let saved = self.write(&file.name, &file.data);
        saved
            .map_err(|e| crate::log::line(&format!("[chat] a file was not saved: {e}")))
            .ok()
    }

    /// A picture that is no larger than `most`. `None`: not on this computer.
    async fn copy(&self, turn: &Turn<'_>, from: &Path, most: u32, quality: u32) -> Option<Vec<u8>> {
        if !Path::new(SIPS).exists() {
            return None;
        }
        let folder = self.folder().ok()?;
        let to = folder.join("copy.jpg");
        let mut command = Command::new(SIPS);
        command.args(["-Z", &most.to_string(), "-s", "format", "jpeg"]);
        command.args(["-s", "formatOptions", &quality.to_string()]);
        command.arg(from).arg("--out").arg(&to);
        let done = turn.run(&mut command, WITHIN, 64 * 1024).await;
        let copy = std::fs::read(&to)
            .ok()
            .filter(|_| done.is_ok_and(|done| done.ok));
        let _ = std::fs::remove_dir_all(folder);
        copy
    }

    /// For a list, as a `data:` address. Empty: it cannot be made.
    pub async fn small(&self, turn: &Turn<'_>, picture: &Path) -> String {
        match self.copy(turn, picture, SMALL, 70).await {
            Some(copy) => format!("data:image/jpeg;base64,{}", B64.encode(copy)),
            None => String::new(),
        }
    }

    /// For a client that opens it: its kind, and the picture in base64.
    pub async fn large(
        &self,
        turn: &Turn<'_>,
        picture: &Path,
        mime: &str,
    ) -> Option<(String, String)> {
        let size = std::fs::metadata(picture).ok()?.len() as usize;
        if size.div_ceil(3) * 4 > AS_IT_IS {
            if let Some(copy) = self.copy(turn, picture, LARGE, 85).await {
                return Some(("image/jpeg".into(), B64.encode(copy)));
            }
        }
        Some((mime.into(), B64.encode(std::fs::read(picture).ok()?)))
    }

    /// One of those that Claude Code has, in a file for a while.
    pub fn unpack(&self, base64: &str) -> Option<Unpacked> {
        self.write("picture", base64).ok().map(Unpacked)
    }
}

/// It is there as long as this is.
pub struct Unpacked(PathBuf);

impl std::ops::Deref for Unpacked {
    type Target = Path;
    fn deref(&self) -> &Path {
        &self.0
    }
}

impl Drop for Unpacked {
    fn drop(&mut self) {
        if let Some(folder) = self.0.parent() {
            let _ = std::fs::remove_dir_all(folder);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tool::Job;

    #[test]
    fn names_cannot_escape_or_hide() {
        for (name, is) in [
            ("../../etc/passwd", "passwd"),
            ("C:\\Users\\me\\report final.pdf", "report final.pdf"),
            (".bashrc", "bashrc"),
            ("a\n;b.txt", "a__b.txt"),
            ("..", "file"),
            ("", "file"),
        ] {
            assert_eq!(safe(name), is, "{name:?}");
        }
    }

    #[test]
    fn a_file_is_saved_for_this_person_only() {
        let dir = crate::home::of_a_test("chat-uploads");
        let uploads = Uploads::new(dir.join("uploads"));
        let file = |name: &str, data: &str| Attached {
            name: name.into(),
            mime: "text/plain".into(),
            data: data.into(),
        };
        let one = uploads.save(&file("a.txt", "aGVsbG8=")).unwrap();
        let two = uploads.save(&file("a.txt", "aGVsbG8")).unwrap_or_default();
        assert_eq!(std::fs::read_to_string(&one).unwrap(), "hello");
        assert_ne!(one, two);
        let mode = |path: &Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!((mode(&one), mode(one.parent().unwrap())), (0o600, 0o700));
        // One that is broken leaves nothing behind.
        let before = std::fs::read_dir(dir.join("uploads")).unwrap().count();
        assert!(uploads.save(&file("a.txt", "aGVsb")).is_none());
        let after = std::fs::read_dir(dir.join("uploads")).unwrap().count();
        assert_eq!(before, after);
        // An old one goes when the next one comes.
        let old = std::fs::File::open(one.parent().unwrap()).unwrap();
        old.set_modified(SystemTime::now() - KEPT * 2).unwrap();
        uploads.save(&file("b.txt", "aGVsbG8=")).unwrap();
        assert!(!one.exists());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn pictures_get_small_copies_on_a_mac() {
        let dir = crate::home::of_a_test("chat-pictures");
        let uploads = Uploads::new(dir.join("uploads"));
        // One red dot.
        let png = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8DwHwAFBQIAX8jx0gAAAABJRU5ErkJggg==";
        let picture = uploads.unpack(png).unwrap();
        let job = Job::default();
        let turn = job.turn().await;
        let small = uploads.small(&turn, &picture).await;
        assert_eq!(
            small.starts_with("data:image/jpeg;base64,"),
            cfg!(target_os = "macos"),
            "{small}"
        );
        let (mime, data) = uploads.large(&turn, &picture, "image/png").await.unwrap();
        assert_eq!((mime.as_str(), data.as_str()), ("image/png", png));
        let path = picture.to_path_buf();
        drop(picture);
        assert!(!path.exists());
        assert_eq!(uploads.small(&turn, &path).await, "");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
