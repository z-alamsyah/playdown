//! Rules: the `##` sections of each agent's instruction file. A row is one
//! section title; a cell says whether that agent reads a file holding it.

use super::sections::{self, norm_body, norm_title, trim_body};
use super::{
    bit, cell, clip, main_variant, named, read_text, renumber, show, Extra, Layout, Mask, Note,
    Place, Row, AGENTS, ANTIGRAVITY, CLAUDE, CODEX, COPILOT, OPENCODE,
};
use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Component, Path, PathBuf};

/// Larger files are shown as "not managed": nobody writes rules that long by
/// hand, and reading them on every scan is not worth it.
const MAX_FILE: u64 = 512 * 1024;
/// Codex stops adding instruction files at this total (its default for
/// `project_doc_max_bytes`).
const CODEX_LIMIT: u64 = 32 * 1024;
/// Antigravity's limit for one rule file.
const ANTIGRAVITY_LIMIT: u64 = 24_000;
const MAX_DESCRIPTION: usize = 160;

// Column positions, for notes and locks.
pub(super) const CLAUDE_AT: usize = 0;
pub(super) const CODEX_AT: usize = 1;
pub(super) const OPENCODE_AT: usize = 2;
const COPILOT_AT: usize = 3;
const ANTIGRAVITY_AT: usize = 4;

pub(super) struct Rules {
    pub rows: Vec<Row>,
    /// Per agent: why its rules cannot be changed from here.
    pub locked: [Option<String>; 5],
}

/// The file `path` leads to. Two paths that are links to one file are one
/// file here: what is written through one is read through the other. For a
/// file that is not there yet, the folder above it is followed.
pub(super) fn real(path: &Path) -> PathBuf {
    if let Ok(real) = path.canonicalize() {
        return real;
    }
    match (path.parent(), path.file_name()) {
        (Some(dir), Some(name)) => real(dir).join(name),
        _ => path.to_path_buf(),
    }
}

/// The files as the one asking sees them. A scan sees the disk. A plan sees
/// the disk with the texts its own steps would write laid over it, so "who
/// reads what afterwards" is worked out by the same code as "who reads what
/// now". It also remembers every path that was looked at: a plan is only
/// good while those are as they were.
#[derive(Default)]
pub(super) struct View {
    /// By the file a path leads to (`real`).
    over: HashMap<PathBuf, String>,
    seen: RefCell<BTreeSet<PathBuf>>,
}

impl View {
    /// The text a step would leave in the file `path` leads to.
    fn laid_over(&self, path: &Path) -> Option<&String> {
        self.seen.borrow_mut().insert(path.to_path_buf());
        match self.over.is_empty() {
            true => None,
            false => self.over.get(&real(path)),
        }
    }

    /// Ok(None) = no such file. Err = there is one, but it cannot be handled.
    pub(super) fn text(&self, path: &Path) -> Result<Option<String>, &'static str> {
        match self.laid_over(path) {
            Some(text) => Ok(Some(text.clone())),
            None => read_text(path, MAX_FILE),
        }
    }

    pub(super) fn is_file(&self, path: &Path) -> bool {
        self.laid_over(path).is_some() || path.is_file()
    }

    fn exists(&self, path: &Path) -> bool {
        self.laid_over(path).is_some() || path.exists()
    }

    pub(super) fn has_text(&self, path: &Path) -> bool {
        let text = |b: &[u8]| b.iter().any(|c| !c.is_ascii_whitespace());
        match self.laid_over(path) {
            Some(t) => text(t.as_bytes()),
            None => std::fs::read(path).is_ok_and(|b| text(&b)),
        }
    }

    pub(super) fn size(&self, path: &Path) -> u64 {
        match self.laid_over(path) {
            Some(t) => t.len() as u64,
            None => std::fs::metadata(path).map(|m| m.len()).unwrap_or(0),
        }
    }

    /// What a step of the plan would leave at `path`.
    pub(super) fn set(&mut self, path: &Path, text: String) {
        self.over.insert(real(path), text);
    }

    pub(super) fn written(&self, path: &Path) -> Option<&String> {
        self.over.get(&real(path))
    }

    /// Every path that was looked at, in a fixed order.
    pub(super) fn seen(&self) -> Vec<PathBuf> {
        self.seen.borrow().iter().cloned().collect()
    }
}

/// The instruction files of one scope, and who reads each.
#[derive(Default)]
pub(super) struct Files {
    /// Each file once, by the first path it was named with, and its readers.
    pub list: Vec<(PathBuf, Mask)>,
    /// The file each entry of `list` leads to: what makes two paths one file.
    reals: Vec<PathBuf>,
    pub locked: [Option<String>; 5],
    /// OpenCode has no file of its own here and reads Claude Code's.
    pub opencode_via_claude: bool,
}

