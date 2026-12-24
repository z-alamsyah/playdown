//! What a click on a skill does, as steps (see `ops`).
//!
//! Only two folders are written to: the shared one (read by every agent but
//! Claude Code) and Claude Code's own. So a skill cannot be given to Codex
//! alone, and taking it away from one reader of a folder takes it away from
//! the others: the plan says so before anything happens.
//!
//! Two rules hold for every change:
//! - a click on a cell never removes the last copy (that is Delete's job);
//! - an agent that read the skill before a tidy-up still reads it after.

use super::ops::{stamp, Draft, Op};
use super::skills::{self, Dir};
use super::{bit, tilde, Intent, Layout, Mask, AGENTS};
use std::path::{Component, Path, PathBuf};

/// The shared folder and Claude Code's, by their place in the folder map.
const SHARED: usize = 0;
const CLAUDE_DIR: usize = 1;

pub(super) fn plan(l: &Layout, intent: &Intent) -> Result<Draft, String> {
    match intent {
        Intent::SkillSet { name, agent, on } => {
            let agent = AGENTS
                .iter()
                .position(|a| a.id == agent)
                .ok_or("No such agent.")?;
            let mut s = State::read(l, name)?;
            let blocked = if *on {
                s.set_on(agent)
            } else {
                s.set_off(agent)
            };
            Ok(s.draft(blocked.err(), Some(agent)))
        }
        Intent::SkillKeep { name, keep } => {
            let mut s = State::read(l, name)?;
            let blocked = s.keep(*keep);
            Ok(s.draft(blocked.err(), None))
        }
        Intent::SkillDelete { name } => {
            let mut s = State::read(l, name)?;
            for i in s.order(|_| true) {
                s.remove(i);
            }
            Ok(s.draft(None, None))
        }
        Intent::SkillAdopt { row } => adopt(l, row),
        _ => Err("That is not a change to a skill.".into()),
    }
}

/// A name that may be made into a folder: what the agents accept as an id.
pub(super) fn valid_new_name(name: &str) -> bool {
    let mut chars = name.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphanumeric())
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
        && name.len() <= 64
        && name != "synced"
}

/// One entry called `<name>` in a skills folder.
struct Entry {
    dir: usize,
    path: PathBuf,
    link: bool,
    /// Which real folder it is or leads to. None = a link to nothing.
    folder: Option<usize>,
    variant: Option<usize>,
}

/// The copies of one skill, changed step by step as the plan is made, so
/// every rule looks at the layout the steps so far would leave.
struct State<'a> {
    l: &'a Layout,
    name: &'a str,
    dirs: Vec<Dir>,
    entries: Vec<Entry>,
    /// Where each real folder is. None = sent to the Trash by this plan.
    folders: Vec<Option<PathBuf>>,
    ops: Vec<Op>,
    /// Paths this plan empties: free to use again.
    freed: Vec<PathBuf>,
    before: Mask,
    stamp: String,
}

impl<'a> State<'a> {
    fn read(l: &'a Layout, name: &'a str) -> Result<Self, String> {
        // The name becomes part of a path: one plain folder name, nothing else.
        let plain = matches!(
            Path::new(name).components().collect::<Vec<_>>()[..],
            [Component::Normal(_)]
        );
        if !plain || name.starts_with('.') || name == "synced" {
            return Err("That is not the name of a skill.".into());
        }
        let dirs = skills::dirs(l);
        let copies = skills::copies(&dirs, name);
        if copies.is_empty() {
            return Err(format!("{name} is not there any more."));
        }
        let (variant, _, _) = skills::variants(&copies, &dirs);

        let mut stamp_text = String::new();
        for dir in &dirs {
            stamp(&mut stamp_text, &dir.path.join(name));
        }
        let mut reals: Vec<PathBuf> = Vec::new();
        let mut folders = Vec::new();
        let mut entries = Vec::new();
        for (c, v) in copies.into_iter().zip(variant) {
            let folder = c.real.map(|real| {
                reals.iter().position(|r| *r == real).unwrap_or_else(|| {
                    stamp_folder(&mut stamp_text, &real);
                    reals.push(real.clone());
                    folders.push(Some(real));
                    reals.len() - 1
                })
            });
            // A folder that sits in a skills folder is named by that path,
            // not by its real one: that is the path the user knows.
            if let (false, Some(f)) = (c.link, folder) {
                folders[f] = Some(c.path.clone());
            }
            entries.push(Entry {
                dir: c.dir,
                path: c.path,
                link: c.link,
                folder,
                variant: v,
            });
        }
        let mut state = State {
            l,
            name,
            dirs,
            entries,
            folders,
            ops: Vec::new(),
            freed: Vec::new(),
            before: 0,
            stamp: stamp_text,
        };
        state.before = state.readers();
        Ok(state)
    }

