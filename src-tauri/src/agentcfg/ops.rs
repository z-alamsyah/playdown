//! Changing things. A change is first worked out as a short list of steps,
//! with nothing touched (`Draft`), shown to the user as a `Plan`, and only
//! then carried out (`run`). Carrying out works the plan out again: if the
//! files changed in between, the token differs and nothing is done.
//!
//! Real folders and files go to the Trash, never to `remove_dir_all`. Links
//! are removed as links and never sent to the Trash.

use super::{tilde, Layout, Mask, AGENTS};
use serde::Serialize;
use std::fmt::Write;
use std::path::{Path, PathBuf};

/// The apply command answers this when the files changed since the plan.
pub(crate) const CHANGED: &str = "changed-on-disk";
const MAX_DEPTH: u32 = 12;

#[derive(Debug)]
pub(crate) enum Op {
    Link { at: PathBuf, to: PathBuf },
    Unlink { at: PathBuf },
    Move { from: PathBuf, to: PathBuf },
    Copy { from: PathBuf, to: PathBuf },
    Trash { path: PathBuf },
}

impl Op {
    fn text(&self, l: &Layout) -> String {
        let p = |path: &Path| tilde(l, path);
        match self {
            Op::Link { at, to } => format!("Add a link at {} to {}", p(at), p(to)),
            Op::Unlink { at } => format!("Remove the link {}", p(at)),
            Op::Move { from, to } => format!("Move {} to {}", p(from), p(to)),
            Op::Copy { from, to } => format!("Copy {} to {}", p(from), p(to)),
            Op::Trash { path } => format!("Move {} to the Trash", p(path)),
        }
    }
}

/// A change that was worked out and not made.
#[derive(Default)]
pub(crate) struct Draft {
    pub ops: Vec<Op>,
    /// Who reads the item now, and who will.
    pub before: Mask,
    pub after: Mask,
    /// The agent whose cell was clicked, if the change came from a cell.
    pub clicked: Option<usize>,
    pub warnings: Vec<String>,
    /// Why this cannot be done at all. Then there are no steps.
    pub blocked: Option<String>,
    /// What the plan was worked out from: see `stamp`.
    pub stamp: String,
}

impl Draft {
    pub(crate) fn blocked(why: String) -> Self {
        Draft {
            blocked: Some(why),
            ..Draft::default()
        }
    }

    /// Changes with the steps and with anything they were worked out from.
    pub(crate) fn token(&self) -> String {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        self.stamp.hash(&mut h);
        format!("{:?}", self.ops).hash(&mut h);
        format!("{:016x}", h.finish())
    }
}

/// What the tab shows before anything happens.
#[derive(Serialize)]
pub struct Plan {
    steps: Vec<String>,
    /// Names of the agents that read the item afterwards, and of those that
    /// stop reading it.
    after: Vec<&'static str>,
    lost: Vec<&'static str>,
    warnings: Vec<String>,
    blocked: Option<String>,
    /// Something goes to the Trash.
    destructive: bool,
    /// One link added or removed, and only the clicked agent is affected:
    /// done without asking.
    simple: bool,
    token: String,
}

impl Plan {
    pub(crate) fn of(l: &Layout, d: &Draft) -> Plan {
        let names = |mask: Mask| -> Vec<&'static str> {
            AGENTS
                .iter()
                .enumerate()
                .filter(|(a, _)| mask & super::bit(*a) != 0)
                .map(|(_, a)| a.name)
                .collect()
        };
        let only_clicked = d
            .clicked
            .is_some_and(|a| d.before ^ d.after == super::bit(a));
        Plan {
            steps: d.ops.iter().map(|op| op.text(l)).collect(),
            after: names(d.after),
            lost: names(d.before & !d.after),
            warnings: d.warnings.clone(),
            blocked: d.blocked.clone(),
            destructive: d.ops.iter().any(|op| matches!(op, Op::Trash { .. })),
            simple: only_clicked
                && d.warnings.is_empty()
                && matches!(d.ops[..], [Op::Link { .. }] | [Op::Unlink { .. }]),
            token: d.token(),
        }
    }
}

