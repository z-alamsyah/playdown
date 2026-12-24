//! What a change to a rule does, as steps (see `ops`).
//!
//! A rule is one `##` section. The same title can sit in several files, and
//! one file can be read by several agents. So a change is first made on a
//! view of the files (`rules::View`), and who reads the rule afterwards is
//! read off that view by the same code that fills the table: what the plan
//! says is what the table will show.
//!
//! - In a project, a new section always goes to AGENTS.md. A copy that all
//!   of its readers then also get from AGENTS.md is removed, so nobody reads
//!   the rule twice; Claude Code's own file gets a `@AGENTS.md` line for
//!   that when it has to. All of it is in the steps the user agrees to.
//! - OpenCode without a rule file of its own reads Claude Code's. Before a
//!   change is made for OpenCode alone it gets its own file, a full copy of
//!   the one it read, so nothing else changes for it.
//! - A click never removes the last copy of a rule (that is Delete's job).
//! - AGENTS.override.md is never written.
//! - A file is the file its path leads to (`rules::real`): two agents whose
//!   files are links to one file share every rule in it.
//! - A change that picks one of several texts names it by its mark, so a
//!   text that changed since the table was read is never taken for it.

use super::ops::{self, Draft, Op};
use super::rules::{self, real, Table, View, CLAUDE_AT, CODEX_AT, OPENCODE_AT};
use super::sections::{self, norm_body, norm_title};
use super::{bit, show, tilde, Intent, Layout, Mask, AGENTS, ANTIGRAVITY, CLAUDE, CODEX};
use std::fmt::Write;
use std::path::{Path, PathBuf};

/// Codex stops adding instruction files at this total, and Antigravity reads
/// one rule file up to this size (see `rules`).
const CODEX_LIMIT: usize = 32 * 1024;
const ANTIGRAVITY_LIMIT: usize = 24_000;
const GONE: &str = "That rule is not there any more.";
const OVERRIDE: &str = "AGENTS.override.md";

pub(super) fn plan(l: &Layout, intent: &Intent) -> Result<Draft, String> {
    let draft = work(l, intent)?;
    // The text that was picked is not there any more. That is no reason to
    // show: the table the click came from is out of date.
    match draft.blocked.as_deref() == Some(ops::CHANGED) {
        true => Err(ops::CHANGED.into()),
        false => Ok(draft),
    }
}

fn work(l: &Layout, intent: &Intent) -> Result<Draft, String> {
    match intent {
        Intent::RuleSet {
            title,
            agent,
            on,
            text,
        } => {
            let agent = agent_at(agent)?;
            let mut s = State::new(l, title);
            let done = match on {
                true => s.set_on(agent, text.as_deref()),
                false => s.set_off(agent),
            };
            Ok(s.draft(done, Some(agent), (!on).then_some("Remove")))
        }
        Intent::RuleKeep { title, text } => {
            let mut s = State::new(l, title);
            let done = s.keep(text);
            Ok(s.draft(done, None, None))
        }
        Intent::RulePut {
            title,
            body,
            agents,
        } => {
            // Said before any file is looked at: these are about what was
            // typed, not about a file.
            let title = sections::check_title(title)?;
            sections::check_body(body)?;
            let mut s = State::new(l, title);
            let done = s.put_for(agents, body);
            Ok(s.draft(done, None, None))
        }
        Intent::RuleDelete { title } => {
            let mut s = State::new(l, title);
            let done = s.delete();
            Ok(s.draft(done, None, Some("Delete")))
        }
        Intent::RuleLinkAgentsMd => {
            let mut s = State::new(l, "");
            let done = s.link_agents_md();
            Ok(s.draft(done, None, None))
        }
        _ => Err("That is not a change to a rule.".into()),
    }
}

fn agent_at(id: &str) -> Result<usize, String> {
    AGENTS
        .iter()
        .position(|a| a.id == id)
        .ok_or_else(|| "No such agent.".to_string())
}

fn names(mask: Mask) -> Vec<&'static str> {
    AGENTS
        .iter()
        .enumerate()
        .filter(|(a, _)| mask & bit(*a) != 0)
        .map(|(_, a)| a.name)
        .collect()
}

/// "a", "a and b", "a, b and c".
fn listed(words: &[&str]) -> String {
    match words {
        [] => String::new(),
        [one] => one.to_string(),
        [most @ .., last] => format!("{} and {last}", most.join(", ")),
    }
}

fn is_override(path: &Path) -> bool {
    path.file_name().is_some_and(|n| n == OVERRIDE)
}

/// One place of the rule: a file that holds it, who reads that file, and
/// the text it has there (without the differences that do not count).
struct Held {
    path: PathBuf,
    readers: Mask,
    norm: String,
}

/// What the steps so far do to one file.
struct Change {
    /// The path the file was first named by, for the step's words.
    path: PathBuf,
    /// The file that path leads to: one file is one change.
    real: PathBuf,
    /// A rule is taken out of it.
    removes: bool,
    /// The file is made by this plan.
    new: bool,
    /// It starts as a copy of this file.
    copy_of: Option<PathBuf>,
    did: Vec<String>,
    /// The size it had.
    was: usize,
}

struct State<'a> {
    l: &'a Layout,
    view: View,
    title: String,
    key: String,
    /// In the order the files were first changed.
    changed: Vec<Change>,
    warnings: Vec<String>,
    /// Every rule and who read it before the plan: key, title, readers.
    before: Vec<(String, String, Mask)>,
    /// This plan put the rule into the project's AGENTS.md, where it was not.
    added_to_agents_md: bool,
    /// A text this plan wrote somewhere.
    wrote: Option<String>,
}

impl<'a> State<'a> {
    fn new(l: &'a Layout, title: &str) -> Self {
        let mut state = State {
            l,
            view: View::default(),
            title: title.trim().to_string(),
            key: norm_title(title),
            changed: Vec::new(),
            warnings: Vec::new(),
            before: Vec::new(),
            added_to_agents_md: false,
            wrote: None,
        };
        state.before = state
            .table()
            .entries
            .iter()
            .map(|e| (e.key.clone(), e.title.clone(), e.readers()))
            .collect();
        // A rule that is there keeps the title it has: a copy for another
        // agent is written the way the table shows it, not the way it was
        // asked for.
        let written = state
            .before
            .iter()
            .find(|(key, _, _)| *key == state.key)
            .map(|(_, title, _)| title.clone());
        if let Some(title) = written {
            state.title = title;
        }
        state
    }

    /// The rules as the steps so far would leave them.
    fn table(&self) -> Table {
        rules::table(self.l, &self.view, &mut Vec::new(), &mut Vec::new())
    }

    fn tilde(&self, path: &Path) -> String {
        tilde(self.l, path)
    }

    /// Where the rule is now, and who reads which file.
    fn look(&self) -> Result<(rules::Files, Vec<Held>), String> {
        let table = self.table();
        let entry = table.entries.iter().find(|e| e.key == self.key);
        if let Some(file) = entry.and_then(|e| e.twice_in.as_ref()) {
            return Err(format!(
                "The title \"{}\" is in {} twice. Make it one section there first.",
                self.title,
                self.tilde(file)
            ));
        }
        let held = entry
            .map(|e| {
                e.places
                    .iter()
                    .map(|(path, _, version)| Held {
                        path: path.clone(),
                        readers: table.files.readers(path),
                        norm: e.versions[*version].0.clone(),
                    })
                    .collect()
            })
            .unwrap_or_default();
        Ok((table.files, held))
    }

    /// One text of the rule, and who reads it: the one with this mark, or
    /// the main one. A mark that fits no text means the texts changed since
    /// the table was read: then nothing is picked.
    fn version(&self, mark: Option<&str>) -> Result<(String, Mask), String> {
        let table = self.table();
        let entry = table
            .entries
            .iter()
            .find(|e| e.key == self.key)
            .ok_or(GONE)?;
        let at = match mark {
            None => entry.main(),
            Some(mark) => entry
                .versions
                .iter()
                .position(|v| rules::mark(&v.0) == mark)
                .ok_or(ops::CHANGED)?,
        };
        let version = &entry.versions[at];
        Ok((version.1.clone(), version.2))
    }