impl Files {
    fn add(&mut self, path: PathBuf, readers: Mask) {
        let real = real(&path);
        match self.reals.iter().position(|r| *r == real) {
            Some(at) => self.list[at].1 |= readers,
            None => {
                self.list.push((path, readers));
                self.reals.push(real);
            }
        }
    }

    pub(super) fn read_by(&self, path: &Path, agent: Mask) -> bool {
        self.readers(path) & agent != 0
    }

    pub(super) fn readers(&self, path: &Path) -> Mask {
        let real = real(path);
        self.reals
            .iter()
            .position(|r| *r == real)
            .map_or(0, |at| self.list[at].1)
    }
}

/// Who reads which file in this scope, as `view` sees the files.
pub(super) fn files(l: &Layout, view: &View, notes: &mut Vec<Note>) -> Files {
    let mut files = Files::default();
    match &l.root {
        None => global(l, view, &mut files, notes),
        Some(r) => project(l, r, view, &mut files, notes),
    }
    files
}

/// The file a new section for this agent is written to, or why there is
/// none. In a project that is always AGENTS.md.
pub(super) fn write_target(
    l: &Layout,
    view: &View,
    files: &Files,
    agent: usize,
) -> Result<PathBuf, String> {
    if let Some(why) = &files.locked[agent] {
        return Err(why.clone());
    }
    if let Some(r) = &l.root {
        return Ok(r.join("AGENTS.md"));
    }
    Ok(match agent {
        CLAUDE_AT => l.claude.join("CLAUDE.md"),
        CODEX_AT => l.codex.join("AGENTS.md"),
        OPENCODE_AT => l.opencode.join("AGENTS.md"),
        COPILOT_AT => l.copilot.join("copilot-instructions.md"),
        // Antigravity joins its files: the first of the two main ones that
        // has text is where its rules already live.
        _ => ["GEMINI.md", "AGENTS.md"]
            .iter()
            .map(|name| l.gemini.join(name))
            .find(|f| view.has_text(f))
            .unwrap_or_else(|| l.gemini.join("GEMINI.md")),
    })
}

/// Claude Code's own instruction files in a project, in the order it is
/// asked which one gets the `@AGENTS.md` line.
pub(super) fn claude_files(r: &Path) -> [PathBuf; 3] {
    [
        r.join("CLAUDE.md"),
        r.join(".claude/CLAUDE.md"),
        r.join("CLAUDE.local.md"),
    ]
}

fn note(agent: usize, text: impl Into<String>) -> Note {
    Note {
        kind: "rules",
        agent: Some(AGENTS[agent].id),
        text: text.into(),
        fix: None,
    }
}

/// The file OpenCode reads in the user's folders for want of one of its
/// own: `~/.claude/CLAUDE.md` (opencode.ai/docs/rules, 2026-12-22).
pub(super) fn opencode_fallback(l: &Layout, view: &View) -> Option<PathBuf> {
    if l.root.is_some() {
        return None;
    }
    let fallback = l.home.join(".claude/CLAUDE.md");
    (!view.exists(&l.opencode.join("AGENTS.md")) && view.is_file(&fallback)).then_some(fallback)
}

/// Codex reads `AGENTS.override.md` instead of `AGENTS.md` whenever the
/// override has text (learn.chatgpt.com/docs/agent-configuration/agents-md,
/// checked 2026-12-22). Returns the file it reads.
fn codex(dir: &Path, view: &View, files: &mut Files, notes: &mut Vec<Note>) -> PathBuf {
    let over = dir.join("AGENTS.override.md");
    let read = if view.has_text(&over) {
        files.locked[CODEX_AT] = Some(
            "Codex reads AGENTS.override.md here and ignores AGENTS.md. Empty or remove the override to manage Codex rules."
                .to_string(),
        );
        notes.push(note(
            CODEX_AT,
            "Codex reads AGENTS.override.md here, not AGENTS.md.",
        ));
        over
    } else {
        dir.join("AGENTS.md")
    };
    files.add(read.clone(), CODEX);
    read
}