/// One line about what is at `path` right now: its kind, size, time of the
/// last change and, for a link, where it points. A plan collects these for
/// everything it read; a different line later means the plan is stale.
pub(crate) fn stamp(out: &mut String, path: &Path) {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        let _ = writeln!(out, "{}|none", path.display());
        return;
    };
    let kind = if meta.file_type().is_symlink() {
        'l'
    } else if meta.is_dir() {
        'd'
    } else {
        'f'
    };
    let changed = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_nanos());
    let to = std::fs::read_link(path).unwrap_or_default();
    let _ = writeln!(
        out,
        "{}|{kind}|{}|{changed}|{}",
        path.display(),
        meta.len(),
        to.display()
    );
}

// ---- carrying out ----------------------------------------------------------

/// How steps reach outside this module. Tests swap the Trash for a folder.
pub(crate) struct Env<'a> {
    /// Moves a real file or folder to the Trash.
    pub trash: &'a dyn Fn(&Path) -> Result<(), String>,
    /// Tests: treat every move as one between two disks.
    pub copy_moves: bool,
}

pub(crate) fn system_trash(path: &Path) -> Result<(), String> {
    trash::delete(path).map_err(|e| e.to_string())
}

/// Carry the steps out in order. A step that fails stops the rest; the error
/// says how far it got, and the tab reads the files again either way.
pub(crate) fn run(l: &Layout, ops: &[Op], env: &Env) -> Result<(), String> {
    for (i, op) in ops.iter().enumerate() {
        step(l, op, env).map_err(|e| {
            let done = match i {
                0 => "Nothing was changed.".to_string(),
                _ => format!("{i} of {} steps were already done.", ops.len()),
            };
            format!("{} failed: {e}. {done}", op.text(l))
        })?;
    }
    Ok(())
}

fn step(l: &Layout, op: &Op, env: &Env) -> Result<(), String> {
    match op {
        Op::Link { at, to } => link(l, at, to),
        Op::Unlink { at } => {
            if !is_link(at) {
                return Err("it is not a link any more".into());
            }
            std::fs::remove_file(at).map_err(text)
        }
        Op::Move { from, to } => move_dir(from, to, env),
        Op::Copy { from, to } => copy_into(from, to, &|_| false, None),
        Op::Trash { path } => {
            // The Trash is for real folders. What a link points to is not
            // ours to throw away.
            if is_link(path) {
                return Err("it became a link".into());
            }
            (env.trash)(path)
        }
    }
}

fn text(e: std::io::Error) -> String {
    e.to_string()
}

fn is_link(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink())
}

fn exists(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok()
}

#[cfg(unix)]
fn symlink(target: &Path, at: &Path) -> std::io::Result<()> {
    std::os::unix::fs::symlink(target, at)
}

#[cfg(not(unix))]
fn symlink(_target: &Path, _at: &Path) -> std::io::Result<()> {
    Err(std::io::Error::other("links are not supported here"))
}

/// Make `at` a link to the folder `to`. The target is written relative when
/// both ends are inside the home folder (or the project), so the pair still
/// works after the folder above them is moved or synced to another computer.
/// The real location of `at` counts: its folder may itself be a link.
pub(crate) fn link(l: &Layout, at: &Path, to: &Path) -> Result<(), String> {
    let parent = at.parent().ok_or("it has no folder above it")?;
    std::fs::create_dir_all(parent).map_err(text)?;
    if exists(at) {
        return Err("something is already there".into());
    }
    let parent = parent.canonicalize().map_err(text)?;
    let to = to.canonicalize().map_err(text)?;
    let base = l.root.as_deref().unwrap_or(&l.home).canonicalize();
    let target = match base {
        Ok(b) if parent.starts_with(&b) && to.starts_with(&b) => relative(&parent, &to),
        _ => to.clone(),
    };
    symlink(&target, at).map_err(text)?;
    if at.canonicalize().ok().as_deref() != Some(&to) {
        let _ = std::fs::remove_file(at);
        return Err("the new link did not lead to the folder".into());
    }
    Ok(())
}

/// The way from folder `from` to `to`, both absolute and real.
fn relative(from: &Path, to: &Path) -> PathBuf {
    let a: Vec<_> = from.components().collect();
    let b: Vec<_> = to.components().collect();
    let same = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let mut out = PathBuf::new();
    for _ in same..a.len() {
        out.push("..");
    }
    for part in &b[same..] {
        out.push(part);
    }
    out
}