    // ---- edits, on the view ------------------------------------------------

    fn current(&self, path: &Path) -> Result<String, String> {
        match self.view.text(path) {
            Ok(text) => Ok(text.unwrap_or_default()),
            Err(why) => Err(format!("{} is not managed here: {why}.", self.tilde(path))),
        }
    }

    fn change(&mut self, path: &Path, text: String, did: String) -> &mut Change {
        let real = real(path);
        let at = match self.changed.iter().position(|c| c.real == real) {
            Some(at) => {
                self.changed[at].did.push(did);
                at
            }
            None => {
                self.changed.push(Change {
                    path: path.to_path_buf(),
                    real,
                    removes: false,
                    new: std::fs::symlink_metadata(path).is_err(),
                    copy_of: None,
                    did: vec![did],
                    was: self.view.size(path) as usize,
                });
                self.changed.len() - 1
            }
        };
        self.view.set(path, text);
        &mut self.changed[at]
    }

    fn writable(&self, path: &Path) -> Result<(), String> {
        if is_override(path) {
            return Err(format!(
                "{} is not changed from here. Codex reads it in place of AGENTS.md: edit or remove it yourself.",
                self.tilde(path)
            ));
        }
        // Said now, not when the steps are half done.
        if path.symlink_metadata().is_ok() && !path.exists() {
            return Err(format!(
                "{} is a link that leads nowhere. Remove or repair it first.",
                self.tilde(path)
            ));
        }
        Ok(())
    }

    fn put(&mut self, path: &Path, body: &str) -> Result<(), String> {
        self.writable(path)?;
        let old = self.current(path)?;
        let had = sections::parse(&old)
            .sections
            .iter()
            .any(|s| norm_title(&s.title) == self.key);
        let new = sections::put_section(&old, &self.title, body)
            .map_err(|e| format!("{}: {e}", self.tilde(path)))?;
        if new == old {
            return Ok(());
        }
        let did = match had {
            true => format!("replace the text of \"{}\"", self.title),
            false => format!("add \"{}\"", self.title),
        };
        let agents_md = self.l.root.as_ref().map(|r| real(&r.join("AGENTS.md")));
        if !had && agents_md.is_some_and(|f| f == real(path)) {
            self.added_to_agents_md = true;
        }
        self.wrote = Some(body.to_string());
        self.change(path, new, did);
        Ok(())
    }

    fn remove(&mut self, path: &Path) -> Result<(), String> {
        self.writable(path)?;
        let old = self.current(path)?;
        let new = sections::remove_section(&old, &self.title)
            .map_err(|e| format!("{}: {e}", self.tilde(path)))?;
        if new != old {
            let did = format!("remove \"{}\"", self.title);
            self.change(path, new, did).removes = true;
        }
        Ok(())
    }

    /// OpenCode stops reading another agent's file: it gets its own, with
    /// the very same text, so that this is all that changes for it.
    fn own_opencode_file(&mut self, from: &Path) -> Result<(), String> {
        let to = self.l.opencode.join("AGENTS.md");
        self.writable(&to)?;
        let text = self.current(from)?;
        self.changed.push(Change {
            path: to.clone(),
            real: real(&to),
            removes: false,
            new: true,
            copy_of: Some(from.to_path_buf()),
            did: Vec::new(),
            was: 0,
        });
        self.view.set(&to, text);
        self.warnings.push(format!(
            "From now on OpenCode reads its own file. Later changes to {} no longer reach it.",
            self.tilde(from)
        ));
        Ok(())
    }

    /// In a project: Claude Code's own file gets the line that makes it read
    /// AGENTS.md too. The first of its files that is there gets it; with
    /// none, CLAUDE.md is made.
    fn import(&mut self) -> Result<(), String> {
        let root = self.l.root.clone().ok_or("Open the project first.")?;
        let target = root.join("AGENTS.md");
        let files = rules::claude_files(&root);
        let file = files
            .iter()
            .find(|f| self.view.is_file(f))
            .unwrap_or(&files[0])
            .clone();
        self.writable(&file)?;
        let old = self.current(&file)?;
        let line = match file.parent() == Some(root.as_path()) {
            true => "@AGENTS.md",
            false => "@../AGENTS.md",
        };
        self.change(&file, add_line(&old, line), format!("add the line {line}"));
        if !self.table().files.read_by(&target, CLAUDE) {
            return Err("Claude Code would still not read AGENTS.md here.".into());
        }
        Ok(())
    }

    // ---- what the intents do -----------------------------------------------

    /// Afterwards `agent` reads the rule with this text.
    fn ensure(&mut self, agent: usize, body: &str) -> Result<(), String> {
        let (files, held) = self.look()?;
        if let Some(why) = &files.locked[agent] {
            return Err(why.clone());
        }
        let want = norm_body(body);
        let mine: Vec<&Held> = held
            .iter()
            .filter(|h| h.readers & bit(agent) != 0)
            .collect();
        if !mine.is_empty() && mine.iter().all(|h| h.norm == want) {
            return Ok(());
        }
        // A change for OpenCode alone, while it reads another agent's file.
        if let (OPENCODE_AT, Some(from)) = (agent, rules::opencode_fallback(self.l, &self.view)) {
            self.own_opencode_file(&from)?;
            return self.ensure(agent, body);
        }
        if mine.is_empty() {
            let target = rules::write_target(self.l, &self.view, &files, agent)?;
            self.put(&target, body)?;
            let project = self.l.root.is_some();
            if project && agent == CLAUDE_AT && !self.table().files.read_by(&target, CLAUDE) {
                self.import()?;
            }
            return Ok(());
        }
        let stale: Vec<PathBuf> = mine
            .iter()
            .filter(|h| h.norm != want)
            .map(|h| h.path.clone())
            .collect();
        for path in stale {
            self.put(&path, body)?;
        }
        Ok(())
    }

    /// In a project, after the rule was newly put into AGENTS.md: a copy
    /// with the same text elsewhere goes when all of its readers now get the
    /// rule from AGENTS.md, so nobody reads it twice. For Claude Code's own
    /// file that takes the `@AGENTS.md` line.
    fn tidy(&mut self, body: &str) -> Result<(), String> {
        let Some(root) = self.l.root.clone().filter(|_| self.added_to_agents_md) else {
            return Ok(());
        };
        let agents_md = real(&root.join("AGENTS.md"));
        let want = norm_body(body);
        let (_, held) = self.look()?;
        for h in held {
            let here = real(&h.path);
            if here == agents_md || h.norm != want || is_override(&h.path) {
                continue;
            }
            let without = h.readers & !self.table().files.readers(&agents_md);
            let claudes = rules::claude_files(&root).iter().any(|f| real(f) == here);
            if without == CLAUDE && claudes {
                self.import()?;
            } else if without != 0 {
                continue;
            }
            self.remove(&h.path)?;
        }
        Ok(())
    }

    fn set_on(&mut self, agent: usize, mark: Option<&str>) -> Result<(), String> {
        let (body, _) = self.version(mark)?;
        self.ensure(agent, &body)?;
        self.tidy(&body)
    }

