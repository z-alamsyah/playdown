//! The texts that files had before a change, so that the person can have them back.
//!
//! Each change has a folder, named after the moment: the files as they were, and
//! what says where they belong. Not next to the files themselves: in a project that
//! would show up as a change.

use super::ops::{self, text, Op};
use super::{tilde, Layout};
use crate::chat::skills::entries;
use serde_json::{json, Value};
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

const KEPT: usize = 50;
const ABOUT: &str = "about.json";
const GONE: &str = "That backup is not there any more.";

pub(super) fn folder(l: &Layout) -> PathBuf {
    l.playdown.join("backups/agentcfg")
}

/// By the time in milliseconds, which is also what it is known by.
fn is_id(name: &str) -> bool {
    name.len() == 13 && name.bytes().all(|b| b.is_ascii_digit())
}

/// The newest last.
fn all(l: &Layout) -> Vec<(String, PathBuf)> {
    let name = |path: &PathBuf| Some(path.file_name()?.to_str()?.to_string());
    let all = entries(&folder(l)).into_iter();
    all.filter_map(|path| Some((name(&path).filter(|name| is_id(name))?, path)))
        .collect()
}

/// Keep what is in these files now. With each of them: what will happen to it, in
/// words.
pub(super) fn keep(l: &Layout, changes: &[(PathBuf, &str)]) -> Result<(), String> {
    if changes.is_empty() {
        return Ok(());
    }
    let folder = folder(l);
    ops::private_dir(&folder)?;
    let mut at = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis());
    let to = loop {
        let to = folder.join(format!("{at:013}"));
        match fs::create_dir(&to) {
            Ok(()) => break to,
            // Two in the same instant.
            Err(e) if e.kind() == ErrorKind::AlreadyExists => at += 1,
            Err(e) => return Err(text(e)),
        }
    };
    if let Err(why) = fill(&to, changes) {
        let _ = fs::remove_dir_all(&to);
        return Err(why);
    }
    let all = all(l);
    for (_, old) in &all[..all.len().saturating_sub(KEPT)] {
        let _ = fs::remove_dir_all(old);
    }
    Ok(())
}

fn fill(to: &Path, changes: &[(PathBuf, &str)]) -> Result<(), String> {
    let mut files = Vec::new();
    for (i, (path, _)) in changes.iter().enumerate() {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let copy = format!("{i}-{name}");
        let there = path.exists();
        if there {
            fs::copy(path, to.join(&copy)).map_err(text)?;
        }
        let path = path.to_str().ok_or("its name is not plain text")?;
        files.push(json!({ "path": path, "copy": there.then_some(copy) }));
    }
    let what: Vec<&str> = changes.iter().map(|(_, what)| *what).collect();
    let about = json!({ "what": what.join("; "), "files": files });
    fs::write(to.join(ABOUT), about.to_string()).map_err(text)
}

fn about(folder: &Path) -> Option<Value> {
    serde_json::from_slice(&fs::read(folder.join(ABOUT)).ok()?).ok()
}

/// The newest first.
pub(super) fn list(l: &Layout) -> Value {
    let one = |(id, folder): (String, PathBuf)| {
        let about = about(&folder)?;
        let files = about["files"].as_array()?.iter();
        let files: Vec<&Value> = files.map(|file| &file["path"]).collect();
        let when: u64 = id.parse().ok()?;
        Some(json!({ "id": id, "when": when, "what": about["what"], "files": files }))
    };
    all(l).into_iter().rev().filter_map(one).collect()
}

/// What it takes to have the files as they were. One that was not there goes to the
/// Trash.
pub(super) fn steps(l: &Layout, id: &str) -> Result<Vec<Op>, String> {
    let from = Some(id).filter(|id| is_id(id));
    let from = from.map(|id| folder(l).join(id)).ok_or(GONE)?;
    let about = about(&from).ok_or(GONE)?;
    let mut steps = Vec::new();
    for file in about["files"].as_array().ok_or(GONE)? {
        let path = PathBuf::from(file["path"].as_str().ok_or(GONE)?);
        let Some(copy) = file["copy"].as_str() else {
            if path.symlink_metadata().is_ok() {
                steps.push(Op::Trash { path });
            }
            continue;
        };
        let was = fs::read_to_string(from.join(copy)).map_err(|_| GONE)?;
        if fs::read(&path).is_ok_and(|now| now == was.as_bytes()) {
            continue;
        }
        // Of a project that was deleted, say: that is not made anew.
        let above = path.parent().unwrap_or(Path::new("/"));
        if !above.is_dir() {
            return Err(format!("{} is not there any more.", tilde(l, above)));
        }
        let what = format!("{}: as it was before", tilde(l, &path));
        steps.push(Op::Write {
            path,
            text: was,
            what,
        });
    }
    match steps.is_empty() {
        true => Err("Those files are as they were then.".into()),
        false => Ok(steps),
    }
}