fn global(l: &Layout, view: &View, files: &mut Files, notes: &mut Vec<Note>) {
    // Claude Code: code.claude.com/docs/en/memory (2026-12-22).
    let claude_md = l.claude.join("CLAUDE.md");
    files.add(claude_md.clone(), CLAUDE);

    let codex_md = codex(&l.codex, view, files, notes);
    if view.size(&codex_md) > CODEX_LIMIT {
        notes.push(note(
            CODEX_AT,
            "Codex's rule file is larger than its default limit of 32 KiB: the end may not be read.",
        ));
    }

    // OpenCode: its own file, and only when that file does not exist,
    // `~/.claude/CLAUDE.md`.
    if let Some(fallback) = opencode_fallback(l, view) {
        files.opencode_via_claude = real(&fallback) == real(&claude_md);
        notes.push(note(
            OPENCODE_AT,
            "OpenCode has no rule file of its own: it reads Claude Code's (~/.claude/CLAUDE.md).",
        ));
        files.add(fallback, OPENCODE);
    } else {
        files.add(l.opencode.join("AGENTS.md"), OPENCODE);
    }

    // Copilot CLI: docs.github.com/en/copilot/how-tos/copilot-cli
    // /customize-copilot/add-custom-instructions (2026-12-22).
    files.add(l.copilot.join("copilot-instructions.md"), COPILOT);

    // Antigravity reads all four and joins them (antigravity.google/docs
    // /rules, 2026-12-22).
    for name in [
        "GEMINI.md",
        "AGENTS.md",
        "config/GEMINI.md",
        "config/AGENTS.md",
    ] {
        files.add(l.gemini.join(name), ANTIGRAVITY);
    }
}

fn project(l: &Layout, r: &Path, view: &View, files: &mut Files, notes: &mut Vec<Note>) {
    // Claude Code: code.claude.com/docs/en/memory (2026-12-22). AGENTS.md is
    // read only when there is no CLAUDE.md here or above, when a CLAUDE.md
    // imports it, or when the user's settings ask for both.
    let own = claude_files(r);
    for f in &own {
        files.add(f.clone(), CLAUDE);
    }
    let agents_md = r.join("AGENTS.md");
    let has_claude_md = own.iter().any(|f| view.is_file(f))
        || r.ancestors().skip(1).any(|a| claude_md_in(l, view, a));
    let both = reads_both_setting(view, &l.claude);
    for target in [agents_md.clone(), r.join(".claude/AGENTS.md")] {
        if !has_claude_md || both || own.iter().any(|f| imports(view, f, &target, &l.home)) {
            files.add(target, CLAUDE);
        }
    }
    if view.is_file(&agents_md) && !files.read_by(&agents_md, CLAUDE) {
        notes.push(Note {
            fix: Some("link_agents_md"),
            ..note(
                CLAUDE_AT,
                "Claude Code does not read AGENTS.md in this project: there is a CLAUDE.md and it has no @AGENTS.md line.",
            )
        });
    }

    // Codex joins the user's file and the project's, up to one size limit.
    let codex_md = codex(r, view, files, notes);
    let user_md = [
        l.codex.join("AGENTS.override.md"),
        l.codex.join("AGENTS.md"),
    ];
    let user_size = user_md
        .iter()
        .find(|f| view.has_text(f))
        .map_or(0, |f| view.size(f));
    if user_size + view.size(&codex_md) > CODEX_LIMIT {
        notes.push(note(
            CODEX_AT,
            "Codex's rule files (yours plus this project's) are larger than its default limit of 32 KiB: the end may not be read.",
        ));
    }

    // OpenCode: AGENTS.md, and CLAUDE.md only in a folder without one
    // (opencode.ai/docs/rules, 2026-12-22).
    if view.exists(&agents_md) {
        files.add(agents_md.clone(), OPENCODE);
    } else if view.is_file(&own[0]) {
        files.opencode_via_claude = true;
        notes.push(note(
            OPENCODE_AT,
            "OpenCode reads CLAUDE.md in this project because there is no AGENTS.md.",
        ));
        files.add(own[0].clone(), OPENCODE);
    }

    // Copilot CLI reads all of these and joins them.
    for name in [
        ".github/copilot-instructions.md",
        "AGENTS.md",
        "CLAUDE.md",
        ".claude/CLAUDE.md",
        "GEMINI.md",
    ] {
        files.add(r.join(name), COPILOT);
    }
    for name in [
        "AGENTS.md",
        "GEMINI.md",
        ".agents/AGENTS.md",
        ".agents/GEMINI.md",
    ] {
        files.add(r.join(name), ANTIGRAVITY);
    }
}

/// A CLAUDE.md that Claude Code would load for a session started in or
/// below `dir`, not counting the user's own file.
fn claude_md_in(l: &Layout, view: &View, dir: &Path) -> bool {
    claude_files(dir)
        .iter()
        .any(|f| view.is_file(f) && !l.user_claude_md.contains(f))
}