fn move_dir(from: &Path, to: &Path, env: &Env) -> Result<(), String> {
    // `symlink_metadata`: a link to a folder is not a folder to move.
    if !std::fs::symlink_metadata(from).is_ok_and(|m| m.is_dir()) {
        return Err("it is not a folder any more".into());
    }
    if exists(to) {
        return Err("something is already there".into());
    }
    if let Some(parent) = to.parent() {
        std::fs::create_dir_all(parent).map_err(text)?;
    }
    if !env.copy_moves {
        match std::fs::rename(from, to) {
            Ok(()) => return Ok(()),
            Err(e) if e.kind() != std::io::ErrorKind::CrossesDevices => return Err(text(e)),
            Err(_) => {}
        }
    }
    // Another disk: copy, and only then let go of the original.
    copy_into(from, to, &|_| false, None)?;
    (env.trash)(from)
}

/// Copy the folder `from` to `to` so that `to` is complete or not there at
/// all: the copy is built under another name next to it and then renamed.
/// `skip` leaves out files by their path inside the folder. With `replace`,
/// a folder already at `to` goes to the Trash once the copy is complete.
pub(crate) fn copy_into(
    from: &Path,
    to: &Path,
    skip: &dyn Fn(&str) -> bool,
    replace: Option<&Env>,
) -> Result<(), String> {
    if replace.is_none() && exists(to) {
        return Err("something is already there".into());
    }
    stage(from, to, skip)?.commit(replace)
}

/// A complete copy that waits next to its place, under another name. It is
/// removed again unless `commit` puts it there.
pub(crate) struct Staged {
    part: PathBuf,
    to: PathBuf,
    placed: bool,
}

/// The first half of `copy_into`, for a caller that wants to look at the
/// copy before it takes its place.
pub(crate) fn stage(from: &Path, to: &Path, skip: &dyn Fn(&str) -> bool) -> Result<Staged, String> {
    let (Some(parent), Some(name)) = (to.parent(), to.file_name()) else {
        return Err("it has no folder above it".into());
    };
    std::fs::create_dir_all(parent).map_err(text)?;
    // A dot name: the scans skip it if it is ever left behind.
    let part = parent.join(format!(".{}.pd-part", name.to_string_lossy()));
    let _ = std::fs::remove_dir_all(&part);
    let staged = Staged {
        part,
        to: to.to_path_buf(),
        placed: false,
    };
    copy_tree(from, &staged.part, "", skip, MAX_DEPTH)?;
    Ok(staged)
}

impl Staged {
    pub(crate) fn path(&self) -> &Path {
        &self.part
    }

    /// Put the copy at its place. With `replace`, what is there makes way
    /// first: a folder goes to the Trash, a link is removed.
    pub(crate) fn commit(mut self, replace: Option<&Env>) -> Result<(), String> {
        if exists(&self.to) {
            match replace {
                None => return Err("something is already there".into()),
                Some(_) if is_link(&self.to) => std::fs::remove_file(&self.to).map_err(text)?,
                Some(env) => (env.trash)(&self.to)?,
            }
        }
        std::fs::rename(&self.part, &self.to).map_err(text)?;
        self.placed = true;
        Ok(())
    }
}

impl Drop for Staged {
    fn drop(&mut self) {
        if !self.placed {
            let _ = std::fs::remove_dir_all(&self.part);
        }
    }
}

fn copy_tree(
    from: &Path,
    to: &Path,
    rel: &str,
    skip: &dyn Fn(&str) -> bool,
    depth: u32,
) -> Result<(), String> {
    std::fs::create_dir(to).map_err(text)?;
    for entry in std::fs::read_dir(from).map_err(text)? {
        let entry = entry.map_err(text)?;
        let name = entry.file_name();
        let rel = match rel {
            "" => name.to_string_lossy().into_owned(),
            _ => format!("{rel}/{}", name.to_string_lossy()),
        };
        if skip(&rel) {
            continue;
        }
        let (src, dest) = (entry.path(), to.join(&name));
        let meta = std::fs::symlink_metadata(&src).map_err(text)?;
        if meta.file_type().is_symlink() {
            symlink(&std::fs::read_link(&src).map_err(text)?, &dest).map_err(text)?;
        } else if meta.is_dir() {
            if depth == 0 {
                return Err("its folders are nested too deep".into());
            }
            copy_tree(&src, &dest, &rel, skip, depth - 1)?;
        } else if meta.is_file() {
            // Keeps the permission bits, so a script stays runnable.
            std::fs::copy(&src, &dest).map_err(text)?;
        }
    }
    Ok(())
}