    fn draft(self, blocked: Option<String>, clicked: Option<usize>) -> Draft {
        if let Some(why) = blocked {
            return Draft::blocked(why);
        }
        Draft {
            after: self.readers(),
            before: self.before,
            ops: self.ops,
            clicked,
            warnings: Vec::new(),
            blocked: None,
            stamp: self.stamp,
            ..Draft::default()
        }
    }

    fn alive(&self, e: &Entry) -> bool {
        e.folder.is_some_and(|f| self.folders[f].is_some())
    }

    fn readers(&self) -> Mask {
        self.entries
            .iter()
            .filter(|e| self.alive(e))
            .fold(0, |m, e| m | self.dirs[e.dir].readers)
    }

    /// The entries that match, links before folders: a link is taken away
    /// before the folder it points to.
    fn order(&self, pick: impl Fn(&Entry) -> bool) -> Vec<PathBuf> {
        let mut picked: Vec<&Entry> = self.entries.iter().filter(|e| pick(e)).collect();
        picked.sort_by_key(|e| !e.link);
        picked.iter().map(|e| e.path.clone()).collect()
    }

    fn at(&self, path: &Path) -> usize {
        self.entries
            .iter()
            .position(|e| e.path == path)
            .expect("an entry of this plan")
    }

    /// Take one entry away: a link is removed, a folder goes to the Trash.
    fn remove(&mut self, path: PathBuf) {
        let e = self.entries.remove(self.at(&path));
        if e.link {
            self.ops.push(Op::Unlink { at: path.clone() });
        } else if let Some(f) = e.folder.filter(|f| self.folders[*f].is_some()) {
            // Not twice: one folder can show up in two skills folders when
            // one of those is itself a link to the other.
            self.folders[f] = None;
            self.ops.push(Op::Trash { path: path.clone() });
        }
        self.freed.push(path);
    }

    /// Fails when something that is not this skill sits at `<dir>/<name>`. A
    /// link to nothing there is cleared away.
    fn make_room(&mut self, dir: usize) -> Result<PathBuf, String> {
        let at = self.dirs[dir].path.join(self.name);
        if let Some(e) = self.entries.iter().find(|e| e.path == at) {
            if !e.link || self.alive(e) {
                return Err(format!("{} is already there.", tilde(self.l, &at)));
            }
            self.remove(at.clone());
        } else if std::fs::symlink_metadata(&at).is_ok() && !self.freed.contains(&at) {
            return Err(format!(
                "{} is in the way, and it is not a skill. Move it away first.",
                tilde(self.l, &at)
            ));
        }
        Ok(at)
    }

    fn link(&mut self, dir: usize, folder: usize) -> Result<(), String> {
        let at = self.make_room(dir)?;
        let to = self.folders[folder].clone().expect("a folder that stays");
        self.ops.push(Op::Link { at: at.clone(), to });
        self.entries.push(Entry {
            dir,
            path: at,
            link: true,
            folder: Some(folder),
            variant: None,
        });
        Ok(())
    }