/// The user asked Claude Code to load AGENTS.md next to CLAUDE.md. The
/// second id is the name the setting had before Claude Code 2.1.285.
fn reads_both_setting(view: &View, claude: &Path) -> bool {
    let Ok(Some(text)) = view.text(&claude.join("settings.json")) else {
        return false;
    };
    let Ok(json) = serde_json::from_str::<serde_json::Value>(&text) else {
        return false;
    };
    ["cc-plugin-agents-md@builtin", "agents-md@builtin"]
        .iter()
        .any(|id| {
            json.pointer(&format!("/pluginConfigs/{id}/options/instructionFiles"))
                .and_then(|v| v.as_str())
                == Some("claude-md-and-agents-md")
        })
}

/// Whether `file` pulls in `target` with an `@path` import. Imports are
/// relative to the file that holds them and do not count inside code.
fn imports(view: &View, file: &Path, target: &Path, home: &Path) -> bool {
    let Ok(Some(text)) = view.text(file) else {
        return false;
    };
    let dir = file.parent().unwrap_or(Path::new(""));
    let target = real(target);
    sections::plain_lines(&text).iter().any(|line| {
        // Every second piece between backticks is inline code.
        line.split('`')
            .step_by(2)
            .flat_map(str::split_whitespace)
            .any(|word| {
                let Some(path) = word.strip_prefix('@').filter(|p| !p.is_empty()) else {
                    return false;
                };
                let full = match path.strip_prefix("~/") {
                    Some(rest) => home.join(rest),
                    None => dir.join(path),
                };
                real(&tidy(&full)) == target
            })
    })
}

/// Resolve `.` and `..` by name only (the file may not exist).
fn tidy(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out
}

/// Rule files kept as many small files. The agents read them; this table
/// only says that they are there.
fn split_rule_folders(l: &Layout) -> Vec<(usize, PathBuf, &'static str, u32)> {
    match &l.root {
        None => vec![
            (CLAUDE_AT, l.claude.join("rules"), ".md", 8),
            (
                COPILOT_AT,
                l.copilot.join("instructions"),
                ".instructions.md",
                8,
            ),
            (ANTIGRAVITY_AT, l.gemini.join("config/rules"), ".md", 1),
        ],
        Some(r) => vec![
            (CLAUDE_AT, r.join(".claude/rules"), ".md", 8),
            (
                COPILOT_AT,
                r.join(".github/instructions"),
                ".instructions.md",
                8,
            ),
            (ANTIGRAVITY_AT, r.join(".agents/rules"), ".md", 8),
        ],
    }
}

fn count_files(dir: &Path, suffix: &str, depth: u32) -> usize {
    crate::chat::skills::entries(dir)
        .iter()
        .map(|p| {
            if p.is_dir() {
                if depth > 1 {
                    count_files(p, suffix, depth - 1)
                } else {
                    0
                }
            } else {
                usize::from(p.to_string_lossy().ends_with(suffix))
            }
        })
        .sum()
}

/// One section title across all files.
pub(super) struct Entry {
    /// The title without its case and spacing: what rows are matched by.
    pub key: String,
    pub title: String,
    /// Normalized text, text as written, and who reads a file holding it.
    pub versions: Vec<(String, String, Mask)>,
    /// File, heading line, version.
    pub places: Vec<(PathBuf, usize, usize)>,
    /// A file that has this title twice.
    pub twice_in: Option<PathBuf>,
}

impl Entry {
    /// Everyone who reads a file that holds this title.
    pub(super) fn readers(&self) -> Mask {
        self.versions.iter().fold(0, |m, v| m | v.2)
    }

    /// The version shown as the row's own, by its place in `versions`.
    pub(super) fn main(&self) -> usize {
        let holders: Vec<Mask> = self.versions.iter().map(|v| v.2).collect();
        main_variant(&holders)
    }
}

/// Every rule of one scope, in the order the files hold them.
pub(super) struct Table {
    pub files: Files,
    pub entries: Vec<Entry>,
    /// Agents with a file whose sections could not be read: for them "not
    /// there" is not known.
    pub unsure: Mask,
}