/// The files that these steps are about, for a message.
pub(super) fn named(l: &Layout, steps: &[Op]) -> String {
    let path = |step: &Op| match step {
        Op::Write { path, .. } | Op::Trash { path } => Some(tilde(l, path)),
        _ => None,
    };
    let all: Vec<String> = steps.iter().filter_map(path).collect();
    all.join(", ")
}

#[cfg(test)]
mod tests {
    use super::super::ops::testutil::FakeTrash;
    use super::super::ops::{run, Env};
    use super::super::show;
    use super::super::testutil::{put, Tmp};
    use super::*;

    fn write(path: &Path, text: &str) -> Op {
        Op::Write {
            path: path.into(),
            text: text.into(),
            what: format!("{}: to {text}", path.file_name().unwrap().to_string_lossy()),
        }
    }

    #[test]
    fn a_change_can_be_taken_back_and_that_too() {
        let tmp = Tmp::new("bk");
        let (l, home) = (tmp.global(), tmp.home());
        let trash = FakeTrash::new(tmp.0.join("trash"));
        let env = Env {
            trash: &|path| trash.take(path),
            copy_moves: false,
        };
        let (old, new) = (home.join("one/A.md"), home.join("two/B.md"));
        put(&old, "first");
        run(&l, &[write(&old, "second"), write(&new, "made")], &env).unwrap();
        let known = list(&l);
        assert_eq!(known.as_array().unwrap().len(), 1);
        assert_eq!(known[0]["what"], "A.md: to second; B.md: to made");
        assert_eq!(known[0]["files"], json!([show(&old), show(&new)]));
        let id = known[0]["id"].as_str().unwrap();
        assert_eq!(known[0]["when"].to_string(), id);

        let back = steps(&l, id).unwrap();
        assert_eq!(named(&l, &back), "~/one/A.md, ~/two/B.md");
        run(&l, &back, &env).unwrap();
        assert_eq!(fs::read_to_string(&old).unwrap(), "first");
        assert!(!new.exists() && trash.names() == ["B.md"]);
        assert!(steps(&l, id).unwrap_err().contains("as they were"));

        // What it had until then is the newest one now.
        let known = list(&l);
        assert_eq!(known.as_array().unwrap().len(), 2);
        assert_eq!(known[0]["what"], "~/one/A.md: as it was before");
        let back = steps(&l, known[0]["id"].as_str().unwrap()).unwrap();
        run(&l, &back, &env).unwrap();
        assert_eq!(fs::read_to_string(&old).unwrap(), "second");

        fs::remove_dir_all(home.join("one")).unwrap();
        let gone = steps(&l, id).unwrap_err();
        assert_eq!(gone, "~/one is not there any more.");
        for id in ["", "../../x", "1", "1234567890123", "../1234567890"] {
            assert_eq!(steps(&l, id).err().unwrap(), GONE, "{id}");
        }
    }

    #[test]
    fn only_the_newest_are_kept() {
        let tmp = Tmp::new("bk-many");
        let l = tmp.global();
        let file = tmp.home().join("AGENTS.md");
        put(&file, "v0");
        // Of Playdown before 2.0: a file, and not known here.
        put(&folder(&l).join("1766000000000-AGENTS.md"), "old");
        for n in 1..=KEPT + 5 {
            let env = Env {
                trash: &|_| panic!("the Trash was used"),
                copy_moves: false,
            };
            run(&l, &[write(&file, &format!("v{n}"))], &env).unwrap();
        }
        let kept = all(&l);
        assert_eq!(kept.len(), KEPT);
        let text = |at: usize| fs::read_to_string(kept[at].1.join("0-AGENTS.md")).unwrap();
        assert_eq!(
            (text(0), text(KEPT - 1)),
            ("v5".into(), format!("v{}", KEPT + 4))
        );
        assert!(folder(&l).join("1766000000000-AGENTS.md").is_file());
    }
}
