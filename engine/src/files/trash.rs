//! Deleting something so that the person can have it back: into the trash of the
//! computer, where its file manager shows it.

use std::path::Path;

pub fn take(path: &Path, person: &Path) -> Result<(), String> {
    // A link itself, not what it leads to.
    path.symlink_metadata().map_err(|e| e.to_string())?;
    let path = std::path::absolute(path).map_err(|e| e.to_string())?;
    #[cfg(target_os = "macos")]
    let done = {
        // The system knows whose trash it is.
        let _ = person;
        mac::take(&path)
    };
    #[cfg(not(target_os = "macos"))]
    let done = linux::take(&path, &linux::home_trash(person));
    done
}

/// The folders that file managers on Linux agreed on (freedesktop.org, "Trash
/// specification" 1.0).
#[cfg(any(test, not(target_os = "macos")))]
mod linux {
    use std::fs::{self, DirBuilder, File};
    use std::io::{ErrorKind, Write};
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::{DirBuilderExt, MetadataExt};
    use std::path::{Path, PathBuf};

    #[cfg(not(target_os = "macos"))]
    pub fn home_trash(person: &Path) -> PathBuf {
        let data = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from);
        let data = data.filter(|data| data.is_absolute());
        data.unwrap_or_else(|| person.join(".local/share"))
            .join("Trash")
    }

    pub fn take(path: &Path, home: &Path) -> Result<(), String> {
        let text = |e: std::io::Error| e.to_string();
        let name = path.file_name().ok_or("this cannot be deleted")?;
        make(home).map_err(text)?;
        let disk = path.symlink_metadata().map_err(text)?.dev();
        let (trash, shown) = if home.metadata().map_err(text)?.dev() == disk {
            (home.to_path_buf(), path)
        } else {
            // Something is only moved on its own disk, which has a trash as well.
            let on = |at: &&Path| at.metadata().is_ok_and(|m| m.dev() == disk);
            let top = path.ancestors().skip(1).take_while(on).last();
            let top = top.ok_or("this cannot be deleted")?;
            (
                of_disk(top).map_err(text)?,
                path.strip_prefix(top).unwrap_or(path),
            )
        };
        let note = format!(
            "[Trash Info]\nPath={}\nDeletionDate={}\n",
            escaped(shown),
            now()
        );
        for n in 1.. {
            let mut name = name.to_os_string();
            if n > 1 {
                name.push(format!(".{n}"));
            }
            let kept = trash.join("files").join(&name);
            let mut info = name;
            info.push(".trashinfo");
            let info = trash.join("info").join(info);
            // The note is what takes the name.
            let mut file = match File::options().write(true).create_new(true).open(&info) {
                Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
                file => file.map_err(text)?,
            };
            if kept.symlink_metadata().is_ok() {
                let _ = fs::remove_file(&info);
                continue;
            }
            let moved = file
                .write_all(note.as_bytes())
                .and_then(|()| fs::rename(path, &kept));
            return moved.map_err(|e| {
                let _ = fs::remove_file(&info);
                e.to_string()
            });
        }
        unreachable!()
    }

    fn make(trash: &Path) -> std::io::Result<()> {
        for part in ["files", "info"] {
            DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(trash.join(part))?;
        }
        Ok(())
    }

    /// The trash of another disk: in the folder that everybody shares there, or in
    /// one for this person alone.
    fn of_disk(top: &Path) -> std::io::Result<PathBuf> {
        // SAFETY: a plain question.
        let me = unsafe { libc::getuid() };
        let shared = top.join(".Trash");
        let good = shared
            .symlink_metadata()
            .is_ok_and(|m| m.is_dir() && m.mode() & 0o1000 != 0);
        if good {
            let own = shared.join(me.to_string());
            if make(&own).is_ok() {
                return Ok(own);
            }
        }
        let own = top.join(format!(".Trash-{me}"));
        make(&own)?;
        let meta = own.symlink_metadata()?;
        if !meta.is_dir() || meta.uid() != me {
            return Err(ErrorKind::PermissionDenied.into());
        }
        Ok(own)
    }

    /// As in a link.
    fn escaped(path: &Path) -> String {
        let plain = |b: u8| b.is_ascii_alphanumeric() || b"/-_.~".contains(&b);
        let one = |b: &u8| match *b {
            b if plain(b) => char::from(b).to_string(),
            b => format!("%{b:02X}"),
        };
        path.as_os_str().as_bytes().iter().map(one).collect()
    }

    /// The time on the clock of the person: `2026-01-31T09:05:00`.
    fn now() -> String {
        // SAFETY: `tm` is plain numbers, and is filled in.
        let t = unsafe {
            let (seconds, mut t) = (libc::time(std::ptr::null_mut()), std::mem::zeroed());
            libc::localtime_r(&seconds, &mut t);
            t
        };
        format!(
            "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}",
            t.tm_year + 1900,
            t.tm_mon + 1,
            t.tm_mday,
            t.tm_hour,
            t.tm_min,
            t.tm_sec
        )
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use crate::files::tests::Place;

        #[test]
        fn what_is_deleted_can_be_found_again() {
            let place = Place::new("trash");
            let trash = place.0.join("data/Trash");
            for n in 1..=2 {
                let path = place.with("a folder/\u{e4} 1.txt", n.to_string());
                take(&path, &trash).unwrap();
                assert!(!path.exists());
            }
            let kept = |name: &str| fs::read_to_string(trash.join(name)).unwrap();
            assert_eq!(kept("files/\u{e4} 1.txt"), "1");
            assert_eq!(kept("files/\u{e4} 1.txt.2"), "2");
            let note = kept("info/\u{e4} 1.txt.trashinfo");
            let lines: Vec<&str> = note.lines().collect();
            let at = format!("Path={}/a%20folder/%C3%A4%201.txt", place.0.display());
            assert_eq!(lines[..2], ["[Trash Info]", &at]);
            let date = lines[2].strip_prefix("DeletionDate=20").unwrap();
            assert!(date.len() == 17 && date.as_bytes()[8] == b'T', "{date}");
            // A whole folder, and a link instead of what it leads to.
            let file = place.with("stays", "");
            std::os::unix::fs::symlink(&file, place.0.join("link")).unwrap();
            take(&place.0.join("link"), &trash).unwrap();
            take(&place.0.join("a folder"), &trash).unwrap();
            assert!(file.exists() && trash.join("files/a folder").is_dir());
            // Not into itself, and then there is no note of it either.
            assert!(take(&place.0.join("data"), &trash).is_err());
            assert!(!trash.join("info/data.trashinfo").exists());
        }
    }
}