pub(super) fn table(
    l: &Layout,
    view: &View,
    notes: &mut Vec<Note>,
    extras: &mut Vec<Extra>,
) -> Table {
    let files = files(l, view, notes);
    let mut order: Vec<String> = Vec::new();
    let mut entries: HashMap<String, Entry> = HashMap::new();
    let mut unsure: Mask = 0;
    for (path, readers) in &files.list {
        let text = match view.text(path) {
            Ok(Some(text)) => text,
            Ok(None) => continue,
            Err(why) => {
                unsure |= readers;
                extras.push(unmanaged(l, path, why));
                continue;
            }
        };
        if readers & ANTIGRAVITY != 0 && text.len() as u64 > ANTIGRAVITY_LIMIT {
            notes.push(note(
                ANTIGRAVITY_AT,
                format!(
                    "{} is larger than Antigravity's limit of 24,000 bytes for one rule file.",
                    named(l, path)
                ),
            ));
        }
        let parsed = sections::parse(&text);
        if let Some(why) = parsed.unmanaged {
            unsure |= readers;
            extras.push(unmanaged(l, path, why));
            continue;
        }
        if parsed.outside > 0 {
            extras.push(Extra {
                kind: "rules",
                agent: None,
                text: format!(
                    "{}: {} line{} outside the ## sections (not shown as rules).",
                    named(l, path),
                    parsed.outside,
                    if parsed.outside == 1 { "" } else { "s" }
                ),
                path: show(path),
            });
        }
        let mut here: HashSet<String> = HashSet::new();
        for s in &parsed.sections {
            let key = norm_title(&s.title);
            let entry = entries.entry(key.clone()).or_insert_with(|| {
                order.push(key.clone());
                Entry {
                    key: key.clone(),
                    title: s.title.clone(),
                    versions: Vec::new(),
                    places: Vec::new(),
                    twice_in: None,
                }
            });
            if !here.insert(key) {
                entry.twice_in = Some(path.clone());
            }
            let body = &text[s.body.clone()];
            let norm = norm_body(body);
            let v = entry
                .versions
                .iter()
                .position(|v| v.0 == norm)
                .unwrap_or_else(|| {
                    entry.versions.push((norm, body.to_string(), 0));
                    entry.versions.len() - 1
                });
            entry.versions[v].2 |= readers;
            entry.places.push((path.clone(), s.line, v));
        }
    }

    Table {
        entries: order.iter().filter_map(|key| entries.remove(key)).collect(),
        files,
        unsure,
    }
}

pub(super) fn scan(l: &Layout, notes: &mut Vec<Note>, extras: &mut Vec<Extra>) -> Rules {
    let Table {
        files,
        entries,
        unsure,
    } = table(l, &View::default(), notes, extras);

    for (agent, dir, suffix, depth) in split_rule_folders(l) {
        let n = count_files(&dir, suffix, depth);
        if n > 0 {
            extras.push(Extra {
                kind: "rules",
                agent: Some(AGENTS[agent].id),
                text: format!(
                    "{n} separate rule file{} that {} also reads (not managed here).",
                    if n == 1 { "" } else { "s" },
                    AGENTS[agent].name
                ),
                path: show(&dir),
            });
        }
    }

    let rows = entries
        .into_iter()
        .map(|e| row(l, e, &files, unsure))
        .collect();
    Rules {
        rows,
        locked: files.locked,
    }
}

/// A name for one text of a rule: a change that picks a text ("keep this
/// one") says which by this, so that a text which changed since the table
/// was read is never taken for it.
pub(super) fn mark(norm: &str) -> String {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    norm.hash(&mut h);
    format!("{:016x}", h.finish())
}

fn unmanaged(l: &Layout, path: &Path, why: &str) -> Extra {
    Extra {
        kind: "rules",
        agent: None,
        text: format!("{} is not managed here: {why}.", named(l, path)),
        path: show(path),
    }
}

fn row(l: &Layout, e: Entry, files: &Files, unsure: Mask) -> Row {
    let holders: Vec<Mask> = e.versions.iter().map(|v| v.2).collect();
    let main = e.main();
    let cells = (0..AGENTS.len())
        .map(|a| {
            let on = holders[main] & bit(a) != 0;
            let other = holders
                .iter()
                .enumerate()
                .any(|(i, h)| i != main && h & bit(a) != 0);
            let mut c = cell(on, other, unsure & bit(a) != 0);
            if a == OPENCODE_AT && files.opencode_via_claude && (on || other) {
                c.via = Some("claude");
            }
            c.locked = files.locked[a].clone();
            c
        })
        .collect();
    let text = trim_body(&e.versions[main].1);
    Row {
        id: e.key,
        name: e.title,
        description: clip(
            text.lines()
                .find(|l| !l.trim().is_empty())
                .unwrap_or("")
                .trim(),
            MAX_DESCRIPTION,
        ),
        cells,
        places: e
            .places
            .iter()
            .map(|(path, line, v)| Place {
                path: show(path),
                link_to: path
                    .symlink_metadata()
                    .is_ok_and(|m| m.file_type().is_symlink())
                    .then(|| show(&real(path))),
                variant: renumber(*v, main),
                line: Some(*line),
                mark: Some(mark(&e.versions[*v].0)),
                ..Place::default()
            })
            .collect(),
        source: None,
        read_only: e
            .twice_in
            .map(|p| format!("This title appears twice in {}.", named(l, &p))),
        body: Some(text),
    }
}

