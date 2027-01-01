//! Clients that want to know when something in a folder changes.

use super::{NO_FOLDER, NO_FULL_PATH};
use crate::remote::bridge::Hub;
use notify::event::{CreateKind, EventKindMask, ModifyKind};
use notify::{Config, ErrorKind, Event, EventKind};
use notify::{PathOp, RecommendedWatcher, RecursiveMode, Watcher};
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, Once, Weak};
use std::time::Duration;
use tokio::sync::Notify;
use tokio::task::AbortHandle;

/// The most folders of one client, and the most clients.
const FOLDERS: usize = 8;
const CLIENTS: usize = 16;
/// Changes this close together are told together.
const TOGETHER: Duration = Duration::from_millis(250);
/// The most paths that are kept until then, and that are told.
const KEPT: usize = 512;
const TOLD: usize = 200;
/// Linux watches folder by folder, and has only so many for all programs.
const EACH_BY_ITSELF: bool = cfg!(target_os = "linux");
const EACH: usize = 20_000;

/// Which client watches what, the oldest first.
#[derive(Default)]
struct Watched(BTreeMap<u64, Vec<(String, Arc<Source>)>>);

/// One folder, for all clients that watch it.
struct Source {
    real: PathBuf,
    task: AbortHandle,
}

impl Drop for Source {
    fn drop(&mut self) {
        self.task.abort();
    }
}

pub struct Watches {
    hub: Arc<Hub>,
    watched: Arc<Mutex<Watched>>,
}

/// A path as clients get it back: without a slash at its end.
fn plain(path: &str) -> &str {
    match path.trim_end_matches('/') {
        "" => "/",
        path => path,
    }
}

impl Watched {
    fn may(&self, client: u64, folder: &str, keep: bool) -> Result<(), String> {
        let full = match self.0.get(&client) {
            None => self.0.len() >= CLIENTS,
            Some(own) => {
                keep && own.len() >= FOLDERS && !own.iter().any(|(path, _)| path == folder)
            }
        };
        if full {
            return Err("too many watched folders".into());
        }
        Ok(())
    }

    fn folders(&self, client: u64) -> Vec<String> {
        let own = self.0.get(&client).into_iter().flatten();
        own.map(|(path, _)| path.clone()).collect()
    }

    fn source(&self, real: &Path) -> Option<Arc<Source>> {
        let mut all = self.0.values().flatten().map(|(_, source)| source);
        all.find(|source| source.real == real).cloned()
    }
}

impl Watches {
    pub fn new(hub: Arc<Hub>) -> Watches {
        Watches {
            hub,
            watched: Arc::default(),
        }
    }

    /// `keep`: as well as the others of this client, not instead of them.
    pub async fn add(&self, client: u64, path: &str, keep: bool) -> Result<Vec<String>, String> {
        if !Path::new(path).is_absolute() {
            return Err(NO_FULL_PATH.into());
        }
        let folder = plain(path).to_string();
        self.watched.lock().unwrap().may(client, &folder, keep)?;
        let (asked, hub) = (folder.clone(), self.hub.clone());
        let watched = self.watched.clone();
        let source = tokio::task::spawn_blocking(move || {
            let real = fs::canonicalize(asked).map_err(|_| NO_FOLDER)?;
            let there = watched.lock().unwrap().source(&real);
            match there {
                Some(source) => Ok(source),
                None => start(real, hub, Arc::downgrade(&watched)).map(Arc::new),
            }
        });
        let source = source.await.map_err(|e| e.to_string())??;
        let mut watched = self.watched.lock().unwrap();
        watched.may(client, &folder, keep)?;
        let own = watched.0.entry(client).or_default();
        if !keep {
            own.clear();
        }
        match own.iter_mut().find(|(path, _)| *path == folder) {
            Some(there) => there.1 = source,
            None => own.push((folder, source)),
        }
        // It may have left in the meantime, and nobody says so again.
        if !self.hub.is_there(client) {
            watched.0.remove(&client);
        }
        Ok(watched.folders(client))
    }

    /// `None`: all of them.
    pub fn remove(&self, client: u64, path: Option<&str>) -> Vec<String> {
        let mut watched = self.watched.lock().unwrap();
        if let Some(own) = watched.0.get_mut(&client) {
            own.retain(|(folder, _)| path.is_some_and(|path| plain(path) != folder));
            if own.is_empty() {
                watched.0.remove(&client);
            }
        }
        watched.folders(client)
    }
}

/// What has changed below a folder and was not told yet.
#[derive(Default)]
struct Changes {
    paths: BTreeSet<PathBuf>,
    /// Folders that came or went, which Linux does not follow by itself.
    folders: Vec<PathBuf>,
}

