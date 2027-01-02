//! `state.db`: what is open, so that it can be again after the engine ended,
//! however it ended, and the points of the graphs (`history/kept.rs`). No text of a
//! chat or a terminal is in here.
//!
//! Only the engine opens this file, with one connection. Whatever is wrong with
//! it, sessions go on: it is said to the clients (`trouble`), and tried again.

use crate::chat::Named;
use crate::remote::bridge::Hub;
use crate::remote::devices::now;
use rusqlite::{params, Connection, ErrorCode, Transaction};
use serde_json::json;
use std::io;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// The form of the file that this version writes: what each one added to the one
/// before it.
const FORMS: [&str; 4] = [OPEN, crate::history::kept::SCHEMA, NAMES, AGENTS];
const VERSION: i64 = FORMS.len() as i64;

const OPEN: &str = "
CREATE TABLE fact (
  key   TEXT PRIMARY KEY,           -- 'clean': the engine was stopped, it did not crash
  value TEXT NOT NULL
) WITHOUT ROWID;
CREATE TABLE workspace (
  ws       TEXT PRIMARY KEY,        -- as clients call it: 'main', 'win-1'
  root     TEXT NOT NULL,           -- empty: no folder
  position INTEGER NOT NULL
) WITHOUT ROWID;
CREATE TABLE session (
  id        TEXT PRIMARY KEY,
  kind      TEXT NOT NULL,          -- 'terminal' or 'chat'
  claude    TEXT,                   -- the ID of its Claude session
  ws        TEXT NOT NULL,
  cwd       TEXT NOT NULL,
  custom    TEXT,                   -- the name a person gave it
  agent     INTEGER NOT NULL,       -- a terminal that was opened to run the agent
  opened    INTEGER NOT NULL,       -- Unix milliseconds
  position  INTEGER NOT NULL
) WITHOUT ROWID;
";

const NAMES: &str = "
CREATE TABLE name (                 -- what a person called a conversation, open or not
  claude TEXT PRIMARY KEY,          -- the ID of the Claude session
  name   TEXT NOT NULL,
  at     INTEGER NOT NULL           -- Unix milliseconds
) WITHOUT ROWID;
";

/// Chats were only with Claude Code before.
const AGENTS: &str = "
ALTER TABLE session RENAME COLUMN claude TO talk;              -- the ID of its conversation
ALTER TABLE session ADD COLUMN speaks TEXT NOT NULL DEFAULT 'claude'; -- the agent of a chat
ALTER TABLE name RENAME COLUMN claude TO talk;
";

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    Terminal,
    Chat,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Terminal => "terminal",
            Kind::Chat => "chat",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Workspace {
    pub ws: String,
    /// Empty: no folder, for terminals that were opened without one.
    pub root: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Session {
    pub id: String,
    pub kind: Kind,
    /// The ID of its conversation, as the agent of a chat has it.
    pub talk: Option<String>,
    /// The ID of that agent. It says nothing of a terminal.
    pub speaks: String,
    pub ws: String,
    pub cwd: String,
    /// The name a person gave it.
    pub custom: Option<String>,
    /// A terminal that was opened to run the agent.
    pub agent: bool,
    /// Unix milliseconds.
    pub opened: u64,
}

/// What is kept, each in the order that a person has them in.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Kept {
    pub workspaces: Vec<Workspace>,
    pub sessions: Vec<Session>,
}

/// What was there when the engine started.
#[derive(Debug, Default, PartialEq)]
pub struct Found {
    pub kept: Kept,
    pub names: Vec<Named>,
    /// The engine before this one was not stopped, it just ended.
    pub crashed: bool,
}

enum Wrong {
    /// A later version wrote it. It is left as it is.
    Newer,
    /// It is no database, or a damaged one.
    Damaged(String),
    Full,
    Other(String),
}

impl From<rusqlite::Error> for Wrong {
    fn from(e: rusqlite::Error) -> Wrong {
        match e.sqlite_error_code() {
            Some(ErrorCode::DiskFull) => Wrong::Full,
            Some(ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase) => {
                Wrong::Damaged(e.to_string())
            }
            _ => Wrong::Other(e.to_string()),
        }
    }
}

impl From<io::Error> for Wrong {
    fn from(e: io::Error) -> Wrong {
        match e.kind() {
            io::ErrorKind::StorageFull => Wrong::Full,
            _ => Wrong::Other(e.to_string()),
        }
    }
}