#[cfg(test)]
mod tests {
    use super::super::testutil::*;
    use super::*;

    fn scan_of(l: &Layout) -> (Rules, Vec<Note>, Vec<Extra>) {
        let (mut notes, mut extras) = (Vec::new(), Vec::new());
        let rules = scan(l, &mut notes, &mut extras);
        (rules, notes, extras)
    }

    fn has_note(notes: &[Note], agent: &str, part: &str) -> bool {
        notes
            .iter()
            .any(|n| n.agent == Some(agent) && n.text.contains(part))
    }

    #[test]
    fn global_rules_across_the_five_files() {
        let tmp = Tmp::new("ru-global");
        let home = tmp.home();
        put(
            &home.join(".claude/CLAUDE.md"),
            "@RTK.md\n\n# Global rules\n\n## Punctuation\n- Plain dash only.\n\n## Emoji\n- None.\n",
        );
        put(
            &home.join(".codex/AGENTS.md"),
            "## punctuation\n\n- Plain dash only.   \n",
        );
        put(
            &home.join(".config/opencode/AGENTS.md"),
            "## Emoji\n- Sometimes.\n",
        );
        put(
            &home.join(".copilot/copilot-instructions.md"),
            "## Emoji\n- None.\n",
        );
        put(&home.join(".gemini/GEMINI.md"), "");
        put(
            &home.join(".gemini/config/AGENTS.md"),
            "## Punctuation\n- Plain dash only.\n",
        );

        let (rules, notes, extras) = scan_of(&tmp.global());
        let names: Vec<&str> = rules.rows.iter().map(|r| r.name.as_str()).collect();
        // File order, then section order; titles match whatever their case.
        assert_eq!(names, ["Punctuation", "Emoji"]);
        let p = find(&rules.rows, "Punctuation");
        assert_eq!(states(p), ["on", "on", "off", "off", "on"]);
        assert_eq!(p.body.as_deref(), Some("- Plain dash only."));
        assert_eq!(p.description, "- Plain dash only.");
        assert_eq!(p.places.len(), 3);
        assert_eq!(p.places[0].line, Some(5));
        // Two agents hold "None.", one holds another text.
        let e = find(&rules.rows, "Emoji");
        assert_eq!(states(e), ["on", "off", "differs", "on", "off"]);
        assert!(e
            .cells
            .iter()
            .all(|c| c.via.is_none() && c.locked.is_none()));
        assert!(notes.is_empty());
        // "@RTK.md" and "# Global rules" are outside the sections.
        assert_eq!(extras.len(), 1);
        assert!(extras[0]
            .text
            .starts_with("~/.claude/CLAUDE.md: 2 lines outside"));
    }

    #[test]
    fn opencode_falls_back_to_claude_codes_file() {
        let tmp = Tmp::new("ru-fallback");
        let home = tmp.home();
        put(&home.join(".claude/CLAUDE.md"), "## Style\n- Short.\n");

        let (rules, notes, _) = scan_of(&tmp.global());
        let style = find(&rules.rows, "Style");
        assert_eq!(states(style), ["on", "off", "on", "off", "off"]);
        assert_eq!(style.cells[2].via, Some("claude"));
        assert!(has_note(&notes, "opencode", "no rule file of its own"));

        // Its own file, even an empty one, ends the fallback.
        put(&home.join(".config/opencode/AGENTS.md"), "");
        let (rules, notes, _) = scan_of(&tmp.global());
        let style = find(&rules.rows, "Style");
        assert_eq!(states(style), ["on", "off", "off", "off", "off"]);
        assert!(style.cells[2].via.is_none() && notes.is_empty());
    }