#[cfg(all(test, unix))]
pub(crate) mod testutil {
    use super::*;
    use std::cell::RefCell;

    /// A Trash that is a folder, with a list of what was sent to it.
    pub(crate) struct FakeTrash {
        dir: PathBuf,
        pub sent: RefCell<Vec<PathBuf>>,
    }

    impl FakeTrash {
        pub(crate) fn new(dir: PathBuf) -> Self {
            std::fs::create_dir_all(&dir).unwrap();
            FakeTrash {
                dir,
                sent: RefCell::new(Vec::new()),
            }
        }

        pub(crate) fn take(&self, path: &Path) -> Result<(), String> {
            assert!(!is_link(path), "a link was sent to the Trash: {path:?}");
            let n = self.sent.borrow().len();
            std::fs::rename(path, self.dir.join(n.to_string())).map_err(|e| e.to_string())?;
            self.sent.borrow_mut().push(path.to_path_buf());
            Ok(())
        }

        pub(crate) fn names(&self) -> Vec<String> {
            self.sent
                .borrow()
                .iter()
                .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
                .collect()
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::super::testutil::{put, Tmp};
    use super::testutil::FakeTrash;
    use super::*;

    #[test]
    fn a_link_is_relative_inside_the_home_folder() {
        let tmp = Tmp::new("op-link");
        let home = tmp.home();
        let l = tmp.global();
        put(&home.join(".agents/skills/x/SKILL.md"), "x");
        let at = home.join(".claude/skills/x");
        link(&l, &at, &home.join(".agents/skills/x")).unwrap();
        assert_eq!(
            std::fs::read_link(&at).unwrap(),
            Path::new("../../.agents/skills/x")
        );
        assert!(at.join("SKILL.md").is_file());
        // Nothing is replaced.
        assert!(link(&l, &at, &home.join(".agents/skills/x")).is_err());

        // A target outside the home folder gets its full path.
        put(&tmp.0.join("elsewhere/y/SKILL.md"), "y");
        let at = home.join(".claude/skills/y");
        link(&l, &at, &tmp.0.join("elsewhere/y")).unwrap();
        assert_eq!(std::fs::read_link(&at).unwrap(), tmp.0.join("elsewhere/y"));
    }

    #[test]
    fn a_link_counts_from_where_its_folder_really_is() {
        let tmp = Tmp::new("op-link2");
        let home = tmp.home();
        // `~/.claude` is itself a link, as with a dotfiles repository.
        std::fs::create_dir_all(home.join("dotfiles/claude/skills")).unwrap();
        super::super::testutil::link(Path::new("dotfiles/claude"), &home.join(".claude"));
        put(&home.join(".agents/skills/x/SKILL.md"), "x");
        let at = home.join(".claude/skills/x");
        link(&tmp.global(), &at, &home.join(".agents/skills/x")).unwrap();
        assert_eq!(
            std::fs::read_link(&at).unwrap(),
            Path::new("../../../.agents/skills/x")
        );
        assert!(at.join("SKILL.md").is_file());
    }

    #[test]
    fn steps_run_in_order_and_say_where_they_stopped() {
        let tmp = Tmp::new("op-run");
        let home = tmp.home();
        let l = tmp.global();
        let trash = FakeTrash::new(tmp.0.join("trash"));
        let env = Env {
            trash: &|p| trash.take(p),
            copy_moves: false,
        };
        put(&home.join("a/x/SKILL.md"), "x");
        put(&home.join("a/x/run.sh"), "echo");
        let ops = [
            Op::Move {
                from: home.join("a/x"),
                to: home.join("b/x"),
            },
            Op::Link {
                at: home.join("a/x"),
                to: home.join("b/x"),
            },
            Op::Copy {
                from: home.join("b/x"),
                to: home.join("c/x"),
            },
            Op::Unlink {
                at: home.join("a/x"),
            },
            Op::Trash {
                path: home.join("b/x"),
            },
        ];
        run(&l, &ops, &env).unwrap();
        assert!(!exists(&home.join("a/x")) && !exists(&home.join("b/x")));
        assert!(home.join("c/x/run.sh").is_file());
        assert_eq!(trash.names(), ["x"]);
        // No half-made copy is left next to the result.
        assert_eq!(std::fs::read_dir(home.join("c")).unwrap().count(), 1);

        // A step that cannot be done stops the rest.
        let ops = [
            Op::Copy {
                from: home.join("c/x"),
                to: home.join("d/x"),
            },
            Op::Unlink {
                at: home.join("c/x"),
            },
            Op::Trash {
                path: home.join("d/x"),
            },
        ];
        let err = run(&l, &ops, &env).unwrap_err();
        assert!(err.contains("it is not a link any more"), "{err}");
        assert!(err.contains("1 of 3 steps were already done"), "{err}");
        assert!(home.join("d/x/SKILL.md").is_file());
    }

    #[test]
    fn a_link_is_never_sent_to_the_trash_or_moved_as_a_folder() {
        let tmp = Tmp::new("op-safe");
        let home = tmp.home();
        let l = tmp.global();
        let env = Env {
            trash: &|_| panic!("the Trash was used"),
            copy_moves: false,
        };
        put(&home.join("real/x/SKILL.md"), "x");
        super::super::testutil::link(&home.join("real/x"), &home.join("links/x"));
        let trash = Op::Trash {
            path: home.join("links/x"),
        };
        assert!(run(&l, &[trash], &env).is_err());
        let mv = Op::Move {
            from: home.join("links/x"),
            to: home.join("moved/x"),
        };
        assert!(run(&l, &[mv], &env).is_err());
        assert!(home.join("real/x/SKILL.md").is_file() && is_link(&home.join("links/x")));
    }

    #[test]
    fn a_move_to_another_disk_copies_first() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = Tmp::new("op-disk");
        let home = tmp.home();
        let trash = FakeTrash::new(tmp.0.join("trash"));
        let env = Env {
            trash: &|p| trash.take(p),
            copy_moves: true,
        };
        put(&home.join("a/x/SKILL.md"), "x");
        put(&home.join("a/x/scripts/run.sh"), "echo");
        let script = home.join("a/x/scripts/run.sh");
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        super::super::testutil::link(Path::new("SKILL.md"), &home.join("a/x/README.md"));

        let mv = Op::Move {
            from: home.join("a/x"),
            to: home.join("b/x"),
        };
        run(&tmp.global(), &[mv], &env).unwrap();
        assert!(!exists(&home.join("a/x")));
        assert_eq!(trash.names(), ["x"]);
        let mode = std::fs::metadata(home.join("b/x/scripts/run.sh"))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o111, 0o111, "the script lost its run bit");
        // A link inside the folder is copied as the link it is.
        assert_eq!(
            std::fs::read_link(home.join("b/x/README.md")).unwrap(),
            Path::new("SKILL.md")
        );
    }