impl Changes {
    fn take(&mut self, root: &Path, event: Event) {
        let known = matches!(
            event.kind,
            EventKind::Create(_) | EventKind::Modify(_) | EventKind::Remove(_)
        );
        if event.need_rescan() {
            // Some went by unseen: anything may have changed.
            self.paths.insert(PathBuf::new());
        } else if !known {
            return;
        }
        let folder = matches!(
            event.kind,
            EventKind::Create(CreateKind::Folder) | EventKind::Modify(ModifyKind::Name(_))
        );
        for path in event.paths {
            let Ok(below) = path.strip_prefix(root) else {
                continue;
            };
            if is_told(below) && self.paths.len() < KEPT {
                self.paths.insert(below.into());
            }
            if folder && EACH_BY_ITSELF && is_watched(below) && self.folders.len() < EACH {
                self.folders.push(path);
            }
        }
    }
}

/// Not what changes all the time and nobody looks at: packages, what is built,
/// and what git keeps, except for which commit is checked out.
fn is_told(below: &Path) -> bool {
    let text = format!("/{}", below.display());
    if text.contains("/node_modules/") || text.contains("/target/") || text.ends_with("/.git") {
        return false;
    }
    match text.split_once("/.git/") {
        Some((_, inside)) => matches!(inside, "HEAD" | "index") || inside.starts_with("refs/"),
        None => true,
    }
}

/// Whether something is told of what is in this folder.
fn is_watched(below: &Path) -> bool {
    is_told(&below.join("x")) || below.ends_with(".git")
}

fn start(real: PathBuf, hub: Arc<Hub>, watched: Weak<Mutex<Watched>>) -> Result<Source, String> {
    let changes = Arc::new((Mutex::<Changes>::default(), Notify::new()));
    let (heard, root) = (changes.clone(), real.clone());
    let config = Config::default().with_event_kinds(EventKindMask::CORE);
    let hear = move |event: notify::Result<Event>| {
        let Ok(event) = event else { return };
        let mut changes = heard.0.lock().unwrap();
        changes.take(&root, event);
        if !changes.paths.is_empty() || !changes.folders.is_empty() {
            heard.1.notify_one();
        }
    };
    let text = |e: notify::Error| e.to_string();
    let mut watcher = RecommendedWatcher::new(hear, config).map_err(text)?;
    if EACH_BY_ITSELF {
        let only_it = RecursiveMode::NonRecursive;
        watcher.watch(&real, only_it).map_err(text)?;
        follow(&mut watcher, &real, vec![real.clone()], |_| {});
    } else {
        let all = RecursiveMode::Recursive;
        watcher.watch(&real, all).map_err(text)?;
    }
    let root = real.clone();
    let task = tokio::spawn(async move {
        loop {
            changes.1.notified().await;
            tokio::time::sleep(TOGETHER).await;
            let mut now = std::mem::take(&mut *changes.0.lock().unwrap());
            if !now.folders.is_empty() {
                let root = root.clone();
                let looked = tokio::task::spawn_blocking(move || {
                    let folders = std::mem::take(&mut now.folders);
                    // What came into a folder before it was watched was not seen.
                    follow(&mut watcher, &root, folders, |found| {
                        if now.paths.len() < KEPT && is_told(found) {
                            now.paths.insert(found.into());
                        }
                    });
                    (watcher, now)
                });
                match looked.await {
                    Ok(back) => (watcher, now) = back,
                    Err(_) => return,
                }
            }
            let Some(watched) = watched.upgrade() else {
                return;
            };
            if !now.paths.is_empty() {
                tell(&hub, &watched.lock().unwrap(), &root, &now.paths);
            }
        }
    });
    Ok(Source {
        real,
        task: task.abort_handle(),
    })
}

/// To each client under the name that it knows the folder by.
fn tell(hub: &Hub, watched: &Watched, real: &Path, paths: &BTreeSet<PathBuf>) {
    for (client, own) in &watched.0 {
        for (folder, _) in own.iter().filter(|(_, source)| source.real == real) {
            let path = |below: &PathBuf| match below.as_os_str().is_empty() {
                true => folder.clone(),
                false => Path::new(folder).join(below).display().to_string(),
            };
            let paths: Vec<String> = paths.iter().take(TOLD).map(path).collect();
            let line = json!({ "ev": "fs_change", "cid": client, "root": folder, "paths": paths });
            hub.answer(*client, line.to_string());
        }
    }
}