    /// Move the folder entry at `path` to `<dir>/<name>`, and point the
    /// links that led to it at the new place.
    fn move_to(&mut self, path: &Path, dir: usize) -> Result<(), String> {
        let to = self.make_room(dir)?;
        let i = self.at(path);
        let folder = self.entries[i].folder.expect("a folder entry");
        self.ops.push(Op::Move {
            from: path.to_path_buf(),
            to: to.clone(),
        });
        self.freed.push(path.to_path_buf());
        self.entries[i].dir = dir;
        self.entries[i].path = to.clone();
        self.folders[folder] = Some(to.clone());
        for e in &self.entries {
            if e.link && e.folder == Some(folder) {
                self.ops.push(Op::Unlink { at: e.path.clone() });
                self.ops.push(Op::Link {
                    at: e.path.clone(),
                    to: to.clone(),
                });
            }
        }
        Ok(())
    }

    /// The folder to build on: the shared folder's, else Claude Code's, else
    /// the first one found.
    fn home_folder(&self, pick: impl Fn(&Entry) -> bool) -> Option<usize> {
        let mut alive: Vec<&Entry> = self
            .entries
            .iter()
            .filter(|e| self.alive(e) && pick(e))
            .collect();
        alive.sort_by_key(|e| e.dir);
        alive.first().and_then(|e| e.folder)
    }

    /// Make `folder` readable through the shared folder: move it there when
    /// it sits in another skills folder, link to it when it lives elsewhere.
    fn share(&mut self, folder: usize) -> Result<(), String> {
        let sits = self
            .entries
            .iter()
            .find(|e| !e.link && e.folder == Some(folder))
            .map(|e| e.path.clone());
        match sits {
            Some(path) => self.move_to(&path, SHARED),
            None => self.link(SHARED, folder),
        }
    }

    /// Give the skill back to whoever read it at the start and lost it to
    /// the steps so far.
    fn restore(&mut self, folder: usize) -> Result<(), String> {
        if self.before & !self.readers() & self.dirs[SHARED].readers != 0 {
            self.share(folder)?;
        }
        if self.before & !self.readers() != 0 {
            self.link(CLAUDE_DIR, folder)?;
        }
        Ok(())
    }

    fn set_on(&mut self, agent: usize) -> Result<(), String> {
        if self.before & bit(agent) != 0 {
            return Ok(());
        }
        if self
            .entries
            .iter()
            .any(|e| e.variant.is_some_and(|v| v > 0))
        {
            return Err(format!(
                "The copies of {} do not have the same content. Open its row and choose which one to keep first.",
                self.name
            ));
        }
        let Some(folder) = self.home_folder(|_| true) else {
            return Err(format!(
                "Only links to nothing are left of {}. Delete it, then install it again.",
                self.name
            ));
        };
        if self.dirs[SHARED].readers & bit(agent) != 0 {
            self.share(folder)?;
            self.restore(folder)
        } else {
            self.link(CLAUDE_DIR, folder)
        }
    }

    fn set_off(&mut self, agent: usize) -> Result<(), String> {
        if self.before & bit(agent) == 0 {
            return Ok(());
        }
        let reads = |e: &Entry| self.dirs[e.dir].readers & bit(agent) != 0;
        let in_claude_dir = self.entries.iter().any(|e| e.dir == CLAUDE_DIR);
        for path in self.order(reads) {
            let i = self.at(&path);
            let (link, folder) = (self.entries[i].link, self.entries[i].folder);
            // A folder that a link elsewhere still needs is moved to that
            // link's place, not thrown away.
            let mut needed: Vec<(usize, PathBuf)> = self
                .entries
                .iter()
                .filter(|e| e.link && !link && e.folder == folder && e.path != path)
                .map(|e| (e.dir, e.path.clone()))
                .collect();
            needed.sort_by_key(|(dir, _)| *dir != CLAUDE_DIR);
            match needed.first() {
                Some((dir, at)) => {
                    self.remove(at.clone());
                    self.move_to(&path, *dir)?;
                }
                None => self.remove(path),
            }
        }
        if self.readers() != 0 {
            return Ok(());
        }
        let agent = &AGENTS[agent];
        let mut why = format!(
            "{} reads every folder that holds {}, so taking it away from {} would leave no agent with it. To remove the skill for all agents, use Delete in its row.",
            agent.name, self.name, agent.name
        );
        if agent.id == "opencode" && in_claude_dir {
            why.push_str(" OpenCode reads Claude Code's skills as well, unless it runs with OPENCODE_DISABLE_CLAUDE_CODE=1.");
        }
        Err(why)
    }