/// What Finder does, without asking Finder for it: macOS would have the person
/// allow that first.
#[cfg(target_os = "macos")]
mod mac {
    use std::ffi::{c_char, c_void, CStr, CString};
    use std::os::unix::ffi::OsStrExt;
    use std::path::Path;
    use std::ptr::null_mut;

    type Id = *mut c_void;

    #[link(name = "objc")]
    extern "C" {
        fn objc_getClass(name: *const c_char) -> Id;
        fn sel_registerName(name: *const c_char) -> Id;
        fn objc_msgSend();
        fn objc_autoreleasePoolPush() -> Id;
        fn objc_autoreleasePoolPop(pool: Id);
    }

    /// Everything that is made in between goes with it.
    struct Pool(Id);

    impl Drop for Pool {
        fn drop(&mut self) {
            // SAFETY: the pool of this thread, once.
            unsafe { objc_autoreleasePoolPop(self.0) }
        }
    }

    pub fn take(path: &Path) -> Result<(), String> {
        const FOUNDATION: &CStr = c"/System/Library/Frameworks/Foundation.framework/Foundation";
        let folder = path.is_dir() && !path.is_symlink();
        let path = CString::new(path.as_os_str().as_bytes()).map_err(|e| e.to_string())?;
        // SAFETY: Foundation is there from here on (it is loaded only now because
        // most engines never need it). `objc_msgSend` is called as the methods are
        // declared in its headers, all of which are older than macOS 11, and with
        // `nil` where one of them had no answer, which is allowed.
        unsafe {
            if libc::dlopen(FOUNDATION.as_ptr(), libc::RTLD_LAZY).is_null() {
                return Err("the trash of this computer is not available".into());
            }
            let _pool = Pool(objc_autoreleasePoolPush());
            let send = objc_msgSend as *const ();
            let get: extern "C" fn(Id, Id) -> Id = std::mem::transmute(send);
            let url: extern "C" fn(Id, Id, *const c_char, i8, Id) -> Id = std::mem::transmute(send);
            let trash: extern "C" fn(Id, Id, Id, *mut Id, *mut Id) -> i8 =
                std::mem::transmute(send);
            let sel = |name: &CStr| sel_registerName(name.as_ptr());
            let url = url(
                objc_getClass(c"NSURL".as_ptr()),
                sel(c"fileURLWithFileSystemRepresentation:isDirectory:relativeToURL:"),
                path.as_ptr(),
                folder.into(),
                null_mut(),
            );
            let files = get(
                objc_getClass(c"NSFileManager".as_ptr()),
                sel(c"defaultManager"),
            );
            let mut error = null_mut();
            let what = sel(c"trashItemAtURL:resultingItemURL:error:");
            if !url.is_null() && trash(files, what, url, null_mut(), &mut error) != 0 {
                return Ok(());
            }
            let why = get(get(error, sel(c"localizedDescription")), sel(c"UTF8String"));
            if why.is_null() {
                return Err("this cannot be deleted".into());
            }
            Err(CStr::from_ptr(why.cast()).to_string_lossy().into_owned())
        }
    }