    fn set_off(&mut self, agent: usize) -> Result<(), String> {
        let (files, held) = self.look()?;
        if let Some(why) = &files.locked[agent] {
            return Err(why.clone());
        }
        let mine: Vec<&Held> = held
            .iter()
            .filter(|h| h.readers & bit(agent) != 0)
            .collect();
        if mine.is_empty() {
            return Ok(());
        }
        if let (OPENCODE_AT, Some(from)) = (agent, rules::opencode_fallback(self.l, &self.view)) {
            self.own_opencode_file(&from)?;
            return self.set_off(agent);
        }
        let shared = mine.iter().fold(0, |m, h| m | h.readers);
        let paths: Vec<PathBuf> = mine.iter().map(|h| h.path.clone()).collect();
        for path in &paths {
            self.remove(path)?;
        }
        if !self.look()?.1.is_empty() {
            return Ok(());
        }
        let shown: Vec<String> = paths.iter().map(|p| self.tilde(p)).collect();
        let shown: Vec<&str> = shown.iter().map(String::as_str).collect();
        let mut why = format!("{} is the only place of this rule.", listed(&shown));
        match names(shared)[..] {
            [_] => why.push_str(&format!(
                " Taking it away from {} would remove the rule itself.",
                AGENTS[agent].name
            )),
            ref all => why.push_str(&format!(
                " {} read it there, so it cannot be taken away from one of them.",
                listed(all)
            )),
        }
        why.push_str(" To remove the rule, use Delete in its row.");
        Err(why)
    }

    /// One text goes to every file that holds another.
    fn keep(&mut self, mark: &str) -> Result<(), String> {
        let (body, _) = self.version(Some(mark))?;
        let want = norm_body(&body);
        let (_, held) = self.look()?;
        for h in held.iter().filter(|h| h.norm != want) {
            self.put(&h.path, &body)?;
        }
        Ok(())
    }

    fn put_for(&mut self, agents: &[String], body: &str) -> Result<(), String> {
        let mut ids = agents
            .iter()
            .map(|id| agent_at(id))
            .collect::<Result<Vec<usize>, String>>()?;
        if ids.is_empty() {
            return Err("Choose at least one agent.".into());
        }
        // OpenCode last: when Claude Code's file gets the text as well,
        // OpenCode has it through that file and needs none of its own.
        ids.sort_by_key(|a| *a == OPENCODE_AT);
        ids.dedup();
        for agent in ids {
            self.ensure(agent, body)?;
        }
        self.tidy(body)
    }

    fn delete(&mut self) -> Result<(), String> {
        let (_, held) = self.look()?;
        if held.is_empty() {
            return Err(GONE.into());
        }
        for h in &held {
            if is_override(&h.path) {
                self.warnings.push(format!(
                    "The copy in {} stays: that file is not changed from here.",
                    self.tilde(&h.path)
                ));
                continue;
            }
            self.remove(&h.path)?;
        }
        match self.changed.is_empty() {
            true => self.writable(&held[0].path),
            false => Ok(()),
        }
    }

    fn link_agents_md(&mut self) -> Result<(), String> {
        let root = self.l.root.clone().ok_or("Open the project first.")?;
        let target = root.join("AGENTS.md");
        if !self.view.is_file(&target) {
            return Err("There is no AGENTS.md in this project.".into());
        }
        if self.table().files.read_by(&target, CLAUDE) {
            return Err("Claude Code already reads AGENTS.md here.".into());
        }
        self.import()
    }

    // ---- the plan ----------------------------------------------------------

    fn step(&self, c: &Change) -> String {
        let link = c
            .path
            .symlink_metadata()
            .is_ok_and(|m| m.file_type().is_symlink());
        let made = match (&c.copy_of, c.new) {
            (Some(from), _) => format!(" (new, a copy of {})", self.tilde(from)),
            (None, true) => " (new)".to_string(),
            // Said, because it changes what the file it leads to holds.
            (None, false) if link => format!(" (a link to {})", self.tilde(&c.real)),
            (None, false) => String::new(),
        };
        match c.did.is_empty() {
            true => format!("{}{made}", self.tilde(&c.path)),
            false => format!("{}{made}: {}", self.tilde(&c.path), c.did.join(", ")),
        }
    }

    fn draft(
        mut self,
        done: Result<(), String>,
        clicked: Option<usize>,
        ok: Option<&'static str>,
    ) -> Draft {
        if let Err(why) = done {
            return Draft::blocked(why);
        }
        // Files that only gain text are written before files that lose some:
        // a step that fails then never leaves a rule in no file at all.
        self.changed.sort_by_key(|c| c.removes);
        let after = self.table();
        let readers = |key: &str| {
            after
                .entries
                .iter()
                .find(|e| e.key == key)
                .map_or(0, |e| e.readers())
        };

        // What the change does to the other rules: a file that is made or
        // linked changes which files an agent reads at all.
        for (a, agent) in AGENTS.iter().enumerate() {
            let other = |gained: bool| -> Vec<&str> {
                self.before
                    .iter()
                    .filter(|(key, _, _)| *key != self.key)
                    .filter(|(key, _, was)| {
                        let (was, now) = (was & bit(a) != 0, readers(key) & bit(a) != 0);
                        was != now && now == gained
                    })
                    .map(|(_, title, _)| title.as_str())
                    .collect()
            };
            for (gained, verb) in [(false, "no longer reads"), (true, "starts to read")] {
                let titles = other(gained);
                if let Some(text) = some_rules(&titles) {
                    self.warnings.push(format!("{} {verb} {text}.", agent.name));
                }
            }
        }
        for c in &self.changed {
            let size = self.view.written(&c.path).map_or(0, String::len);
            let read_by = after.files.readers(&c.path);
            for (who, limit, name, what) in [
                (CODEX, CODEX_LIMIT, AGENTS[CODEX_AT].name, "32 KiB"),
                (
                    ANTIGRAVITY,
                    ANTIGRAVITY_LIMIT,
                    "Antigravity",
                    "24,000 bytes",
                ),
            ] {
                if read_by & who != 0 && size > limit && c.was <= limit {
                    self.warnings.push(format!(
                        "{} grows past {name}'s limit of {what}: the end may not be read.",
                        self.tilde(&c.path)
                    ));
                }
            }
        }
        // An `@file` line is an import only to Claude Code.
        let others_read = self
            .changed
            .iter()
            .any(|c| after.files.readers(&c.path) & !CLAUDE != 0);
        if others_read && self.wrote.as_deref().is_some_and(has_import) {
            self.warnings.push(
                "The text has a line with @ and a file name. Only Claude Code reads that as \"include this file\"; the other agents read the line as it is."
                    .into(),
            );
        }

        let gentle = matches!(
            &self.changed[..],
            [c] if c.copy_of.is_none() && c.did.len() == 1 && c.did[0].starts_with("add \"")
        );
        let ops = self
            .changed
            .iter()
            .map(|c| Op::Write {
                path: c.path.clone(),
                text: self.view.written(&c.path).cloned().unwrap_or_default(),
                what: self.step(c),
            })
            .collect();
        let before = self
            .before
            .iter()
            .find(|(key, _, _)| *key == self.key)
            .map_or(0, |(_, _, readers)| *readers);
        Draft {
            ops,
            before,
            after: readers(&self.key),
            clicked,
            warnings: self.warnings,
            blocked: None,
            stamp: stamp(&self.view),
            gentle,
            ok,
        }
    }
}

/// "2 other rules (A, B)", with at most three of them named.
fn some_rules(titles: &[&str]) -> Option<String> {
    let named = titles
        .iter()
        .take(3)
        .map(|t| format!("\"{t}\""))
        .collect::<Vec<_>>()
        .join(", ");
    match titles.len() {
        0 => None,
        1 => Some(format!("the rule {named}")),
        n if n <= 3 => Some(format!("{n} other rules ({named})")),
        n => Some(format!("{n} other rules ({named} and {} more)", n - 3)),
    }
}

/// A word like `@notes.md` outside code: what Claude Code takes as an import.
fn has_import(body: &str) -> bool {
    sections::plain_lines(body).iter().any(|line| {
        line.split('`')
            .step_by(2)
            .flat_map(str::split_whitespace)
            .any(|word| {
                word.strip_prefix('@')
                    .is_some_and(|path| path.contains(['.', '/']))
            })
    })
}