    /// Version `keep` wins: the other copies go, and everyone who read any
    /// version reads the kept one.
    fn keep(&mut self, keep: usize) -> Result<(), String> {
        if !self.entries.iter().any(|e| e.variant == Some(keep)) {
            return Err("That copy is not there any more.".into());
        }
        for path in self.order(|e| e.variant.is_some_and(|v| v != keep)) {
            self.remove(path);
        }
        let folder = self
            .home_folder(|e| e.variant == Some(keep))
            .ok_or("That copy is not there any more.")?;
        self.restore(folder)
    }
}

/// The parts of a real skill folder that a plan depends on.
fn stamp_folder(out: &mut String, real: &Path) {
    stamp(out, real);
    stamp(out, &real.join("SKILL.md"));
    for (file, size) in skills::listing(real).unwrap_or_default() {
        out.push_str(&format!("{file}|{size}\n"));
    }
}

/// Copy a skill that Claude Code manages (from the account or a plugin) to
/// the shared folder, for the other agents.
fn adopt(l: &Layout, row: &str) -> Result<Draft, String> {
    let rows = skills::claude_owned(l);
    let found = rows
        .iter()
        .find(|r| r.id == row)
        .ok_or("That skill is not there any more.")?;
    let name = &found.name;
    if !valid_new_name(name) {
        return Err(format!("{name} cannot be used as a folder name here."));
    }
    let from = PathBuf::from(&found.places[0].path);
    let dirs = skills::dirs(l);
    let to = dirs[SHARED].path.join(name);
    let mut text = String::new();
    stamp(&mut text, &to);
    stamp_folder(&mut text, &from);
    if std::fs::symlink_metadata(&to).is_ok() {
        return Ok(Draft::blocked(format!(
            "{} is already there. Delete or rename it first.",
            tilde(l, &to)
        )));
    }
    let origin = match found.source.as_ref().map(|s| s.kind) {
        Some("plugin") => "the plugin",
        _ => "your claude.ai account",
    };
    Ok(Draft {
        ops: vec![Op::Copy { from, to }],
        before: super::CLAUDE,
        after: super::CLAUDE | dirs[SHARED].readers,
        clicked: None,
        warnings: vec![format!(
            "The copy is on its own from now on: it does not follow updates from {origin}."
        )],
        blocked: None,
        stamp: text,
        ..Draft::default()
    })
}

#[cfg(all(test, unix))]
mod tests {
    use super::super::ops::testutil::FakeTrash;
    use super::super::ops::{self, Plan};
    use super::super::testutil::*;
    use super::super::{scan, Row, Scan};
    use super::*;

    const SKILL: &str = "---\nname: x\ndescription: Does a thing\n---\nBody\n";
    const ALL: [&str; 5] = ["on"; 5];

    fn set(name: &str, agent: &str, on: bool) -> Intent {
        Intent::SkillSet {
            name: name.into(),
            agent: agent.into(),
            on,
        }
    }

    /// Plan and carry out, as the two commands do. Gives the plan back.
    fn go(l: &Layout, trash: &FakeTrash, intent: &Intent) -> Plan {
        let draft = plan(l, intent).unwrap();
        let shown = Plan::of(l, &draft);
        assert!(draft.blocked.is_none(), "{:?}", draft.blocked);
        let env = ops::Env {
            trash: &|p| trash.take(p),
            copy_moves: false,
        };
        // The files did not change: the second look gives the same token.
        assert_eq!(plan(l, intent).unwrap().token(), draft.token());
        ops::run(l, &draft.ops, &env).unwrap();
        shown
    }