    #[cfg(test)]
    mod tests {
        use crate::files::tests::Place;
        use std::fs;
        use std::process::Command;

        /// On a disk of its own, which has a trash of its own: not among what the
        /// person has deleted. `cargo test -- --ignored`
        #[test]
        #[ignore = "makes a disk"]
        fn what_is_deleted_is_in_the_trash() {
            let place = Place::new("disk");
            let (image, disk) = (place.0.join("x.dmg"), place.0.join("disk"));
            let run = |what: &[&str], at: [&std::path::Path; 2]| {
                let mut run = Command::new("hdiutil");
                let done = run.args(what).args(at).output().unwrap();
                assert!(done.status.success(), "{done:?}");
            };
            let new = [
                "create", "-quiet", "-size", "3m", "-fs", "HFS+", "-volname", "pde",
            ];
            run(&new, [&image, std::path::Path::new("-ov")]);
            let on = ["attach", "-quiet", "-nobrowse", "-noautoopen"];
            run(&[&on[..], &["-mountpoint"]].concat(), [&disk, &image]);
            let here = |path: &str| disk.join(path);
            fs::create_dir_all(here("a folder")).unwrap();
            fs::write(here("a folder/x"), "").unwrap();
            fs::write(here("\u{4f60} 1.txt"), "one").unwrap();
            let taken = ["\u{4f60} 1.txt", "a folder"].map(|name| super::take(&here(name)));
            let again = super::take(&here("a folder"));
            // SAFETY: a plain question.
            let own = here(&format!(".Trashes/{}", unsafe { libc::getuid() }));
            let one = fs::read_to_string(own.join("\u{4f60} 1.txt"));
            let two = own.join("a folder/x").exists();
            let left = here("a folder").exists();
            run(
                &["detach", "-quiet"],
                [&disk, std::path::Path::new("-force")],
            );
            assert_eq!(taken, [Ok(()), Ok(())]);
            assert!(one.is_ok_and(|text| text == "one") && two && !left);
            assert!(again.is_err_and(|why| why.contains("a folder")));
        }
    }
}