pub struct Store {
    path: PathBuf,
    /// `None`: it could not be opened. The next one who needs it tries again.
    db: Mutex<Option<Connection>>,
    hub: Arc<Hub>,
    /// That the disk is full was said.
    full: AtomicBool,
}

impl Store {
    /// Open it, or begin a new one. An error only when this version may not
    /// touch it: with anything else the engine is still of use.
    pub fn open(path: PathBuf, hub: Arc<Hub>) -> Result<(Store, Found), String> {
        let newer = || {
            format!(
                "{} is from a newer version of Playdown: update Playdown on this computer",
                path.display()
            )
        };
        let store = Store {
            path: path.clone(),
            db: Mutex::new(None),
            hub,
            full: AtomicBool::new(false),
        };
        let found = match connect(&path) {
            Ok((db, found)) => {
                *store.db.lock().unwrap() = Some(db);
                found
            }
            Err(Wrong::Newer) => return Err(newer()),
            Err(Wrong::Damaged(why)) => {
                store.put_aside(&why);
                Found::default()
            }
            Err(wrong) => {
                store.said(wrong);
                Found::default()
            }
        };
        Ok((store, found))
    }

    /// It could not be opened before, and now it can: what is in it, which
    /// [`Store::keep`] would write over.
    pub fn found_late(&self) -> Option<Found> {
        let mut db = self.db.lock().unwrap();
        if db.is_some() {
            return None;
        }
        let (opened, found) = connect(&self.path).ok()?;
        *db = Some(opened);
        Some(found)
    }

    /// Have it as it is now. False: it could not be written, so this is still
    /// to be done.
    pub fn keep(&self, now: &Kept) -> bool {
        self.change(|tx| {
            tx.execute("DELETE FROM session", [])?;
            tx.execute("DELETE FROM workspace", [])?;
            let mut add =
                tx.prepare("INSERT INTO workspace (ws, root, position) VALUES (?, ?, ?)")?;
            for (at, w) in now.workspaces.iter().enumerate() {
                add.execute(params![w.ws, w.root, at as i64])?;
            }
            let mut add = tx.prepare(
                "INSERT INTO session
                   (id, kind, talk, speaks, ws, cwd, custom, agent, opened, position)
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
            )?;
            for (at, s) in now.sessions.iter().enumerate() {
                let (kind, opened, at) = (s.kind.name(), s.opened as i64, at as i64);
                add.execute(params![
                    s.id, kind, s.talk, s.speaks, s.ws, s.cwd, s.custom, s.agent, opened, at
                ])?;
            }
            Ok(())
        })
        .is_some()
    }

    /// What has changed in the names of conversations. False: as with `keep`.
    pub fn name(&self, changed: &[Named]) -> bool {
        let made = self.change(|tx| {
            let mut set = tx.prepare("INSERT OR REPLACE INTO name VALUES (?, ?, ?)")?;
            let mut take = tx.prepare("DELETE FROM name WHERE talk = ?")?;
            for one in changed {
                match &one.name {
                    Some(name) => set.execute(params![one.conversation, name, one.at as i64])?,
                    None => take.execute([&one.conversation])?,
                };
            }
            Ok(())
        });
        made.is_some()
    }

    /// The engine is stopped, and that is no crash.
    pub fn close(&self) {
        self.change(|tx| tx.execute("INSERT OR REPLACE INTO fact VALUES ('clean', '1')", []));
        // What is still in `state.db-wal` goes into the file.
        self.db.lock().unwrap().take();
    }

    /// One change, all of it or nothing. `None`: it could not be made, which
    /// was said.
    pub fn change<T>(&self, change: impl Fn(&Transaction) -> rusqlite::Result<T>) -> Option<T> {
        let mut db = self.db.lock().unwrap();
        for again in [true, false] {
            let made = (|| {
                if db.is_none() {
                    *db = Some(connect(&self.path)?.0);
                }
                let tx = db.as_mut().expect("just opened").transaction()?;
                let made = change(&tx)?;
                tx.commit()?;
                Ok(made)
            })();
            match made {
                Ok(made) => {
                    if self.full.swap(false, Ordering::Relaxed) {
                        let over = json!({ "ev": "trouble", "kind": "disk_full", "over": true });
                        self.hub.stand(over);
                    }
                    return Some(made);
                }
                Err(Wrong::Damaged(why)) if again => {
                    db.take();
                    self.put_aside(&why);
                }
                Err(wrong) => {
                    self.said(wrong);
                    return None;
                }
            }
        }
        None
    }