    fn row(l: &Layout, name: &str) -> Vec<&'static str> {
        let s: Scan = scan(l, None, &|_| false);
        let rows: &[Row] = &s.skills;
        states(find(rows, name))
    }

    fn json(p: &Plan) -> serde_json::Value {
        serde_json::to_value(p).unwrap()
    }

    fn is_link(p: &Path) -> bool {
        std::fs::symlink_metadata(p)
            .unwrap()
            .file_type()
            .is_symlink()
    }

    /// The layout the `skills` CLI makes: the folder in the shared place and
    /// a link for Claude Code.
    fn shared_to_all(tmp: &Tmp, name: &str) {
        let home = tmp.home();
        put(&home.join(format!(".agents/skills/{name}/SKILL.md")), SKILL);
        link(
            Path::new(&format!("../../.agents/skills/{name}")),
            &home.join(format!(".claude/skills/{name}")),
        );
    }

    #[test]
    fn claude_gets_a_link_and_loses_it_again_without_a_question() {
        let tmp = Tmp::new("so-claude");
        let home = tmp.home();
        let l = tmp.global();
        let trash = FakeTrash::new(tmp.0.join("trash"));
        put(&home.join(".agents/skills/find/SKILL.md"), SKILL);
        assert_eq!(row(&l, "find"), ["off", "on", "on", "on", "on"]);

        let p = json(&go(&l, &trash, &set("find", "claude", true)));
        assert_eq!(p["simple"], true);
        assert_eq!(p["steps"].as_array().unwrap().len(), 1);
        assert_eq!(
            std::fs::read_link(home.join(".claude/skills/find")).unwrap(),
            Path::new("../../.agents/skills/find")
        );
        assert_eq!(row(&l, "find"), ALL);
        // Already on: nothing to do.
        assert!(plan(&l, &set("find", "claude", true))
            .unwrap()
            .ops
            .is_empty());

        let p = json(&go(&l, &trash, &set("find", "claude", false)));
        assert_eq!(p["simple"], true);
        assert_eq!(p["lost"], serde_json::json!(["Claude Code"]));
        assert!(!home.join(".claude/skills/find").exists());
        assert!(home.join(".agents/skills/find/SKILL.md").is_file());
        assert!(trash.sent.borrow().is_empty());
    }

    #[test]
    fn taking_codex_off_a_shared_skill_moves_it_to_claude() {
        let tmp = Tmp::new("so-codex");
        let home = tmp.home();
        let l = tmp.global();
        let trash = FakeTrash::new(tmp.0.join("trash"));
        shared_to_all(&tmp, "glab");

        let p = json(&go(&l, &trash, &set("glab", "codex", false)));
        assert_eq!(p["simple"], false);
        assert_eq!(p["destructive"], false);
        assert_eq!(p["after"], serde_json::json!(["Claude Code", "OpenCode"]));
        assert_eq!(
            p["lost"],
            serde_json::json!(["Codex", "Copilot CLI", "Antigravity"])
        );
        let at = home.join(".claude/skills/glab");
        assert!(!is_link(&at) && at.join("SKILL.md").is_file());
        assert!(!home.join(".agents/skills/glab").exists());
        assert!(trash.sent.borrow().is_empty());
        assert_eq!(row(&l, "glab"), ["on", "off", "on", "off", "off"]);

        // And back: the folder returns to the shared place, Claude Code
        // keeps it through a link.
        let p = json(&go(&l, &trash, &set("glab", "copilot", true)));
        assert_eq!(p["simple"], false);
        assert!(is_link(&at));
        assert!(home.join(".agents/skills/glab/SKILL.md").is_file());
        assert_eq!(row(&l, "glab"), ALL);
    }

    #[test]
    fn a_click_never_removes_the_last_copy() {
        let tmp = Tmp::new("so-last");
        let home = tmp.home();
        let l = tmp.global();
        shared_to_all(&tmp, "glab");
        put(&home.join(".agents/skills/find/SKILL.md"), SKILL);
        put(&home.join(".claude/skills/mine/SKILL.md"), SKILL);

        // OpenCode reads both folders.
        let d = plan(&l, &set("glab", "opencode", false)).unwrap();
        let why = d.blocked.unwrap();
        assert!(why.contains("use Delete") && why.contains("OPENCODE_DISABLE_CLAUDE_CODE"));
        assert!(d.ops.is_empty());
        // Only in the shared folder: its four readers come and go together.
        let d = plan(&l, &set("find", "codex", false)).unwrap();
        assert!(d.blocked.unwrap().contains("Codex reads every folder"));
        // Only in Claude Code's folder.
        let d = plan(&l, &set("mine", "claude", false)).unwrap();
        assert!(d.blocked.is_some());
        assert!(home.join(".agents/skills/find/SKILL.md").is_file());
    }

    #[test]
    fn a_skill_of_one_agent_moves_to_the_shared_folder_for_another() {
        let tmp = Tmp::new("so-share");
        let home = tmp.home();
        let l = tmp.global();
        let trash = FakeTrash::new(tmp.0.join("trash"));
        // Claude Code's own skill, wanted by Codex.
        put(&home.join(".claude/skills/mine/SKILL.md"), SKILL);
        let p = json(&go(&l, &trash, &set("mine", "codex", true)));
        assert_eq!(p["steps"].as_array().unwrap().len(), 2);
        assert!(is_link(&home.join(".claude/skills/mine")));
        assert!(home.join(".agents/skills/mine/SKILL.md").is_file());
        assert_eq!(row(&l, "mine"), ALL);

        // Copilot CLI's own skill, wanted by Claude Code: a link to where
        // it is. OpenCode gains it too, so this one is asked about.
        put(&home.join(".copilot/skills/theirs/SKILL.md"), SKILL);
        let p = json(&go(&l, &trash, &set("theirs", "claude", true)));
        assert_eq!(p["simple"], false);
        assert_eq!(
            p["after"],
            serde_json::json!(["Claude Code", "OpenCode", "Copilot CLI"])
        );
        assert!(home.join(".copilot/skills/theirs/SKILL.md").is_file());
        // Then wanted by Codex: the folder moves, the link follows it.
        go(&l, &trash, &set("theirs", "codex", true));
        assert!(!home.join(".copilot/skills/theirs").exists());
        assert_eq!(
            std::fs::read_link(home.join(".claude/skills/theirs")).unwrap(),
            Path::new("../../.agents/skills/theirs")
        );
        assert_eq!(row(&l, "theirs"), ALL);

        // A folder Codex may or may not read: now it surely does.
        put(&home.join(".codex/skills/old/SKILL.md"), SKILL);
        go(&l, &trash, &set("old", "codex", true));
        assert_eq!(row(&l, "old"), ["off", "on", "on", "on", "on"]);
        assert!(trash.sent.borrow().is_empty());
    }

    #[test]
    fn a_skill_kept_outside_the_agent_folders_is_linked_not_moved() {
        let tmp = Tmp::new("so-outside");
        let home = tmp.home();
        let l = tmp.global();
        let trash = FakeTrash::new(tmp.0.join("trash"));
        put(&home.join("dev/tool/SKILL.md"), SKILL);
        link(&home.join("dev/tool"), &home.join(".claude/skills/tool"));
        go(&l, &trash, &set("tool", "codex", true));
        assert!(home.join("dev/tool/SKILL.md").is_file());
        assert_eq!(
            std::fs::read_link(home.join(".agents/skills/tool")).unwrap(),
            Path::new("../../dev/tool")
        );
        assert_eq!(row(&l, "tool"), ALL);
        // Off again for Claude Code: its link goes, the folder stays.
        go(&l, &trash, &set("tool", "claude", false));
        assert!(home.join("dev/tool/SKILL.md").is_file());
        assert!(trash.sent.borrow().is_empty());
    }

    #[test]
    fn something_in_the_way_blocks_and_a_dead_link_is_cleared() {
        let tmp = Tmp::new("so-way");
        let home = tmp.home();
        let l = tmp.global();
        let trash = FakeTrash::new(tmp.0.join("trash"));
        put(&home.join(".agents/skills/a/SKILL.md"), SKILL);
        put(&home.join(".claude/skills/a/notes.txt"), "not a skill");
        let d = plan(&l, &set("a", "claude", true)).unwrap();
        assert!(d.blocked.unwrap().contains("is in the way"));

        put(&home.join(".agents/skills/b/SKILL.md"), SKILL);
        link(Path::new("../../gone"), &home.join(".claude/skills/b"));
        let p = json(&go(&l, &trash, &set("b", "claude", true)));
        // Two steps (the old link, the new one), so it is asked about.
        assert_eq!(p["simple"], false);
        assert_eq!(row(&l, "b"), ALL);
    }

    #[test]
    fn copies_that_differ_must_be_settled_first() {
        let tmp = Tmp::new("so-keep");
        let home = tmp.home();
        let l = tmp.global();
        let trash = FakeTrash::new(tmp.0.join("trash"));
        let edited = "---\nname: x\n---\nEdited\n";
        put(&home.join(".agents/skills/drift/SKILL.md"), SKILL);
        put(&home.join(".claude/skills/drift/SKILL.md"), edited);
        put(&home.join(".copilot/skills/drift/SKILL.md"), edited);
        assert_eq!(
            row(&l, "drift"),
            ["differs", "on", "differs", "differs", "on"]
        );
        put(&home.join(".gemini/skills/only/SKILL.md"), SKILL);
        put(&home.join(".copilot/skills/only/SKILL.md"), edited);
        let d = plan(&l, &set("only", "claude", true)).unwrap();
        assert!(d.blocked.unwrap().contains("choose which one to keep"));

        // Keep the edited one (version 1): the shared copy goes to the
        // Trash, and the four agents that read it get the kept one.
        let keep = Intent::SkillKeep {
            name: "drift".into(),
            keep: 1,
        };
        let p = json(&go(&l, &trash, &keep));
        assert_eq!(p["destructive"], true);
        assert_eq!(p["simple"], false);
        assert!(p["lost"].as_array().unwrap().is_empty());
        assert_eq!(trash.names(), ["drift"]);
        assert_eq!(
            std::fs::read_to_string(home.join(".agents/skills/drift/SKILL.md")).unwrap(),
            edited
        );
        assert!(is_link(&home.join(".claude/skills/drift")));
        assert_eq!(row(&l, "drift"), ALL);
        // There is no second version any more.
        assert!(plan(&l, &keep).unwrap().blocked.is_some());

        // Keep the main one (version 0) of the other skill: on a tie that is
        // the leftmost column's, here Copilot CLI's. Antigravity read the
        // other copy, so the kept one moves to the shared folder.
        let keep = Intent::SkillKeep {
            name: "only".into(),
            keep: 0,
        };
        go(&l, &trash, &keep);
        assert_eq!(trash.names(), ["drift", "only"]);
        assert!(!home.join(".gemini/skills/only").exists());
        assert_eq!(
            std::fs::read_to_string(home.join(".agents/skills/only/SKILL.md")).unwrap(),
            edited
        );
        assert_eq!(row(&l, "only"), ["off", "on", "on", "on", "on"]);
    }

    #[test]
    fn delete_removes_every_copy_and_links_are_not_trashed() {
        let tmp = Tmp::new("so-delete");
        let home = tmp.home();
        let l = tmp.global();
        let trash = FakeTrash::new(tmp.0.join("trash"));
        shared_to_all(&tmp, "glab");
        put(&home.join(".copilot/skills/glab/SKILL.md"), SKILL);
        let delete = Intent::SkillDelete {
            name: "glab".into(),
        };
        let p = json(&go(&l, &trash, &delete));
        assert_eq!(p["destructive"], true);
        assert!(p["after"].as_array().unwrap().is_empty());
        assert_eq!(p["lost"].as_array().unwrap().len(), 5);
        // FakeTrash panics on a link; two real folders went there.
        assert_eq!(trash.sent.borrow().len(), 2);
        assert!(!home.join(".claude/skills/glab").exists());
        assert!(scan(&l, None, &|_| false).skills.is_empty());
        assert!(plan(&l, &delete).is_err());
    }

    #[test]
    fn a_change_on_disk_gives_another_token() {
        let tmp = Tmp::new("so-token");
        let home = tmp.home();
        let l = tmp.global();
        shared_to_all(&tmp, "glab");
        let intent = set("glab", "codex", false);
        let first = plan(&l, &intent).unwrap().token();
        assert_eq!(first, plan(&l, &intent).unwrap().token());
        // A file added to the skill.
        put(&home.join(".agents/skills/glab/extra.md"), "more");
        let second = plan(&l, &intent).unwrap().token();
        assert_ne!(first, second);
        // The link replaced by a real copy.
        std::fs::remove_file(home.join(".claude/skills/glab")).unwrap();
        put(&home.join(".claude/skills/glab/SKILL.md"), SKILL);
        assert_ne!(second, plan(&l, &intent).unwrap().token());
    }

    #[test]
    fn names_that_are_not_one_folder_name_are_refused() {
        let tmp = Tmp::new("so-names");
        let l = tmp.global();
        put(&tmp.home().join(".agents/skills/ok/SKILL.md"), SKILL);
        for bad in [
            "", ".", "..", "../ok", "ok/..", "a/b", ".hidden", "synced", "/etc",
        ] {
            assert!(plan(&l, &set(bad, "codex", false)).is_err(), "{bad:?}");
        }
        assert!(plan(&l, &set("ok", "nobody", true)).is_err());
        assert!(plan(&l, &set("missing", "codex", true)).is_err());
        assert!(valid_new_name("glab-axi") && valid_new_name("a.b_c1"));
        for bad in ["", "-x", ".x", "a b", "a/b", "synced", &"x".repeat(65)] {
            assert!(!valid_new_name(bad), "{bad:?}");
        }
    }

    #[test]
    fn a_project_shares_through_its_own_folders() {
        let tmp = Tmp::new("so-project");
        let root = tmp.0.join("proj");
        let l = tmp.project();
        let trash = FakeTrash::new(tmp.0.join("trash"));
        put(&root.join(".claude/skills/mine/SKILL.md"), SKILL);
        // In a project Copilot CLI reads Claude Code's folder too.
        assert_eq!(row(&l, "mine"), ["on", "off", "on", "on", "off"]);
        go(&l, &trash, &set("mine", "codex", true));
        assert_eq!(
            std::fs::read_link(root.join(".claude/skills/mine")).unwrap(),
            Path::new("../../.agents/skills/mine")
        );
        assert_eq!(row(&l, "mine"), ALL);
        // Three agents read both folders: none of them can be taken off.
        for agent in ["opencode", "copilot"] {
            assert!(plan(&l, &set("mine", agent, false))
                .unwrap()
                .blocked
                .is_some());
        }
        let p = json(&go(&l, &trash, &set("mine", "antigravity", false)));
        assert_eq!(
            p["after"],
            serde_json::json!(["Claude Code", "OpenCode", "Copilot CLI"])
        );
        assert!(!root.join(".agents/skills/mine").exists());
        assert!(root.join(".claude/skills/mine/SKILL.md").is_file());
        // Nothing of this touched the user's own folders.
        assert!(!tmp.home().join(".agents").exists());
    }

    #[test]
    fn a_skill_of_claude_code_is_copied_for_the_others() {
        let tmp = Tmp::new("so-adopt");
        let home = tmp.home();
        let l = tmp.global();
        let trash = FakeTrash::new(tmp.0.join("trash"));
        put(&home.join(".claude/skills/synced/acct/pdf/SKILL.md"), SKILL);
        put(
            &home.join(".claude/skills/synced/acct/pdf/tool.py"),
            "print()",
        );
        let adopt = Intent::SkillAdopt {
            row: "synced:pdf".into(),
        };
        let p = json(&go(&l, &trash, &adopt));
        assert_eq!(p["simple"], false);
        assert_eq!(p["warnings"].as_array().unwrap().len(), 1);
        assert!(home.join(".agents/skills/pdf/tool.py").is_file());
        // The original is untouched, and a second copy is refused.
        assert!(home
            .join(".claude/skills/synced/acct/pdf/SKILL.md")
            .is_file());
        assert_eq!(row(&l, "pdf")[1..], ["on", "on", "on", "on"]);
        assert!(plan(&l, &adopt).unwrap().blocked.is_some());
        let missing = Intent::SkillAdopt {
            row: "synced:nope".into(),
        };
        assert!(plan(&l, &missing).is_err());
    }
}