/// `text` with `line` at its start: after a mark at the very beginning and
/// after a frontmatter block, with an empty line between it and what follows.
fn add_line(text: &str, line: &str) -> String {
    let nl = match text.contains("\r\n") {
        true => "\r\n",
        false => "\n",
    };
    let (head, rest) = text.split_at(sections::front_end(text));
    let mut head = head.to_string();
    if !head.trim_start_matches('\u{feff}').is_empty() && !head.ends_with('\n') {
        head.push_str(nl);
    }
    let gap = match rest.is_empty() || rest.starts_with(['\n', '\r']) {
        true => "",
        false => nl,
    };
    format!("{head}{line}{nl}{gap}{rest}")
}

/// One line for every file the plan looked at, with what the disk holds
/// there: a plan is good only while all of that is as it was.
fn stamp(view: &View) -> String {
    use std::hash::{Hash, Hasher};
    let mut out = String::new();
    for path in view.seen() {
        let small = std::fs::metadata(&path).is_ok_and(|m| m.is_file() && m.len() <= 1 << 20);
        match small.then(|| std::fs::read(&path).ok()).flatten() {
            Some(bytes) => {
                let mut h = std::collections::hash_map::DefaultHasher::new();
                bytes.hash(&mut h);
                let _ = writeln!(out, "{}|{}|{:x}", path.display(), bytes.len(), h.finish());
            }
            None => ops::stamp(&mut out, &path),
        }
    }
    out
}

// ---- comparing two versions ------------------------------------------------

fn diff_dir(l: &Layout) -> PathBuf {
    l.playdown.join("tmp/agentcfg-diff")
}

pub(super) fn clear_diffs(l: &Layout) {
    let _ = std::fs::remove_dir_all(diff_dir(l));
}

/// Two texts of a rule as two files, named after the agents that read
/// each, for the compare view. `a` and `b` are their marks.
pub(super) fn diff_files(
    l: &Layout,
    title: &str,
    a: &str,
    b: &str,
) -> Result<(String, String), String> {
    let s = State::new(l, title);
    let dir = diff_dir(l);
    ops::private_dir(&dir)?;
    let flat: String = s
        .title
        .chars()
        .map(
            |c| match c.is_alphanumeric() || matches!(c, ' ' | '-' | '_') {
                true => c,
                false => '-',
            },
        )
        .take(60)
        .collect();
    let write = |n: usize, mark: &str| -> Result<String, String> {
        let (body, readers) = s.version(Some(mark))?;
        let file = dir.join(format!("{flat} - {n} ({}).md", names(readers).join(", ")));
        std::fs::write(&file, format!("{}\n", norm_body(&body))).map_err(|e| e.to_string())?;
        Ok(show(&file))
    };
    Ok((write(1, a)?, write(2, b)?))
}

#[cfg(all(test, unix))]
mod tests {
    use super::super::ops::Env;
    use super::super::testutil::*;
    use super::*;

    fn set(title: &str, agent: &str, on: bool) -> Intent {
        Intent::RuleSet {
            title: title.into(),
            agent: agent.into(),
            on,
            text: None,
        }
    }

    fn put_rule(title: &str, body: &str, agents: &[&str]) -> Intent {
        Intent::RulePut {
            title: title.into(),
            body: body.into(),
            agents: agents.iter().map(|a| a.to_string()).collect(),
        }
    }

    fn read(path: &Path) -> String {
        std::fs::read_to_string(path).unwrap()
    }

    /// The steps of a plan, as the user reads them.
    fn steps(draft: &Draft) -> Vec<&str> {
        draft
            .ops
            .iter()
            .map(|op| match op {
                Op::Write { what, .. } => what.as_str(),
                other => panic!("a rule plan only writes: {other:?}"),
            })
            .collect()
    }

    /// The mark of the text the row shows under this number (0 = main).
    fn mark_of(l: &Layout, title: &str, variant: usize) -> String {
        let scan = super::super::scan(l, None, &|_| false);
        let place = find(&scan.rules, title)
            .places
            .iter()
            .find(|p| p.variant == variant)
            .expect("the row has no such version");
        place.mark.clone().unwrap()
    }