    fn said(&self, wrong: Wrong) {
        let why = match wrong {
            Wrong::Full => {
                if self.full.swap(true, Ordering::Relaxed) {
                    return;
                }
                self.hub
                    .stand(json!({ "ev": "trouble", "kind": "disk_full" }));
                "the disk is full".into()
            }
            Wrong::Newer => "it is from a newer version of Playdown".into(),
            Wrong::Damaged(why) | Wrong::Other(why) => why,
        };
        crate::log::line(&format!("[state] {}: {why}", self.path.display()));
    }

    /// The file is of no use anymore. It stays, under another name.
    fn put_aside(&self, why: &str) {
        let mut aside = beside(&self.path, &format!(".bad-{}", now()));
        let mut n = 1;
        while aside.exists() {
            n += 1;
            aside = beside(&self.path, &format!(".bad-{}-{n}", now()));
        }
        let moved = std::fs::rename(&self.path, &aside);
        // What was not in it yet, and only makes sense with it.
        let _ = std::fs::rename(beside(&self.path, "-wal"), beside(&aside, "-wal"));
        let _ = std::fs::remove_file(beside(&self.path, "-shm"));
        match moved {
            Ok(()) => {
                crate::log::line(&format!(
                    "[state] {} could not be read ({why}); it is now {}",
                    self.path.display(),
                    aside.display()
                ));
                self.hub
                    .stand(json!({ "ev": "trouble", "kind": "data_reset", "path": aside }));
            }
            Err(e) => self.said(Wrong::Other(format!("{why}, and could not be moved: {e}"))),
        }
    }
}

fn beside(path: &Path, more: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(more);
    name.into()
}

/// Open the file, bring it into today's form and take out what is in it. From
/// here on the engine runs: when nothing more is said, it crashed.
fn connect(path: &Path) -> Result<(Connection, Found), Wrong> {
    // SQLite gives its working files the same permissions.
    std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .mode(0o600)
        .open(path)?;
    let mut db = Connection::open(path)?;
    let version: i64 = db.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    if version > VERSION {
        return Err(Wrong::Newer);
    }
    db.execute_batch(
        "PRAGMA journal_mode = WAL;
         PRAGMA synchronous = NORMAL;
         PRAGMA cache_size = -512;
         PRAGMA foreign_keys = ON;
         PRAGMA journal_size_limit = 1048576;",
    )?;
    let sound: String = db.query_row("PRAGMA quick_check(1)", [], |row| row.get(0))?;
    if sound != "ok" {
        return Err(Wrong::Damaged(sound));
    }
    let tx = db.transaction()?;
    for form in &FORMS[version.max(0) as usize..] {
        tx.execute_batch(form)?;
    }
    tx.pragma_update(None, "user_version", VERSION)?;
    let clean = tx.execute("DELETE FROM fact WHERE key = 'clean'", [])? > 0;
    let found = Found {
        kept: kept(&tx)?,
        names: names(&tx)?,
        crashed: version != 0 && !clean,
    };
    tx.commit()?;
    Ok((db, found))
}

fn names(db: &Connection) -> rusqlite::Result<Vec<Named>> {
    let mut rows = db.prepare("SELECT talk, name, at FROM name")?;
    let names = rows.query_map([], |row| {
        Ok(Named {
            conversation: row.get(0)?,
            name: Some(row.get(1)?),
            at: row.get::<_, i64>(2)?.max(0) as u64,
        })
    })?;
    names.collect()
}