/// These came, went or have another name: watch what is there now, and all the
/// folders in it, and not under the name it had. Says what is in them.
fn follow(
    watcher: &mut RecommendedWatcher,
    root: &Path,
    folders: Vec<PathBuf>,
    mut found: impl FnMut(&Path),
) {
    let known = watcher.watched_paths().unwrap_or_default();
    let known: BTreeSet<PathBuf> = known.into_iter().map(|watched| watched.path).collect();
    let mut room = EACH.saturating_sub(known.len());
    let (mut before, mut now) = (Vec::new(), Vec::new());
    for folder in folders {
        let own = known.range(folder.clone()..);
        let own = own.take_while(|path| path.starts_with(&folder) && *path != root);
        before.extend(own.cloned().map(PathOp::unwatch));
        if folder.symlink_metadata().is_ok_and(|m| m.is_dir()) {
            let all = below(root, &folder, room, &mut found);
            room -= all.len();
            now.extend(all.into_iter().map(PathOp::watch_non_recursive));
        }
    }
    before.extend(now);
    while !before.is_empty() {
        let Err(e) = watcher.update_paths(before) else {
            return;
        };
        // The system has no more of them. The upper folders came first.
        if matches!(e.source.kind, ErrorKind::MaxFilesWatch) {
            static ONCE: Once = Once::new();
            ONCE.call_once(|| {
                crate::log::line(
                    "[files] some folders are not watched: see fs.inotify.max_user_watches",
                );
            });
            return;
        }
        // Gone in the meantime.
        before = e.remaining;
    }
}

/// The folders to watch, `from` with them, the upper ones first.
fn below(root: &Path, from: &Path, most: usize, mut found: impl FnMut(&Path)) -> Vec<PathBuf> {
    let mut folders = Vec::new();
    let mut next = VecDeque::from([from.to_path_buf()]);
    while let Some(folder) = next.pop_front() {
        if folders.len() == most {
            break;
        }
        for entry in fs::read_dir(&folder).into_iter().flatten().flatten() {
            let path = entry.path();
            let below = path.strip_prefix(root).unwrap_or(&path);
            found(below);
            // Not what a link leads to: that is somewhere else.
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) && is_watched(below) {
                next.push_back(path);
            }
        }
        folders.push(folder);
    }
    folders
}

#[cfg(test)]
mod tests {
    use super::super::tests::Place;
    use super::*;

    #[test]
    fn what_nobody_looks_at_is_not_told() {
        for told in [
            "",
            "a.txt",
            "src/target",
            "node_modules",
            "targets/x",
            ".git/HEAD",
            ".git/index",
            "sub/.git/refs/heads/x",
            ".github/x",
        ] {
            assert!(is_told(Path::new(told)), "{told}");
        }
        for not in [
            "node_modules/a",
            "a/node_modules/b/c",
            "target/debug/x",
            ".git",
            ".git/objects/ab/c",
            ".git/index.lock",
            "sub/.git/logs/HEAD",
        ] {
            assert!(!is_told(Path::new(not)), "{not}");
        }
    }

    #[test]
    fn the_folders_that_are_watched_one_by_one() {
        let place = Place::new("below");
        for file in [
            "a/b/c/1",
            "node_modules/p/2",
            ".git/refs/heads/main",
            ".git/objects/ab/3",
            "target/4",
            "a/target/debug/5",
        ] {
            place.with(file, "");
        }
        std::os::unix::fs::symlink(&place.0, place.0.join("a/round")).unwrap();
        let mut found = 0;
        let mut all = below(&place.0, &place.0, 100, |_| found += 1);
        assert_eq!(all[0], place.0);
        all.sort();
        let there = [
            "",
            ".git",
            ".git/refs",
            ".git/refs/heads",
            "a",
            "a/b",
            "a/b/c",
        ];
        assert_eq!(all, there.map(|path| place.0.join(path)));
        assert_eq!(found, 13);
        assert_eq!(below(&place.0, &place.0.join("a"), 2, |_| {}).len(), 2);
    }

    #[test]
    fn a_client_has_only_so_many() {
        let runtime = tokio::runtime::Builder::new_current_thread().build();
        let runtime = runtime.unwrap();
        let source = |name: &str| {
            let task = runtime.spawn(std::future::pending::<()>());
            let real = PathBuf::from(name);
            let task = task.abort_handle();
            (name.to_string(), Arc::new(Source { real, task }))
        };
        let mut watched = Watched::default();
        let names: Vec<String> = (0..FOLDERS).map(|n| format!("/{n}")).collect();
        let own = names.iter().map(|name| source(name)).collect();
        watched.0.insert(1, own);
        let full = Err("too many watched folders".to_string());
        assert_eq!(watched.may(1, "/new", true), full);
        assert_eq!(watched.may(1, "/3", true), Ok(()), "again");
        assert_eq!(watched.may(1, "/new", false), Ok(()), "instead");
        for client in 2..=CLIENTS as u64 {
            assert_eq!(watched.may(client, "/new", true), Ok(()));
            watched.0.insert(client, Vec::new());
        }
        assert_eq!(watched.may(99, "/new", true), full);
        assert_eq!(watched.folders(1), names);
    }
}