    fn row_states(l: &Layout, title: &str) -> Vec<&'static str> {
        let scan = super::super::scan(l, None, &|_| false);
        states(find(&scan.rules, title))
    }

    /// Plan and carry out. What the plan said about who reads the rule
    /// afterwards must be what a fresh look at the files says.
    fn apply(l: &Layout, intent: &Intent) -> Draft {
        let draft = plan(l, intent).unwrap();
        assert!(draft.blocked.is_none(), "{:?}", draft.blocked);
        let env = Env {
            trash: &|_| panic!("a rule change sends nothing to the Trash"),
            copy_moves: false,
        };
        ops::run(l, &draft.ops, &env).unwrap();
        let title = match intent {
            Intent::RuleSet { title, .. }
            | Intent::RuleKeep { title, .. }
            | Intent::RulePut { title, .. }
            | Intent::RuleDelete { title } => title.as_str(),
            _ => "",
        };
        let key = norm_title(title);
        let now = State::new(l, title)
            .before
            .iter()
            .find(|(k, _, _)| *k == key)
            .map_or(0, |(_, _, readers)| *readers);
        assert_eq!(draft.after, now, "the plan and the table disagree");
        draft
    }

    fn blocked(l: &Layout, intent: &Intent) -> String {
        let draft = plan(l, intent).unwrap();
        assert!(draft.ops.is_empty());
        draft.blocked.expect("the plan should be refused")
    }

    #[test]
    fn a_click_adds_the_rule_to_the_agents_own_file() {
        let tmp = Tmp::new("ro-on");
        let home = tmp.home();
        let l = tmp.global();
        let claude = "# Mine\n\nintro\n\n## Style\n\nUse plain words.\n\n## Other\n\nx\n";
        put(&home.join(".claude/CLAUDE.md"), claude);
        // OpenCode has a file of its own here, so it is left out of this.
        put(&home.join(".config/opencode/AGENTS.md"), "");

        let draft = apply(&l, &set("Style", "codex", true));
        assert_eq!(steps(&draft), ["~/.codex/AGENTS.md (new): add \"Style\""]);
        // One section added for the agent that was clicked: no question.
        assert!(draft.gentle && draft.warnings.is_empty());
        assert_eq!(draft.after, draft.before | CODEX);
        assert_eq!(
            read(&home.join(".codex/AGENTS.md")),
            "## Style\n\nUse plain words.\n"
        );
        assert_eq!(read(&home.join(".claude/CLAUDE.md")), claude);

        // A file that is there keeps every byte and gets the section at its end.
        put(&home.join(".copilot/copilot-instructions.md"), "Be brief.");
        apply(&l, &set("style", "copilot", true));
        assert_eq!(
            read(&home.join(".copilot/copilot-instructions.md")),
            "Be brief.\n\n## Style\n\nUse plain words.\n"
        );
        assert_eq!(row_states(&l, "Style"), ["on", "on", "off", "on", "off"]);

        // Again: nothing to do.
        assert!(plan(&l, &set("Style", "codex", true))
            .unwrap()
            .ops
            .is_empty());

        // And off again: the section goes, the file stays.
        let draft = apply(&l, &set("Style", "copilot", false));
        assert_eq!(
            steps(&draft),
            ["~/.copilot/copilot-instructions.md: remove \"Style\""]
        );
        assert!(!draft.gentle);
        assert_eq!(
            read(&home.join(".copilot/copilot-instructions.md")),
            "Be brief.\n"
        );
    }

    #[test]
    fn antigravity_gets_new_rules_where_its_rules_already_are() {
        let rule = "## A\n\na\n";
        for (has, want) in [
            (&["GEMINI.md"][..], "GEMINI.md"),
            (&["AGENTS.md"][..], "AGENTS.md"),
            (&["GEMINI.md", "AGENTS.md"][..], "GEMINI.md"),
            (&[][..], "GEMINI.md"),
        ] {
            let tmp = Tmp::new("ro-agy");
            let home = tmp.home();
            let l = tmp.global();
            put(&home.join(".claude/CLAUDE.md"), rule);
            for name in has {
                put(&home.join(".gemini").join(name), "## Else\n\ne\n");
            }
            // An empty file is not where the rules are.
            put(&home.join(".gemini/config/GEMINI.md"), "\n");
            let draft = apply(&l, &set("A", "antigravity", true));
            let step = steps(&draft)[0];
            assert!(
                step.starts_with(&format!("~/.gemini/{want}")),
                "{has:?}: {step}"
            );
        }
    }

    #[test]
    fn opencode_gets_its_own_file_as_a_full_copy_first() {
        let tmp = Tmp::new("ro-oc");
        let home = tmp.home();
        let l = tmp.global();
        let claude = "intro\n@RTK.md\n\n## A\n\na\n\n## B\n\nb\n";
        let claude_md = home.join(".claude/CLAUDE.md");
        let own = home.join(".config/opencode/AGENTS.md");
        put(&claude_md, claude);
        assert_eq!(row_states(&l, "A"), ["on", "off", "on", "off", "off"]);

        // A rule for both: Claude Code's file is all it takes.
        let draft = apply(&l, &put_rule("C", "c", &["opencode", "claude"]));
        assert_eq!(steps(&draft), ["~/.claude/CLAUDE.md: add \"C\""]);
        assert!(!own.exists());
        let claude = read(&claude_md);

        // Taking one away from OpenCode alone: its own file first, a copy of
        // all it read until now, and the change is made there.
        let draft = apply(&l, &set("A", "opencode", false));
        assert_eq!(
            steps(&draft),
            ["~/.config/opencode/AGENTS.md (new, a copy of ~/.claude/CLAUDE.md): remove \"A\""]
        );
        assert_eq!(draft.warnings.len(), 1, "{:?}", draft.warnings);
        assert!(draft.warnings[0].contains("its own file"));
        assert_eq!(read(&own), claude.replace("## A\n\na\n\n", ""));
        assert_eq!(read(&claude_md), claude);
        assert_eq!(row_states(&l, "A"), ["on", "off", "off", "off", "off"]);
        assert_eq!(row_states(&l, "B"), ["on", "off", "on", "off", "off"]);

        // From here on it is an agent like the others.
        let draft = apply(&l, &set("A", "opencode", true));
        assert_eq!(steps(&draft), ["~/.config/opencode/AGENTS.md: add \"A\""]);
        assert!(draft.gentle && draft.warnings.is_empty());
    }

    #[test]
    fn a_rule_for_opencode_alone_does_not_touch_claude_codes_file() {
        let tmp = Tmp::new("ro-oc2");
        let home = tmp.home();
        let l = tmp.global();
        let claude_md = home.join(".claude/CLAUDE.md");
        put(&claude_md, "## A\n\na\n");
        put(&home.join(".codex/AGENTS.md"), "## A\n\na\n");
        let draft = apply(&l, &put_rule("New", "n", &["opencode"]));
        assert_eq!(
            steps(&draft),
            ["~/.config/opencode/AGENTS.md (new, a copy of ~/.claude/CLAUDE.md): add \"New\""]
        );
        assert_eq!(
            read(&home.join(".config/opencode/AGENTS.md")),
            "## A\n\na\n\n## New\n\nn\n"
        );
        assert_eq!(read(&claude_md), "## A\n\na\n");
        // No word about other rules: the copy holds them all.
        assert_eq!(draft.warnings.len(), 1);

        // Taken from Claude Code while OpenCode reads its file: both lose it,
        // and the plan says so.
        let tmp = Tmp::new("ro-oc3");
        let home = tmp.home();
        let l = tmp.global();
        put(&home.join(".claude/CLAUDE.md"), "## A\n\na\n");
        put(&home.join(".codex/AGENTS.md"), "## A\n\na\n");
        let draft = apply(&l, &set("A", "claude", false));
        assert_eq!(draft.before & !draft.after, CLAUDE | super::super::OPENCODE);
        assert!(!home.join(".config/opencode/AGENTS.md").exists());
    }

    #[test]
    fn a_click_never_removes_the_last_copy() {
        let tmp = Tmp::new("ro-last");
        let home = tmp.home();
        let l = tmp.global();
        let codex_md = home.join(".codex/AGENTS.md");
        put(&codex_md, "## A\n\na\n\n## B\n\nb\n");
        let why = blocked(&l, &set("A", "codex", false));
        assert!(
            why.contains("only place") && why.contains("Delete"),
            "{why}"
        );
        assert_eq!(read(&codex_md), "## A\n\na\n\n## B\n\nb\n");

        let draft = apply(&l, &Intent::RuleDelete { title: "A".into() });
        assert_eq!(steps(&draft), ["~/.codex/AGENTS.md: remove \"A\""]);
        assert_eq!((draft.after, draft.ok), (0, Some("Delete")));
        assert_eq!(read(&codex_md), "## B\n\nb\n");
        // Gone: asking again says so, and a click on it does nothing.
        let gone = Intent::RuleDelete { title: "A".into() };
        assert_eq!(blocked(&l, &gone), GONE);
        assert_eq!(blocked(&l, &set("A", "claude", true)), GONE);
        assert!(plan(&l, &set("A", "codex", false)).unwrap().ops.is_empty());
    }

    #[test]
    fn an_active_codex_override_is_never_written() {
        let tmp = Tmp::new("ro-over");
        let home = tmp.home();
        let l = tmp.global();
        put(&home.join(".claude/CLAUDE.md"), "## A\n\na\n");
        put(&home.join(".config/opencode/AGENTS.md"), "");
        let over = home.join(".codex/AGENTS.override.md");
        put(&over, "## A\n\na\n");
        for intent in [
            set("A", "codex", false),
            set("A", "codex", true),
            put_rule("New", "n", &["codex"]),
        ] {
            assert!(blocked(&l, &intent).contains("AGENTS.override.md"));
        }
        // Delete takes the rule from the files it may change and says which
        // copy stays.
        let draft = apply(&l, &Intent::RuleDelete { title: "A".into() });
        assert_eq!(steps(&draft), ["~/.claude/CLAUDE.md: remove \"A\""]);
        assert!(draft.warnings[0].contains("stays"), "{:?}", draft.warnings);
        assert_eq!((draft.after, read(&over).as_str()), (CODEX, "## A\n\na\n"));
        // Only the override is left: nothing to do from here.
        let again = Intent::RuleDelete { title: "A".into() };
        assert!(blocked(&l, &again).contains("not changed from here"));
    }

    #[test]
    fn one_text_can_be_given_to_everyone_who_has_the_rule() {
        let tmp = Tmp::new("ro-keep");
        let home = tmp.home();
        let l = tmp.global();
        let claude_md = home.join(".claude/CLAUDE.md");
        let codex_md = home.join(".codex/AGENTS.md");
        put(&claude_md, "## A\r\n\r\none\r\n\r\n## Z\r\n\r\nz\r\n");
        put(&codex_md, "## a\n\ntwo\n");
        put(&home.join(".config/opencode/AGENTS.md"), "");
        assert_eq!(row_states(&l, "A"), ["on", "differs", "off", "off", "off"]);

        // The two texts, as files to compare.
        let (main, other) = (mark_of(&l, "A", 0), mark_of(&l, "A", 1));
        let (left, right) = diff_files(&l, "A", &main, &other).unwrap();
        assert!(left.ends_with("A - 1 (Claude Code).md"), "{left}");
        assert!(right.ends_with("A - 2 (Codex).md"), "{right}");
        assert_eq!(
            (read(Path::new(&left)), read(Path::new(&right))),
            ("one\n".into(), "two\n".into())
        );
        assert_eq!(
            diff_files(&l, "A", &main, "no-such").unwrap_err(),
            ops::CHANGED
        );
        clear_diffs(&l);
        assert!(!Path::new(&left).exists());

        // Codex's text wins. The other file keeps its heading as written,
        // its line endings and its other section.
        let draft = apply(
            &l,
            &Intent::RuleKeep {
                title: "A".into(),
                text: other,
            },
        );
        assert_eq!(
            steps(&draft),
            ["~/.claude/CLAUDE.md: replace the text of \"A\""]
        );
        assert_eq!(read(&claude_md), "## A\r\n\r\ntwo\r\n\r\n## Z\r\n\r\nz\r\n");
        assert_eq!(read(&codex_md), "## a\n\ntwo\n");
        assert_eq!(row_states(&l, "A"), ["on", "on", "off", "off", "off"]);

        // An edit goes to every agent that is named, where each has the rule.
        let draft = apply(&l, &put_rule("A", "three\n\nmore", &["claude", "codex"]));
        assert_eq!(draft.ops.len(), 2);
        assert_eq!(read(&codex_md), "## a\n\nthree\n\nmore\n");
        assert!(read(&claude_md).starts_with("## A\r\n\r\nthree\r\n\r\nmore\r\n\r\n## Z"));
    }

    #[test]
    fn what_was_typed_is_checked_before_any_file_is() {
        let tmp = Tmp::new("ro-typed");
        let l = tmp.global();
        for (title, body, agents) in [
            ("", "text", &["claude"][..]),
            ("T", "", &["claude"][..]),
            ("T", "a\n## Split\nb", &["claude"][..]),
            ("T ##", "text", &["claude"][..]),
        ] {
            assert!(
                plan(&l, &put_rule(title, body, agents)).is_err(),
                "{title:?} {body:?}"
            );
        }
        assert!(blocked(&l, &put_rule("T", "text", &[])).contains("at least one"));
        assert_eq!(
            blocked(&l, &put_rule("T", "text", &["nobody"])),
            "No such agent."
        );
        assert!(plan(&l, &set("T", "nobody", true)).is_err());

        // A title that is in one file twice: which one is meant is not known.
        put(&tmp.home().join(".claude/CLAUDE.md"), "## T\na\n## T\nb\n");
        assert!(blocked(&l, &set("T", "codex", true)).contains("twice"));
    }

    #[test]
    fn warnings_for_what_other_agents_do_not_understand_or_cannot_hold() {
        let tmp = Tmp::new("ro-warn");
        let home = tmp.home();
        let l = tmp.global();
        put(&home.join(".config/opencode/AGENTS.md"), "");
        // An import line means something to Claude Code only.
        let body = "See @docs/style.md first.\n\n`@not/this.one` is code.";
        let draft = apply(&l, &put_rule("Imports", body, &["claude"]));
        assert!(draft.warnings.is_empty(), "{:?}", draft.warnings);
        let draft = apply(&l, &set("Imports", "codex", true));
        assert!(draft.warnings[0].contains("Only Claude Code"));
        assert!(!draft.gentle || !draft.warnings.is_empty());
        assert!(!has_import("mail me@example.com or ask @someone"));

        // A file that grows past what its agent reads.
        let big = "x".repeat(CODEX_LIMIT - 200);
        put(
            &home.join(".codex/AGENTS.md"),
            &format!("## Big\n\n{big}\n"),
        );
        let draft = apply(&l, &put_rule("More", &"y".repeat(400), &["codex"]));
        assert!(draft.warnings[0].contains("32 KiB"), "{:?}", draft.warnings);
        // Past it already: said by the table's note, not again by each plan.
        let draft = apply(&l, &put_rule("Again", "z", &["codex"]));
        assert!(draft.warnings.is_empty());
    }

    #[test]
    fn a_plan_is_good_only_while_the_files_are_as_it_saw_them() {
        let tmp = Tmp::new("ro-stale");
        let home = tmp.home();
        let l = tmp.global();
        put(&home.join(".claude/CLAUDE.md"), "## A\n\na\n");
        put(&home.join(".config/opencode/AGENTS.md"), "");
        let intent = set("A", "codex", true);
        let token = plan(&l, &intent).unwrap().token();
        assert_eq!(plan(&l, &intent).unwrap().token(), token);
        // The file the text comes from changed.
        put(&home.join(".claude/CLAUDE.md"), "## A\n\nb\n");
        let token2 = plan(&l, &intent).unwrap().token();
        assert_ne!(token2, token);
        // A file that was only looked at appeared.
        put(&home.join(".codex/AGENTS.override.md"), "");
        assert_ne!(plan(&l, &intent).unwrap().token(), token2);
    }

    #[test]
    fn in_a_project_a_new_rule_goes_to_agents_md() {
        let tmp = Tmp::new("ro-proj");
        let l = tmp.project();
        let root = tmp.0.join("proj");
        std::fs::create_dir_all(&root).unwrap();
        let agents_md = root.join("AGENTS.md");
        let claude_md = root.join("CLAUDE.md");
        let all: Mask = 0b11111;

        // No instruction file yet: AGENTS.md is read by all five.
        let draft = apply(&l, &put_rule("First", "one", &["claude", "codex"]));
        assert_eq!(draft.ops.len(), 1);
        assert!(steps(&draft)[0].ends_with("AGENTS.md (new): add \"First\""));
        assert_eq!((draft.before, draft.after), (0, all));
        assert_eq!(read(&agents_md), "## First\n\none\n");

        // With a CLAUDE.md, Claude Code needs the line that pulls AGENTS.md
        // in. It is a step of the plan, not something done on the side.
        std::fs::remove_file(&agents_md).unwrap();
        put(&claude_md, "# Project\n\n## Old\n\nold\n");
        let draft = apply(&l, &put_rule("First", "one", &["claude", "codex"]));
        let said = steps(&draft);
        assert_eq!(said.len(), 2);
        assert!(said[0].ends_with("AGENTS.md (new): add \"First\""));
        assert!(said[1].ends_with("CLAUDE.md: add the line @AGENTS.md"));
        assert_eq!(
            read(&claude_md),
            "@AGENTS.md\n\n# Project\n\n## Old\n\nold\n"
        );
        assert_eq!(draft.after, all);
        // OpenCode read CLAUDE.md only for want of an AGENTS.md.
        assert_eq!(
            draft.warnings,
            ["OpenCode no longer reads the rule \"Old\"."]
        );

        // The line is not added twice.
        let draft = apply(&l, &put_rule("Second", "two", &["claude"]));
        assert_eq!(draft.ops.len(), 1);
        assert_eq!(read(&claude_md).matches("@AGENTS.md").count(), 1);
        assert_eq!(read(&agents_md), "## First\n\none\n\n## Second\n\ntwo\n");

        // Asked for Codex alone, the rule is still for every reader of the
        // file: the plan names them, so it is not done without a question.
        let draft = plan(&l, &put_rule("Third", "three", &["codex"])).unwrap();
        assert_eq!(draft.after, all);
    }

    #[test]
    fn claude_codes_file_in_its_own_folder_gets_the_line_with_the_way_up() {
        let tmp = Tmp::new("ro-proj2");
        let l = tmp.project();
        let root = tmp.0.join("proj");
        put(&root.join(".claude/CLAUDE.md"), "---\nx: 1\n---\nText\n");
        let draft = apply(&l, &put_rule("R", "r", &["claude"]));
        assert_eq!(draft.ops.len(), 2);
        assert_eq!(
            read(&root.join(".claude/CLAUDE.md")),
            "---\nx: 1\n---\n@../AGENTS.md\n\nText\n"
        );

        assert_eq!(add_line("", "@AGENTS.md"), "@AGENTS.md\n");
        assert_eq!(
            add_line("\u{feff}a\r\n", "@AGENTS.md"),
            "\u{feff}@AGENTS.md\r\n\r\na\r\n"
        );
        assert_eq!(add_line("\n# T\n", "@AGENTS.md"), "@AGENTS.md\n\n# T\n");
        // A first "---" that is never closed is text, not frontmatter: the
        // line goes above it, and the rules below stay rules.
        let new = add_line("---\n\n## A\na\n", "@AGENTS.md");
        assert_eq!(new, "@AGENTS.md\n\n---\n\n## A\na\n");
        assert_eq!(sections::parse(&new).sections.len(), 1);
    }

    #[test]
    fn a_rule_of_claude_md_moves_to_agents_md_when_another_agent_gets_it() {
        let tmp = Tmp::new("ro-move");
        let l = tmp.project();
        let root = tmp.0.join("proj");
        let claude_md = root.join("CLAUDE.md");
        let agents_md = root.join("AGENTS.md");
        put(&claude_md, "## Style\n\ntext\n\n## Mine\n\nm\n");
        // Claude Code, OpenCode (for want of an AGENTS.md) and Copilot CLI.
        assert_eq!(row_states(&l, "Style"), ["on", "off", "on", "on", "off"]);

        let draft = apply(&l, &set("Style", "codex", true));
        let said = steps(&draft);
        assert!(
            said[0].ends_with("AGENTS.md (new): add \"Style\""),
            "{said:?}"
        );
        assert!(
            said[1].ends_with("CLAUDE.md: add the line @AGENTS.md, remove \"Style\""),
            "{said:?}"
        );
        assert_eq!(read(&agents_md), "## Style\n\ntext\n");
        assert_eq!(read(&claude_md), "@AGENTS.md\n\n## Mine\n\nm\n");
        // Everyone reads it, and nobody twice.
        assert_eq!(row_states(&l, "Style"), ["on"; 5]);
        assert!(!draft.gentle);
        assert_eq!(
            draft.warnings,
            ["OpenCode no longer reads the rule \"Mine\"."]
        );

        // A copy with another text is not moved: which text is right is the
        // user's call.
        put(&claude_md, "## Tone\n\nmine\n");
        put(&agents_md, "## Other\n\no\n");
        let draft = apply(&l, &put_rule("Tone", "theirs", &["codex"]));
        assert_eq!(draft.ops.len(), 1);
        assert_eq!(read(&claude_md), "## Tone\n\nmine\n");
        assert_eq!(row_states(&l, "Tone")[..2], ["differs", "on"]);
    }

    #[test]
    fn agents_md_is_one_file_for_all_its_readers() {
        let tmp = Tmp::new("ro-shared");
        let l = tmp.project();
        let root = tmp.0.join("proj");
        let agents_md = root.join("AGENTS.md");
        put(&agents_md, "## A\n\na\n\n## B\n\nb\n");
        let why = blocked(&l, &set("A", "codex", false));
        assert!(why.contains("only place") && why.contains("Codex"), "{why}");
        assert!(
            why.contains("cannot be taken away from one of them"),
            "{why}"
        );

        // With a copy elsewhere it can be taken out of AGENTS.md, and the
        // plan names everyone who loses it.
        put(&root.join("CLAUDE.md"), "## A\n\na\n");
        let draft = apply(&l, &set("A", "codex", false));
        assert_eq!(draft.ok, Some("Remove"));
        let lost = draft.before & !draft.after;
        assert_eq!(lost, CODEX | super::super::OPENCODE | ANTIGRAVITY);
        assert_eq!(read(&agents_md), "## B\n\nb\n");
    }

    #[test]
    fn the_note_about_agents_md_can_be_put_right() {
        let tmp = Tmp::new("ro-link");
        let l = tmp.project();
        let root = tmp.0.join("proj");
        put(&root.join("AGENTS.md"), "## A\n\na\n\n## B\n\nb\n");
        put(&root.join("CLAUDE.local.md"), "local\n");
        let scan = super::super::scan(&l, None, &|_| false);
        assert!(scan.notes.iter().any(|n| n.fix == Some("link_agents_md")));

        let draft = apply(&l, &Intent::RuleLinkAgentsMd);
        let said = steps(&draft);
        assert!(
            said[0].ends_with("CLAUDE.local.md: add the line @AGENTS.md"),
            "{said:?}"
        );
        assert_eq!(
            draft.warnings,
            ["Claude Code starts to read 2 other rules (\"A\", \"B\")."]
        );
        assert_eq!(read(&root.join("CLAUDE.local.md")), "@AGENTS.md\n\nlocal\n");
        let scan = super::super::scan(&l, None, &|_| false);
        assert!(scan.notes.iter().all(|n| n.fix.is_none()));
        assert!(blocked(&l, &Intent::RuleLinkAgentsMd).contains("already"));
        // Not a thing for the user's own files.
        assert!(blocked(&tmp.global(), &Intent::RuleLinkAgentsMd).contains("project"));
    }

    #[test]
    fn intents_are_read_from_what_the_tab_sends() {
        let read = |json: &str| serde_json::from_str::<Intent>(json).unwrap();
        assert!(matches!(
            read(r#"{"do":"rule_set","title":"A","agent":"codex","on":true}"#),
            Intent::RuleSet {
                text: None,
                on: true,
                ..
            }
        ));
        assert!(matches!(
            read(r#"{"do":"rule_keep","title":"A","text":"0f"}"#),
            Intent::RuleKeep { .. }
        ));
        assert!(matches!(
            read(r#"{"do":"rule_put","title":"A","body":"b","agents":["claude"]}"#),
            Intent::RulePut { .. }
        ));
        assert!(matches!(
            read(r#"{"do":"rule_delete","title":"A"}"#),
            Intent::RuleDelete { .. }
        ));
        assert!(matches!(
            read(r#"{"do":"rule_link_agents_md"}"#),
            Intent::RuleLinkAgentsMd
        ));
        assert_eq!(some_rules(&[]), None);
        assert_eq!(
            some_rules(&["a", "b", "c", "d", "e"]).unwrap(),
            "5 other rules (\"a\", \"b\", \"c\" and 2 more)"
        );
        assert_eq!(listed(&["a", "b", "c"]), "a, b and c");
    }

    #[test]
    fn a_text_is_picked_by_what_it_says_not_by_its_place_in_the_row() {
        let tmp = Tmp::new("ro-mark");
        let home = tmp.home();
        let l = tmp.global();
        let claude_md = home.join(".claude/CLAUDE.md");
        let codex_md = home.join(".codex/AGENTS.md");
        let copilot_md = home.join(".copilot/copilot-instructions.md");
        put(&claude_md, "## A\n\none\n");
        put(&codex_md, "## A\n\ntwo\n");
        put(&home.join(".config/opencode/AGENTS.md"), "");
        // The table on screen: "one" is the main text, "two" is the other.
        let two = mark_of(&l, "A", 1);
        // Meanwhile another file gets "two", which makes it the main text.
        put(&copilot_md, "## A\n\ntwo\n");
        assert_eq!(mark_of(&l, "A", 0), two);
        // "Keep this text" on Codex's place still means "two".
        let keep = Intent::RuleKeep {
            title: "A".into(),
            text: two.clone(),
        };
        apply(&l, &keep);
        assert_eq!(read(&claude_md), "## A\n\ntwo\n");
        assert_eq!(read(&codex_md), "## A\n\ntwo\n");

        // A text that is no longer there is not replaced by a guess.
        put(&codex_md, "## A\n\nthree\n");
        let one = Intent::RuleKeep {
            title: "A".into(),
            text: rules::mark("one"),
        };
        assert_eq!(plan(&l, &one).err().unwrap(), ops::CHANGED);
        let add = Intent::RuleSet {
            title: "A".into(),
            agent: "antigravity".into(),
            on: true,
            text: Some(rules::mark("one")),
        };
        assert_eq!(plan(&l, &add).err().unwrap(), ops::CHANGED);
        // The text that was clicked is the one that is copied.
        let add = Intent::RuleSet {
            title: "A".into(),
            agent: "antigravity".into(),
            on: true,
            text: Some(rules::mark("three")),
        };
        apply(&l, &add);
        assert_eq!(read(&home.join(".gemini/GEMINI.md")), "## A\n\nthree\n");
    }

    #[test]
    fn two_agents_whose_files_are_one_file_share_its_rules() {
        let tmp = Tmp::new("ro-link1");
        let home = tmp.home();
        let l = tmp.global();
        let claude_md = home.join(".claude/CLAUDE.md");
        let text = "## A\n\na\n\n## B\n\nb\n";
        put(&claude_md, text);
        std::fs::create_dir_all(home.join(".codex")).unwrap();
        link(
            Path::new("../.claude/CLAUDE.md"),
            &home.join(".codex/AGENTS.md"),
        );
        put(&home.join(".config/opencode/AGENTS.md"), "");
        assert_eq!(row_states(&l, "A"), ["on", "on", "off", "off", "off"]);

        // Taking it from Codex alone cannot be done: it is Claude Code's too.
        let why = blocked(&l, &set("A", "codex", false));
        assert!(why.contains("Claude Code and Codex read it there"), "{why}");
        assert_eq!(read(&claude_md), text);

        // A rule that Codex gets is one that Claude Code gets: the plan says
        // so, names the link, and is not carried out without a question.
        put(
            &home.join(".copilot/copilot-instructions.md"),
            "## R\n\nr\n",
        );
        let draft = apply(&l, &set("R", "codex", true));
        assert_eq!(
            steps(&draft),
            ["~/.codex/AGENTS.md (a link to ~/.claude/CLAUDE.md): add \"R\""]
        );
        assert_eq!(draft.after & !draft.before, CLAUDE | CODEX);
        assert_eq!(read(&claude_md), format!("{text}\n## R\n\nr\n"));
        assert!(home.join(".codex/AGENTS.md").is_symlink());
        // For both at once it is one step, not two writes of one file.
        let draft = apply(&l, &put_rule("New", "n", &["claude", "codex"]));
        assert_eq!(draft.ops.len(), 1);
        assert_eq!(read(&claude_md).matches("## New").count(), 1);
    }

    #[test]
    fn a_claude_md_that_is_a_link_to_agents_md_needs_no_import_line() {
        let tmp = Tmp::new("ro-link2");
        let l = tmp.project();
        let root = tmp.0.join("proj");
        let agents_md = root.join("AGENTS.md");
        let copilot_md = root.join(".github/copilot-instructions.md");
        put(&agents_md, "## A\n\na\n");
        link(Path::new("AGENTS.md"), &root.join("CLAUDE.md"));
        put(&copilot_md, "## R\n\ntext\n");
        assert_eq!(row_states(&l, "A"), ["on"; 5]);
        assert!(blocked(&l, &Intent::RuleLinkAgentsMd).contains("already"));

        // R moves to the shared file. Nothing is written over it, and no
        // line that would make the file include itself.
        let draft = apply(&l, &set("R", "claude", true));
        assert_eq!(draft.ops.len(), 2, "{:?}", steps(&draft));
        assert_eq!(read(&agents_md), "## A\n\na\n\n## R\n\ntext\n");
        assert_eq!(read(&copilot_md), "");
        assert_eq!(row_states(&l, "R"), ["on"; 5]);

        let draft = apply(&l, &put_rule("New", "n", &["claude", "codex", "copilot"]));
        assert_eq!(draft.ops.len(), 1);
        assert!(read(&agents_md).ends_with("## New\n\nn\n"));
        assert!(!read(&agents_md).contains('@'));
    }

    #[test]
    fn a_file_that_loses_a_rule_is_written_after_the_file_that_gets_it() {
        let tmp = Tmp::new("ro-order");
        let l = tmp.project();
        let root = tmp.0.join("proj");
        put(&root.join("CLAUDE.md"), "## A\n\nold\n\n## Z\n\nz\n");
        let intent = put_rule("A", "new", &["claude", "codex"]);
        let draft = plan(&l, &intent).unwrap();
        let said = steps(&draft);
        assert!(said[0].ends_with("AGENTS.md (new): add \"A\""), "{said:?}");
        assert!(
            said[1].contains("CLAUDE.md: ") && said[1].ends_with("remove \"A\""),
            "{said:?}"
        );

        // A link that leads nowhere is said before anything is written.
        link(Path::new("gone.md"), &root.join("AGENTS.md"));
        let why = blocked(&l, &intent);
        assert!(why.contains("leads nowhere"), "{why}");
        assert_eq!(read(&root.join("CLAUDE.md")), "## A\n\nold\n\n## Z\n\nz\n");
    }

    #[test]
    fn a_mark_at_the_start_of_a_file_is_not_in_the_way() {
        let tmp = Tmp::new("ro-bom");
        let l = tmp.project();
        let root = tmp.0.join("proj");
        put(&root.join("AGENTS.md"), "\u{feff}## A\n\na\n\n## B\n\nb\n");
        put(&root.join("CLAUDE.md"), "\u{feff}# P\n\ntext\n");
        apply(&l, &Intent::RuleLinkAgentsMd);
        assert_eq!(
            read(&root.join("CLAUDE.md")),
            "\u{feff}@AGENTS.md\n\n# P\n\ntext\n"
        );
        assert_eq!(row_states(&l, "A"), ["on"; 5]);
        put(&root.join("GEMINI.md"), "## A\n\na\n");
        apply(&l, &set("A", "codex", false));
        assert_eq!(read(&root.join("AGENTS.md")), "\u{feff}## B\n\nb\n");
    }

    #[test]
    fn a_text_is_written_the_way_it_was_typed() {
        let tmp = Tmp::new("ro-typed2");
        let home = tmp.home();
        let l = tmp.global();
        put(&home.join(".config/opencode/AGENTS.md"), "");
        // Two spaces at a line's end are a line break in Markdown.
        let body = "line one  \nline two\n\n```\ncode   \n```";
        apply(
            &l,
            &put_rule("Breaks", &format!("\n{body}\n\n"), &["claude"]),
        );
        let claude_md = home.join(".claude/CLAUDE.md");
        assert_eq!(read(&claude_md), format!("## Breaks\n\n{body}\n"));
        // The copy for another agent is the same text, and the two count as
        // one text.
        apply(&l, &set("Breaks", "codex", true));
        assert_eq!(read(&home.join(".codex/AGENTS.md")), read(&claude_md));
        assert_eq!(row_states(&l, "Breaks")[..2], ["on", "on"]);
        let scan = super::super::scan(&l, None, &|_| false);
        assert_eq!(find(&scan.rules, "Breaks").body.as_deref(), Some(body));

        // The last rule of a file goes without the line before it changing.
        let codex_md = home.join(".codex/AGENTS.md");
        put(&codex_md, "## One\n\nfirst line  \n\n## Breaks\n\nx\n");
        apply(&l, &set("Breaks", "codex", false));
        assert_eq!(read(&codex_md), "## One\n\nfirst line  \n");
    }

    #[test]
    fn a_heading_inside_a_comment_is_not_a_rule() {
        let tmp = Tmp::new("ro-html");
        let home = tmp.home();
        let l = tmp.global();
        let claude_md = home.join(".claude/CLAUDE.md");
        let style = "Use plain words.\n\n<!--\n## Draft\n\nNot ready yet.\n-->";
        put(
            &claude_md,
            &format!("## Style\n\n{style}\n\n## Tests\n\nRun them.\n"),
        );
        put(&home.join(".config/opencode/AGENTS.md"), "");
        let scan = super::super::scan(&l, None, &|_| false);
        let names: Vec<&str> = scan.rules.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, ["Style", "Tests"]);
        assert_eq!(blocked(&l, &set("Draft", "codex", true)), GONE);
        // The comment is part of the rule it sits in, and goes with it whole.
        apply(&l, &set("Style", "codex", true));
        assert_eq!(
            read(&home.join(".codex/AGENTS.md")),
            format!("## Style\n\n{style}\n")
        );
        let gone = Intent::RuleDelete {
            title: "Style".into(),
        };
        apply(&l, &gone);
        assert_eq!(read(&claude_md), "## Tests\n\nRun them.\n");
    }
}