fn kept(db: &Connection) -> rusqlite::Result<Kept> {
    let mut rows = db.prepare("SELECT ws, root FROM workspace ORDER BY position")?;
    let workspaces = rows.query_map([], |row| {
        Ok(Workspace {
            ws: row.get(0)?,
            root: row.get(1)?,
        })
    })?;
    let workspaces = workspaces.collect::<rusqlite::Result<_>>()?;
    let mut rows = db.prepare(
        "SELECT id, kind, talk, speaks, ws, cwd, custom, agent, opened
         FROM session ORDER BY position",
    )?;
    let sessions = rows.query_map([], |row| {
        Ok(Session {
            id: row.get(0)?,
            kind: match row.get_ref(1)?.as_str()? {
                "chat" => Kind::Chat,
                _ => Kind::Terminal,
            },
            talk: row.get(2)?,
            speaks: row.get(3)?,
            ws: row.get(4)?,
            cwd: row.get(5)?,
            custom: row.get(6)?,
            agent: row.get(7)?,
            opened: row.get::<_, i64>(8)?.max(0) as u64,
        })
    })?;
    Ok(Kept {
        workspaces,
        sessions: sessions.collect::<rusqlite::Result<_>>()?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::For;
    use std::os::unix::fs::PermissionsExt;

    struct Place(PathBuf);

    impl Place {
        fn new(name: &str) -> Place {
            let dir = std::env::temp_dir().join(format!("pde-state-{}-{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir(&dir).unwrap();
            Place(dir)
        }
        fn file(&self) -> PathBuf {
            self.0.join("state.db")
        }
        fn open(&self) -> (Store, Found) {
            let (hub, _) = crate::remote::bridge::of_the_engine(crate::chat::Chats::none());
            Store::open(self.file(), hub).unwrap()
        }
        /// Without the working files of SQLite, which stay there on a Mac.
        fn names(&self) -> Vec<String> {
            let files = std::fs::read_dir(&self.0).unwrap();
            let names = files.map(|file| file.unwrap().file_name().into_string().unwrap());
            names
                .filter(|name| !name.ends_with("-wal") && !name.ends_with("-shm"))
                .collect()
        }
    }

    impl Drop for Place {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn sessions(count: usize) -> Kept {
        let session = |n| Session {
            id: format!("s{n}"),
            kind: if n % 2 == 0 {
                Kind::Terminal
            } else {
                Kind::Chat
            },
            talk: (n % 2 == 1).then(|| format!("talk-{n}")),
            speaks: if n % 4 == 1 { "opencode" } else { "claude" }.into(),
            ws: "main".into(),
            cwd: "/a/b \u{e9}'\"".into(),
            custom: (n % 3 == 0).then(|| "Build; DROP TABLE session".into()),
            agent: n % 4 == 0,
            opened: 1_767_000_000_000 + n as u64,
        };
        Kept {
            workspaces: vec![
                Workspace {
                    ws: "win-2".into(),
                    root: "/a".into(),
                },
                Workspace {
                    ws: "main".into(),
                    root: String::new(),
                },
            ],
            sessions: (0..count).rev().map(session).collect(),
        }
    }

    fn troubles(store: &Store) -> Vec<serde_json::Value> {
        let lines = store.hub.stands(For::Full);
        lines
            .iter()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect()
    }

    #[test]
    fn what_was_open_is_there_again_and_how_the_engine_ended() {
        let place = Place::new("again");
        let (store, found) = place.open();
        assert_eq!(found, Found::default(), "the first time");
        assert!(store.keep(&sessions(9)));
        assert!(store.keep(&sessions(7)));
        let named = |id: &str, name: Option<&str>| Named {
            conversation: id.into(),
            name: name.map(str::to_string),
            at: 7,
        };
        assert!(store.name(&[named("a", Some("one")), named("b", Some("two"))]));
        assert!(store.name(&[named("a", None), named("b", Some("it's")), named("c", None)]));
        drop(store); // it crashed
        let mode = std::fs::metadata(place.file())
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);

        let (store, found) = place.open();
        assert_eq!(found.kept, sessions(7));
        assert_eq!(found.names, [named("b", Some("it's"))]);
        assert!(found.crashed);
        store.close();
        assert_eq!(place.names(), ["state.db"]);

        // All of it is in the one file by now.
        let _ = std::fs::remove_file(beside(&place.file(), "-wal"));
        let (store, found) = place.open();
        assert_eq!((found.kept, found.crashed), (sessions(7), false));
        assert_eq!(troubles(&store), [json!(null); 0]);
    }

    #[test]
    fn a_file_of_an_earlier_version_is_brought_up_to_date() {
        let place = Place::new("earlier");
        let db = Connection::open(place.file()).unwrap();
        db.execute_batch(OPEN).unwrap();
        db.execute_batch(
            "PRAGMA user_version = 1;
             INSERT INTO workspace VALUES ('main', '/a', 0);
             INSERT INTO session VALUES ('c1', 'chat', 'talk-1', 'main', '/a', NULL, 0, 7, 0);",
        )
        .unwrap();
        drop(db);
        for _ in 0..2 {
            let (store, found) = place.open();
            assert_eq!(found.kept.workspaces.len(), 1);
            let [chat] = &found.kept.sessions[..] else {
                panic!("{:?}", found.kept.sessions);
            };
            assert_eq!(chat.talk.as_deref(), Some("talk-1"));
            assert_eq!((chat.speaks.as_str(), chat.opened), ("claude", 7));
            let points = |tx: &Transaction| {
                tx.query_row("SELECT COUNT(*) FROM sample", [], |row| {
                    row.get::<_, i64>(0)
                })
            };
            assert_eq!(store.change(points), Some(0));
        }
    }

    #[test]
    fn a_damaged_file_is_put_aside_and_said() {
        for (name, text) in [
            ("text", b"not a database, just a long enough text".repeat(9)),
            ("half", {
                let place = Place::new("whole");
                let (store, _) = place.open();
                store.keep(&sessions(400));
                store.close();
                let whole = std::fs::read(place.file()).unwrap();
                whole[..whole.len() / 2].to_vec()
            }),
        ] {
            let place = Place::new(name);
            std::fs::write(place.file(), &text).unwrap();
            let (store, found) = place.open();
            assert_eq!(found, Found::default());
            let aside = PathBuf::from(troubles(&store)[0]["path"].as_str().unwrap());
            assert_eq!(troubles(&store)[0]["kind"], "data_reset");
            assert_eq!(std::fs::read(&aside).unwrap(), text);
            assert!(store.keep(&sessions(3)));
            store.close();
            assert_eq!(place.open().1.kept, sessions(3));
        }
    }

    #[test]
    fn a_file_that_is_damaged_while_it_is_open_loses_nothing_that_is_open() {
        let place = Place::new("under");
        let (store, _) = place.open();
        assert!(store.keep(&sessions(400)));
        // Everything into the file itself, then half of it away.
        let checkpoint = "PRAGMA wal_checkpoint(TRUNCATE); PRAGMA shrink_memory";
        let db = store.db.lock().unwrap();
        db.as_ref().unwrap().execute_batch(checkpoint).unwrap();
        drop(db);
        let whole = std::fs::read(place.file()).unwrap();
        let broken: Vec<u8> = whole.iter().map(|b| b ^ 0x5a).collect();
        std::fs::write(place.file(), broken).unwrap();
        store.db.lock().unwrap().take();
        assert!(store.keep(&sessions(5)));
        assert_eq!(troubles(&store)[0]["kind"], "data_reset");
        store.close();
        assert_eq!(place.open().1.kept, sessions(5));
    }

    #[test]
    fn a_file_of_a_later_version_is_not_touched() {
        let place = Place::new("later");
        place.open().0.close();
        let db = Connection::open(place.file()).unwrap();
        db.execute_batch("PRAGMA user_version = 99").unwrap();
        drop(db);
        let before = std::fs::read(place.file()).unwrap();
        let (hub, _) = crate::remote::bridge::of_the_engine(crate::chat::Chats::none());
        let why = Store::open(place.file(), hub).err().unwrap();
        assert!(why.contains("newer version"), "{why}");
        assert_eq!(std::fs::read(place.file()).unwrap(), before);
        assert_eq!(place.names(), ["state.db"]);
    }

    #[test]
    fn a_full_disk_is_said_and_so_is_that_there_is_room_again() {
        let place = Place::new("full");
        let (store, _) = place.open();
        assert!(store.keep(&sessions(3)));
        let pages = |most: u32| {
            let db = store.db.lock().unwrap();
            let limit = format!("PRAGMA max_page_count = {most}");
            db.as_ref().unwrap().execute_batch(&limit).unwrap();
        };
        pages(1); // as many as it has
        assert!(!store.keep(&sessions(4000)));
        assert!(!store.keep(&sessions(4000)));
        assert_eq!(
            troubles(&store),
            [json!({ "ev": "trouble", "kind": "disk_full" })]
        );
        // What was there before still is.
        let db = store.db.lock().unwrap();
        assert_eq!(kept(db.as_ref().unwrap()).unwrap(), sessions(3));
        drop(db);
        pages(100_000);
        assert!(store.keep(&sessions(4000)));
        assert_eq!(troubles(&store), [json!(null); 0]);
    }

    #[test]
    fn what_could_not_be_opened_is_found_later() {
        let place = Place::new("away");
        let (store, _) = place.open();
        store.keep(&sessions(3));
        drop(store);
        let gone = place.0.with_extension("gone");
        std::fs::rename(&place.0, &gone).unwrap();
        let (store, found) = place.open();
        assert_eq!(found, Found::default());
        assert!(store.found_late().is_none());
        assert!(!store.keep(&sessions(1)));
        std::fs::rename(&gone, &place.0).unwrap();
        let found = store.found_late().unwrap();
        assert_eq!((found.kept, found.crashed), (sessions(3), true));
        assert!(store.found_late().is_none(), "once");
        assert!(store.keep(&sessions(1)));
    }
}