    #[test]
    fn the_token_follows_the_steps_and_the_files() {
        let tmp = Tmp::new("op-token");
        let file = tmp.home().join("f.txt");
        let draft = |file: &Path, to: &str| {
            let mut d = Draft::default();
            stamp(&mut d.stamp, file);
            d.ops.push(Op::Unlink { at: to.into() });
            d
        };
        let missing = draft(&file, "a").token();
        put(&file, "one");
        let there = draft(&file, "a").token();
        assert_ne!(missing, there);
        assert_eq!(there, draft(&file, "a").token());
        assert_ne!(there, draft(&file, "b").token());
        put(&file, "longer");
        assert_ne!(there, draft(&file, "a").token());
    }

    #[test]
    fn a_plan_is_simple_only_for_one_link_that_touches_one_agent() {
        let l = Tmp::new("op-plan").global();
        let link = || Op::Link {
            at: "/h/a".into(),
            to: "/h/b".into(),
        };
        let mut d = Draft {
            ops: vec![link()],
            before: super::super::CODEX,
            after: super::super::CODEX | super::super::CLAUDE,
            clicked: Some(0),
            ..Draft::default()
        };
        let p = Plan::of(&l, &d);
        assert!(p.simple && !p.destructive);
        assert_eq!(p.after, ["Claude Code", "Codex"]);
        assert!(p.lost.is_empty());

        // A second agent gains it too: ask first.
        d.after |= super::super::OPENCODE;
        assert!(!Plan::of(&l, &d).simple);
        d.after = super::super::CODEX | super::super::CLAUDE;
        d.warnings.push("careful".into());
        assert!(!Plan::of(&l, &d).simple);
        d.warnings.clear();
        d.ops = vec![Op::Trash {
            path: "/h/a".into(),
        }];
        d.after = 0;
        let p = Plan::of(&l, &d);
        assert!(p.destructive && !p.simple);
        assert_eq!(p.lost, ["Codex"]);
    }
}