    #[test]
    fn a_codex_override_wins_and_locks_the_column() {
        let tmp = Tmp::new("ru-override");
        let home = tmp.home();
        put(&home.join(".codex/AGENTS.md"), "## Normal\n- a\n");
        // An override with only blank space does not count.
        put(&home.join(".codex/AGENTS.override.md"), "  \n");
        let (rules, notes, _) = scan_of(&tmp.global());
        assert_eq!(
            states(find(&rules.rows, "Normal")),
            ["off", "on", "off", "off", "off"]
        );
        assert!(rules.locked[1].is_none() && notes.is_empty());

        put(
            &home.join(".codex/AGENTS.override.md"),
            "## Temporary\n- b\n",
        );
        let (rules, notes, _) = scan_of(&tmp.global());
        let names: Vec<&str> = rules.rows.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, ["Temporary"]);
        assert!(rules.locked[1]
            .as_deref()
            .unwrap()
            .contains("AGENTS.override.md"));
        assert!(rules.rows[0].cells[1].locked.is_some() && rules.rows[0].cells[0].locked.is_none());
        assert!(has_note(&notes, "codex", "AGENTS.override.md"));
    }

    #[test]
    fn files_that_cannot_be_managed_make_their_cells_unknown() {
        let tmp = Tmp::new("ru-unmanaged");
        let home = tmp.home();
        put(
            &home.join(".claude/CLAUDE.md"),
            "Rules\n=====\n\n## Style\n- a\n",
        );
        put(
            &home.join(".codex/AGENTS.md"),
            "## Style\n- a\n## Twice\n- 1\n## twice\n- 2\n",
        );
        std::fs::create_dir_all(home.join(".copilot")).unwrap();
        std::fs::write(
            home.join(".copilot/copilot-instructions.md"),
            [b'#', 0xff, 0xfe],
        )
        .unwrap();

        let (rules, _, extras) = scan_of(&tmp.global());
        // Claude Code (and OpenCode, which reads its file) and Copilot CLI
        // may or may not have it.
        assert_eq!(
            states(find(&rules.rows, "Style")),
            ["unknown", "on", "unknown", "unknown", "off"]
        );
        assert!(extras.iter().any(|e| e
            .text
            .starts_with("~/.claude/CLAUDE.md is not managed here: it uses underlined headings")));
        assert!(extras.iter().any(|e| e.text.starts_with(
            "~/.copilot/copilot-instructions.md is not managed here: it is not UTF-8"
        )));
        // A title that appears twice in one file is shown, not managed.
        let twice = find(&rules.rows, "Twice");
        assert!(twice
            .read_only
            .as_deref()
            .unwrap()
            .contains("twice in ~/.codex/AGENTS.md"));
        assert_eq!(twice.places.len(), 2);
        assert!(find(&rules.rows, "Style").read_only.is_none());
    }

    #[test]
    fn two_project_files_with_one_name_are_told_apart() {
        let tmp = Tmp::new("ru-names");
        let root = tmp.0.join("proj");
        put(&root.join("CLAUDE.md"), "intro\n\n## A\na\n");
        put(&root.join(".claude/CLAUDE.md"), "intro\n\n## B\nb\n");
        let (_, _, extras) = scan_of(&tmp.project());
        let said: Vec<&str> = extras.iter().map(|e| e.text.as_str()).collect();
        assert_eq!(said.len(), 2, "{said:?}");
        assert!(said[0].starts_with("CLAUDE.md: 1 line outside"), "{said:?}");
        assert!(
            said[1].starts_with(".claude/CLAUDE.md: 1 line outside"),
            "{said:?}"
        );
    }

    #[test]
    fn size_limits_and_split_rule_folders() {
        let tmp = Tmp::new("ru-limits");
        let home = tmp.home();
        put(
            &home.join(".codex/AGENTS.md"),
            &format!("## Big\n{}\n", "x".repeat(33_000)),
        );
        put(
            &home.join(".gemini/GEMINI.md"),
            &format!("## Big\n{}\n", "y".repeat(24_500)),
        );
        put(
            &home.join(".gemini/config/GEMINI.md"),
            &format!("## Other\n{}\n", "z".repeat(24_500)),
        );
        put(
            &home.join(".claude/rules/go.md"),
            "---\npaths: '**/*.go'\n---\ntext\n",
        );
        put(&home.join(".claude/rules/deep/ts.md"), "text\n");
        put(&home.join(".claude/rules/notes.txt"), "not a rule\n");
        put(
            &home.join(".copilot/instructions/a.instructions.md"),
            "text\n",
        );
        put(&home.join(".copilot/instructions/readme.md"), "not one\n");

        let (_, notes, extras) = scan_of(&tmp.global());
        assert!(has_note(&notes, "codex", "32 KiB"));
        // Two files with one name: each note says which file it is about.
        let big: Vec<&str> = notes
            .iter()
            .filter(|n| n.text.contains("Antigravity's limit"))
            .map(|n| n.text.as_str())
            .collect();
        assert_eq!(big.len(), 2, "{big:?}");
        assert!(big[0].starts_with("~/.gemini/GEMINI.md is larger"));
        assert!(big[1].starts_with("~/.gemini/config/GEMINI.md is larger"));
        let of = |agent: &str| {
            extras
                .iter()
                .find(|e| e.agent == Some(agent))
                .map(|e| e.text.as_str())
        };
        assert!(of("claude").unwrap().starts_with("2 separate rule files"));
        assert!(of("copilot").unwrap().starts_with("1 separate rule file "));
        assert!(of("antigravity").is_none());
    }

    #[test]
    fn project_without_claude_md_shares_agents_md_with_everyone() {
        let tmp = Tmp::new("ru-proj1");
        let root = tmp.0.join("proj");
        put(&root.join("AGENTS.md"), "## Build\n- pnpm build\n");
        // The user's own CLAUDE.md is above the project but is not a
        // project file.
        put(&tmp.home().join(".claude/CLAUDE.md"), "## Mine\n- x\n");
        let l = Layout::new(&tmp.home(), &tmp.0.join("own"), Some(&root), &|_| None);
        let (rules, notes, _) = scan_of(&l);
        assert_eq!(rules.rows.len(), 1);
        assert_eq!(
            states(find(&rules.rows, "Build")),
            ["on", "on", "on", "on", "on"]
        );
        assert!(notes.is_empty());
    }

    #[test]
    fn project_with_claude_md_needs_an_import_or_the_setting() {
        let tmp = Tmp::new("ru-proj2");
        let root = tmp.0.join("proj");
        put(&root.join("AGENTS.md"), "## Build\n- pnpm build\n");
        put(
            &root.join("CLAUDE.md"),
            "## Claude only\n- x\n\n```\n@AGENTS.md\n```\nSee `@AGENTS.md`.\n",
        );
        let l = tmp.project();

        // An import inside code does not count.
        let (rules, notes, _) = scan_of(&l);
        assert_eq!(
            states(find(&rules.rows, "Build")),
            ["off", "on", "on", "on", "on"]
        );
        // Copilot CLI reads CLAUDE.md in a project; OpenCode does not while
        // AGENTS.md exists.
        assert_eq!(
            states(find(&rules.rows, "Claude only")),
            ["on", "off", "off", "on", "off"]
        );
        assert!(has_note(&notes, "claude", "does not read AGENTS.md"));

        // With the import line.
        put(
            &root.join("CLAUDE.md"),
            "@AGENTS.md\n\n## Claude only\n- x\n",
        );
        let (rules, notes, _) = scan_of(&l);
        assert_eq!(
            states(find(&rules.rows, "Build")),
            ["on", "on", "on", "on", "on"]
        );
        assert!(notes.is_empty());

        // Without it, but with the user's setting.
        put(&root.join("CLAUDE.md"), "## Claude only\n- x\n");
        put(
            &tmp.home().join(".claude/settings.json"),
            r#"{"pluginConfigs":{"cc-plugin-agents-md@builtin":{"options":{"instructionFiles":"claude-md-and-agents-md"}}}}"#,
        );
        let (rules, _, _) = scan_of(&l);
        assert_eq!(
            states(find(&rules.rows, "Build")),
            ["on", "on", "on", "on", "on"]
        );
    }

    #[test]
    fn a_claude_md_above_the_project_counts() {
        let tmp = Tmp::new("ru-proj3");
        let root = tmp.0.join("work/proj");
        put(&root.join("AGENTS.md"), "## Build\n- x\n");
        put(&tmp.0.join("work/CLAUDE.md"), "## Team\n- y\n");
        let l = Layout::new(&tmp.home(), &tmp.0.join("own"), Some(&root), &|_| None);
        let (rules, notes, _) = scan_of(&l);
        // Only the project's own files are rows.
        assert_eq!(rules.rows.len(), 1);
        assert_eq!(
            states(find(&rules.rows, "Build")),
            ["off", "on", "on", "on", "on"]
        );
        assert!(has_note(&notes, "claude", "does not read AGENTS.md"));

        // An import from `.claude/CLAUDE.md` is relative to that folder.
        put(&root.join(".claude/CLAUDE.md"), "@../AGENTS.md\n");
        let (rules, _, _) = scan_of(&l);
        assert_eq!(states(find(&rules.rows, "Build"))[0], "on");
    }

    #[test]
    fn project_opencode_reads_claude_md_only_without_agents_md() {
        let tmp = Tmp::new("ru-proj4");
        let root = tmp.0.join("proj");
        put(&root.join("CLAUDE.md"), "## Style\n- a\n");
        put(&root.join("GEMINI.md"), "## Style\n- a\n");
        let (rules, notes, _) = scan_of(&tmp.project());
        let style = find(&rules.rows, "Style");
        assert_eq!(states(style), ["on", "off", "on", "on", "on"]);
        assert_eq!(style.cells[2].via, Some("claude"));
        assert!(has_note(&notes, "opencode", "no AGENTS.md"));
    }

    #[test]
    fn tidy_resolves_dots() {
        assert_eq!(tidy(Path::new("/a/b/../c/./d.md")), Path::new("/a/c/d.md"));
        assert_eq!(
            tidy(Path::new("/a/.claude/../AGENTS.md")),
            Path::new("/a/AGENTS.md")
        );
    }
}
