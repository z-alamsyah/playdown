//! Skills: `<folder>/<name>/SKILL.md`, the same format for every agent. What
//! differs is which folders each agent looks in.

use super::{
    bit, cell, clip, main_variant, renumber, show, Cell, Layout, Mask, Note, Place, Row, Source,
    AGENTS, ANTIGRAVITY, CLAUDE, CODEX, COPILOT, OPENCODE,
};
use crate::chat::skills::{about, entries, installed};
use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};

const MAX_SKILLS: usize = 500;
/// Frontmatter sits at the top; no need to read whole files.
const HEAD_BYTES: u64 = 4096;
const MAX_DESCRIPTION: usize = 300;
/// Two copies are compared byte by byte up to this total size. Above it, the
/// same file names and sizes count as the same content.
const MAX_COMPARE: u64 = 8 * 1024 * 1024;
const MAX_FILES: usize = 5000;
const MAX_DEPTH: u32 = 12;

/// A folder that holds skills, and who reads it.
pub(super) struct Dir {
    pub(super) path: PathBuf,
    pub(super) readers: Mask,
    /// Agents that may or may not read it: the docs do not say.
    pub(super) maybe: Mask,
}

/// The folder map. The first entry is the shared folder: when copies differ,
/// its version is the row's main one. The second is Claude Code's own. These
/// two are the only folders a change writes to.
pub(super) fn dirs(l: &Layout) -> Vec<Dir> {
    let dir = |path: PathBuf, readers: Mask| Dir {
        path,
        readers,
        maybe: 0,
    };
    if let Some(r) = &l.root {
        return vec![
            // Codex: learn.chatgpt.com/docs/build-skills. OpenCode:
            // opencode.ai/docs/skills. Copilot CLI: docs.github.com/en/copilot
            // /how-tos/copilot-cli/customize-copilot/add-skills. Antigravity:
            // antigravity.google/docs/skills. All checked 2026-12-22.
            dir(
                r.join(".agents/skills"),
                CODEX | OPENCODE | COPILOT | ANTIGRAVITY,
            ),
            // Claude Code: code.claude.com/docs/en/skills. OpenCode and
            // Copilot CLI list this folder as well.
            dir(r.join(".claude/skills"), CLAUDE | OPENCODE | COPILOT),
            dir(r.join(".opencode/skills"), OPENCODE),
            dir(r.join(".github/skills"), COPILOT),
            // The older name, still read (antigravity.google/docs/skills,
            // checked 2026-12-23).
            dir(r.join(".agent/skills"), ANTIGRAVITY),
        ];
    }
    // OpenCode reads `~/.claude/skills` by that name, wherever
    // CLAUDE_CONFIG_DIR points Claude Code itself.
    let default_claude = l.home.join(".claude/skills");
    let claude = l.claude.join("skills");
    let mut out = vec![
        dir(
            l.shared.join("skills"),
            CODEX | OPENCODE | COPILOT | ANTIGRAVITY,
        ),
        dir(
            claude.clone(),
            if claude == default_claude {
                CLAUDE | OPENCODE
            } else {
                CLAUDE
            },
        ),
        dir(l.opencode.join("skills"), OPENCODE),
        dir(l.copilot.join("skills"), COPILOT),
        // Antigravity: the config folder for every product; the next two
        // for the CLI; the last one is the older IDE folder.
        dir(l.gemini.join("config/skills"), ANTIGRAVITY),
        dir(l.gemini.join("antigravity-cli/skills"), ANTIGRAVITY),
        dir(l.gemini.join("skills"), ANTIGRAVITY),
        dir(l.gemini.join("antigravity/skills"), ANTIGRAVITY),
        // Codex's earlier folder. Its docs no longer name it and do not say
        // it is gone, so the cell says "unknown", never "yes".
        Dir {
            path: l.codex.join("skills"),
            readers: 0,
            maybe: CODEX,
        },
    ];
    if claude != default_claude {
        out.push(dir(default_claude, OPENCODE));
    }
    out
}

/// One skill folder (or link to one) found in a `Dir`.
pub(super) struct Found {
    pub(super) dir: usize,
    pub(super) path: PathBuf,
    /// The real folder. None = a link whose target is gone.
    pub(super) real: Option<PathBuf>,
    pub(super) link: bool,
}

/// What `path` in folder `dir` is, when it is a skill. Not one: a plain file,
/// a folder without SKILL.md, or a link to one of those. A link to nothing is
/// kept, to be reported.
fn found(dir: usize, path: PathBuf) -> Option<Found> {
    let meta = std::fs::symlink_metadata(&path).ok()?;
    let link = meta.file_type().is_symlink();
    let target = path.canonicalize().ok();
    let real = target.clone().filter(|t| t.join("SKILL.md").is_file());
    if real.is_none() && (!link || target.is_some()) {
        return None;
    }
    Some(Found {
        dir,
        path,
        real,
        link,
    })
}

/// Every copy of one skill, in the order of the folder map.
pub(super) fn copies(dirs: &[Dir], name: &str) -> Vec<Found> {
    dirs.iter()
        .enumerate()
        .filter_map(|(d, dir)| found(d, dir.path.join(name)))
        .collect()
}

/// Which version each copy holds: 0 is the main one, None a link to nothing.
/// Two links to one folder, or two folders with the same files, are one
/// version. Also: how many versions there are, and the main one's folder.
pub(super) fn variants(
    copies: &[Found],
    dirs: &[Dir],
) -> (Vec<Option<usize>>, usize, Option<PathBuf>) {
    let mut versions: Vec<&Path> = Vec::new();
    let raw: Vec<Option<usize>> = copies
        .iter()
        .map(|c| {
            let real = c.real.as_deref()?;
            let at = versions
                .iter()
                .position(|v| *v == real || same_content(v, real));
            Some(at.unwrap_or_else(|| {
                versions.push(real);
                versions.len() - 1
            }))
        })
        .collect();
    let mut holders = vec![0 as Mask; versions.len()];
    for (c, v) in copies.iter().zip(&raw) {
        if let Some(v) = v {
            holders[*v] |= dirs[c.dir].readers;
        }
    }
    // The shared folder's version is the main one; without it, the version
    // most agents read.
    let shared = copies
        .iter()
        .zip(&raw)
        .find(|(c, _)| c.dir == 0)
        .and_then(|(_, v)| *v);
    let main = shared.unwrap_or_else(|| main_variant(&holders));
    (
        raw.iter().map(|v| v.map(|v| renumber(v, main))).collect(),
        versions.len(),
        versions.get(main).map(|v| v.to_path_buf()),
    )
}

pub(super) fn scan(l: &Layout, notes: &mut Vec<Note>) -> Vec<Row> {
    let dirs = dirs(l);
    let mut by_name: BTreeMap<String, Vec<Found>> = BTreeMap::new();
    for (d, dir) in dirs.iter().enumerate() {
        for path in entries(&dir.path) {
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            // `synced` belongs to Claude Code's account sync (handled below).
            if name.starts_with('.') || name == "synced" {
                continue;
            }
            let name = name.to_string();
            if let Some(copy) = found(d, path) {
                by_name.entry(name).or_default().push(copy);
            }
        }
    }

    let lock = if l.root.is_none() {
        skills_cli_lock(&l.shared)
    } else {
        None
    };
    let mut rows: Vec<Row> = by_name
        .into_iter()
        .take(MAX_SKILLS)
        .map(|(name, copies)| row(name, &copies, &dirs, lock.as_ref(), notes))
        .collect();
    // Installed from a repository here: that says more than the CLI's file.
    let origins = super::repo::origins(l);
    let root = l.root.as_deref().map(show);
    for row in &mut rows {
        let from = origins
            .iter()
            .find(|o| o.root == root && o.name == row.name);
        if let Some(origin) = from {
            row.source = Some(Source {
                kind: "repo",
                label: origin.source.clone(),
            });
        }
    }
    if l.root.is_none() {
        rows.extend(claude_owned(l));
        rows.truncate(MAX_SKILLS);
    }
    rows
}

fn row(
    name: String,
    copies: &[Found],
    dirs: &[Dir],
    lock: Option<&serde_json::Value>,
    notes: &mut Vec<Note>,
) -> Row {
    let (variant, versions, main) = variants(copies, dirs);
    let reads = |agent: usize, want_main: bool| {
        copies.iter().zip(&variant).any(|(c, v)| {
            v.is_some_and(|v| (v == 0) == want_main) && dirs[c.dir].readers & bit(agent) != 0
        })
    };
    let maybe = |agent: usize| {
        copies
            .iter()
            .any(|c| c.real.is_some() && dirs[c.dir].maybe & bit(agent) != 0)
    };
    let cells = (0..AGENTS.len())
        .map(|a| cell(reads(a, true), reads(a, false), maybe(a)))
        .collect();

    for c in copies.iter().filter(|c| c.real.is_none()) {
        notes.push(Note {
            kind: "skills",
            agent: None,
            text: format!(
                "{name}: the link at {} points to a folder that is gone.",
                show(&c.path)
            ),
            fix: None,
        });
    }
    if versions > 1 {
        notes.push(Note {
            kind: "skills",
            agent: None,
            text: format!("{name}: {versions} copies with different content."),
            fix: None,
        });
    }

    let places = copies
        .iter()
        .zip(&variant)
        .map(|(c, v)| Place {
            path: show(&c.path),
            link_to: c.real.as_deref().filter(|_| c.link).map(show),
            broken: c.real.is_none(),
            variant: v.unwrap_or(0),
            ..Place::default()
        })
        .collect();
    let in_shared = copies.iter().any(|c| c.dir == 0);
    let source = lock
        .filter(|_| in_shared)
        .and_then(|l| l.get(&name)?.get("source")?.as_str())
        .map(|s| Source {
            kind: "skills-cli",
            label: s.to_string(),
        });
    Row {
        description: main.as_deref().map(description).unwrap_or_default(),
        id: name.clone(),
        name,
        cells,
        places,
        source,
        ..Row::default()
    }
}

pub(super) fn description(skill: &Path) -> String {
    let mut bytes = Vec::new();
    if let Ok(f) = std::fs::File::open(skill.join("SKILL.md")) {
        let _ = f.take(HEAD_BYTES).read_to_end(&mut bytes);
    }
    let (_, description) = about(&String::from_utf8_lossy(&bytes));
    clip(&description.unwrap_or_default(), MAX_DESCRIPTION)
}

/// The `skills` table of the lock file that the `skills` CLI keeps, so a row
/// can say where a skill came from. Read only; another version of the file
/// is ignored.
fn skills_cli_lock(shared: &Path) -> Option<serde_json::Value> {
    let text = std::fs::read_to_string(shared.join(".skill-lock.json")).ok()?;
    let mut json: serde_json::Value = serde_json::from_str(&text).ok()?;
    (json.get("version")?.as_u64()? == 3).then(|| json["skills"].take())
}

/// Skills that Claude Code manages itself: the ones synced from the claude.ai
/// account and the ones that came with a plugin. Shown, never changed.
pub(super) fn claude_owned(l: &Layout) -> Vec<Row> {
    let only_claude = || -> Vec<Cell> {
        (0..AGENTS.len())
            .map(|a| cell(a == 0, false, false))
            .collect()
    };
    let visible = |p: &PathBuf| {
        p.file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| !n.starts_with('.'))
    };
    let mut rows: Vec<Row> = Vec::new();
    let mut add = |id: String, dir: &Path, kind: &'static str, label: &str, why: String| {
        let Some(name) = dir.file_name().and_then(|n| n.to_str()) else {
            return;
        };
        if !dir.join("SKILL.md").is_file() || rows.iter().any(|r| r.id == id) {
            return;
        }
        rows.push(Row {
            id,
            name: name.to_string(),
            description: description(dir),
            cells: only_claude(),
            places: vec![Place {
                path: show(dir),
                ..Place::default()
            }],
            source: Some(Source {
                kind,
                label: label.to_string(),
            }),
            read_only: Some(why),
            body: None,
        });
    };

    // `synced/<account folder>/<name>/SKILL.md`. Not in the docs: this is the
    // layout seen on disk (2026-12-22). Any other shape yields nothing.
    for account in entries(&l.claude.join("skills/synced"))
        .iter()
        .filter(|p| visible(p))
    {
        for dir in entries(account).iter().filter(|p| visible(p)) {
            let name = dir
                .file_name()
                .map(|n| n.to_string_lossy())
                .unwrap_or_default();
            add(
                format!("synced:{name}"),
                dir,
                "synced",
                "",
                "Synced from your claude.ai account by Claude Code.".to_string(),
            );
        }
    }

    let off = disabled_plugins(&l.claude);
    for (key, plugin) in installed(&l.claude) {
        if off.contains(&key) {
            continue;
        }
        for dir in entries(&plugin.join("skills"))
            .iter()
            .filter(|p| visible(p))
        {
            let name = dir
                .file_name()
                .map(|n| n.to_string_lossy())
                .unwrap_or_default();
            add(
                format!("plugin:{key}:{name}"),
                dir,
                "plugin",
                &key,
                format!("Part of the Claude Code plugin {key}."),
            );
        }
    }
    rows
}

/// Plugins switched off in Claude Code's settings (`enabledPlugins`: false).
fn disabled_plugins(claude: &Path) -> Vec<String> {
    let Ok(text) = std::fs::read_to_string(claude.join("settings.json")) else {
        return Vec::new();
    };
    let Ok(json) = serde_json::from_str::<serde_json::Value>(&text) else {
        return Vec::new();
    };
    let Some(map) = json.get("enabledPlugins").and_then(|p| p.as_object()) else {
        return Vec::new();
    };
    map.iter()
        .filter(|(_, on)| on.as_bool() == Some(false))
        .map(|(k, _)| k.clone())
        .collect()
}

// ---- comparing two copies --------------------------------------------------

/// Every file under `root` as `(relative path, size)`. None when the folder
/// is too big or cannot be read: then nothing is claimed about it.
pub(super) fn listing(root: &Path) -> Option<Vec<(String, u64)>> {
    fn walk(dir: &Path, rel: &str, depth: u32, out: &mut Vec<(String, u64)>) -> Option<()> {
        for path in entries(dir) {
            let name = path.file_name()?.to_string_lossy().into_owned();
            // Not content: version control data and Finder's own file.
            if name == ".git" || name == ".DS_Store" {
                continue;
            }
            let rel = if rel.is_empty() {
                name
            } else {
                format!("{rel}/{name}")
            };
            let meta = std::fs::symlink_metadata(&path).ok()?;
            if meta.file_type().is_symlink() {
                // Compared by where it points, not followed.
                let to = std::fs::read_link(&path).ok()?;
                out.push((format!("{rel} -> {}", to.display()), 0));
            } else if meta.is_dir() {
                if depth == 0 {
                    return None;
                }
                walk(&path, &rel, depth - 1, out)?;
            } else {
                out.push((rel, meta.len()));
            }
            if out.len() > MAX_FILES {
                return None;
            }
        }
        Some(())
    }
    let mut out = Vec::new();
    walk(root, "", MAX_DEPTH, &mut out)?;
    Some(out)
}

fn same_content(a: &Path, b: &Path) -> bool {
    let (Some(x), Some(y)) = (listing(a), listing(b)) else {
        return false;
    };
    if x != y {
        return false;
    }
    if x.iter().map(|f| f.1).sum::<u64>() > MAX_COMPARE {
        return true;
    }
    x.iter()
        .filter(|(rel, _)| !rel.contains(" -> "))
        .all(|(rel, _)| same_bytes(&a.join(rel), &b.join(rel)))
}

/// Read side by side, a piece at a time: they may be large.
pub(super) fn same_bytes(a: &Path, b: &Path) -> bool {
    let open = |path: &Path| std::fs::File::open(path).ok();
    let (Some(mut a), Some(mut b)) = (open(a), open(b)) else {
        return false;
    };
    let (mut of_a, mut of_b) = (Vec::new(), Vec::new());
    loop {
        for (from, to) in [(&mut a, &mut of_a), (&mut b, &mut of_b)] {
            to.clear();
            if from.take(64 * 1024).read_to_end(to).is_err() {
                return false;
            }
        }
        if of_a != of_b || of_a.is_empty() {
            return of_a == of_b;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::testutil::*;
    use super::*;

    const SKILL: &str = "---\nname: x\ndescription: Does a thing\n---\nBody\n";

    fn scan_of(l: &Layout) -> (Vec<Row>, Vec<Note>) {
        let mut notes = Vec::new();
        let rows = scan(l, &mut notes);
        (rows, notes)
    }

    #[test]
    fn shared_folder_plus_claude_link_is_one_row_for_everyone() {
        let tmp = Tmp::new("sk-shared");
        let home = tmp.home();
        put(&home.join(".agents/skills/glab/SKILL.md"), SKILL);
        put(
            &home.join(".agents/skills/glab/scripts/run.sh"),
            "echo hi\n",
        );
        link(
            Path::new("../../.agents/skills/glab"),
            &home.join(".claude/skills/glab"),
        );
        put(&home.join(".agents/skills/find/SKILL.md"), SKILL);

        let (rows, notes) = scan_of(&tmp.global());
        assert_eq!(rows.len(), 2);
        let glab = find(&rows, "glab");
        assert_eq!(states(glab), ["on", "on", "on", "on", "on"]);
        assert_eq!(glab.description, "Does a thing");
        assert_eq!(glab.places.len(), 2);
        assert!(glab.places.iter().all(|p| p.variant == 0 && !p.broken));
        let linked = glab.places.iter().find(|p| p.link_to.is_some()).unwrap();
        assert!(linked.path.ends_with(".claude/skills/glab"));
        assert!(linked
            .link_to
            .as_deref()
            .unwrap()
            .ends_with(".agents/skills/glab"));
        // Only in the shared folder: Claude Code does not read it.
        assert_eq!(states(find(&rows, "find")), ["off", "on", "on", "on", "on"]);
        assert!(notes.is_empty());
    }

    #[test]
    fn each_folder_has_its_own_readers() {
        let tmp = Tmp::new("sk-readers");
        let home = tmp.home();
        put(&home.join(".claude/skills/c/SKILL.md"), SKILL);
        put(&home.join(".config/opencode/skills/o/SKILL.md"), SKILL);
        put(&home.join(".copilot/skills/p/SKILL.md"), SKILL);
        put(&home.join(".gemini/config/skills/g/SKILL.md"), SKILL);
        put(&home.join(".gemini/antigravity/skills/old/SKILL.md"), SKILL);
        put(&home.join(".codex/skills/legacy/SKILL.md"), SKILL);
        // Skipped: hidden names, Codex's built-ins, files, folders without
        // a SKILL.md.
        put(&home.join(".codex/skills/.system/builtin/SKILL.md"), SKILL);
        put(&home.join(".claude/skills/.trash/gone/SKILL.md"), SKILL);
        put(&home.join(".claude/skills/notes.md"), "x");
        put(&home.join(".claude/skills/empty/readme.md"), "x");

        let (rows, _) = scan_of(&tmp.global());
        let names: Vec<&str> = rows.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, ["c", "g", "legacy", "o", "old", "p"]);
        // OpenCode reads Claude Code's folder too.
        assert_eq!(states(find(&rows, "c")), ["on", "off", "on", "off", "off"]);
        assert_eq!(states(find(&rows, "o")), ["off", "off", "on", "off", "off"]);
        assert_eq!(states(find(&rows, "p")), ["off", "off", "off", "on", "off"]);
        assert_eq!(states(find(&rows, "g")), ["off", "off", "off", "off", "on"]);
        assert_eq!(
            states(find(&rows, "old")),
            ["off", "off", "off", "off", "on"]
        );
        assert_eq!(
            states(find(&rows, "legacy")),
            ["off", "unknown", "off", "off", "off"]
        );
    }

    #[test]
    fn copies_with_different_content_are_marked() {
        let tmp = Tmp::new("sk-differs");
        let home = tmp.home();
        // Same files and bytes in two real folders: one version.
        put(&home.join(".agents/skills/same/SKILL.md"), SKILL);
        put(&home.join(".claude/skills/same/SKILL.md"), SKILL);
        put(&home.join(".claude/skills/same/.DS_Store"), "ignored");
        // Different bytes: the shared folder's version is the main one.
        put(&home.join(".agents/skills/drift/SKILL.md"), SKILL);
        put(
            &home.join(".claude/skills/drift/SKILL.md"),
            "---\nname: x\n---\nEdited\n",
        );
        // An extra file is a difference too.
        put(&home.join(".agents/skills/extra/SKILL.md"), SKILL);
        put(&home.join(".copilot/skills/extra/SKILL.md"), SKILL);
        put(&home.join(".copilot/skills/extra/more.md"), "more");

        let (rows, notes) = scan_of(&tmp.global());
        assert_eq!(states(find(&rows, "same")), ["on", "on", "on", "on", "on"]);
        // Claude Code reads only the edited copy; OpenCode reads both.
        let drift = find(&rows, "drift");
        assert_eq!(states(drift), ["differs", "on", "differs", "on", "on"]);
        let variants: Vec<usize> = drift.places.iter().map(|p| p.variant).collect();
        assert_eq!(variants, [0, 1]);
        assert_eq!(
            states(find(&rows, "extra")),
            ["off", "on", "on", "differs", "on"]
        );
        assert_eq!(notes.len(), 2);
        assert!(notes
            .iter()
            .all(|n| n.text.contains("2 copies with different content")));
    }

    #[test]
    fn broken_links_are_reported_and_read_by_nobody() {
        let tmp = Tmp::new("sk-broken");
        let home = tmp.home();
        link(
            Path::new("../../.agents/skills/gone"),
            &home.join(".claude/skills/gone"),
        );
        // A link to a folder that is not a skill is not listed at all.
        put(&home.join("elsewhere/readme.md"), "x");
        link(
            &home.join("elsewhere"),
            &home.join(".claude/skills/elsewhere"),
        );

        let (rows, notes) = scan_of(&tmp.global());
        assert_eq!(rows.len(), 1);
        let gone = find(&rows, "gone");
        assert_eq!(states(gone), ["off", "off", "off", "off", "off"]);
        assert!(gone.places[0].broken && gone.places[0].link_to.is_none());
        assert_eq!(notes.len(), 1);
        assert!(notes[0].text.contains("points to a folder that is gone"));
    }

    #[test]
    fn synced_and_plugin_skills_are_read_only_rows() {
        let tmp = Tmp::new("sk-owned");
        let home = tmp.home();
        let synced = home.join(".claude/skills/synced");
        put(&synced.join("acct_1/pdf/SKILL.md"), SKILL);
        put(&synced.join("acct_1/.last-complete-round"), "x");
        put(&synced.join("acct_1/not-a-skill/readme.md"), "x");
        put(&synced.join(".bucket-acct_1"), "x");
        put(&synced.join("acct_2/pdf/SKILL.md"), SKILL);
        let plugin = tmp.0.join("plug");
        put(&plugin.join("skills/review/SKILL.md"), SKILL);
        let off = tmp.0.join("plug-off");
        put(&off.join("skills/hidden/SKILL.md"), SKILL);
        put(
            &home.join(".claude/plugins/installed_plugins.json"),
            &format!(
                r#"{{"version":2,"plugins":{{"tools@market":[{{"installPath":"{}"}}],"old@market":[{{"installPath":"{}"}}]}}}}"#,
                plugin.display(),
                off.display()
            ),
        );
        put(
            &home.join(".claude/settings.json"),
            r#"{"enabledPlugins":{"tools@market":true,"old@market":false}}"#,
        );

        let (rows, notes) = scan_of(&tmp.global());
        let ids: Vec<&str> = rows.iter().map(|r| r.id.as_str()).collect();
        // The same name in a second account folder is listed once.
        assert_eq!(ids, ["synced:pdf", "plugin:tools@market:review"]);
        for r in &rows {
            assert!(r.read_only.is_some());
            assert_eq!(states(r), ["on", "off", "off", "off", "off"]);
        }
        assert_eq!(rows[1].source.as_ref().unwrap().label, "tools@market");
        assert!(notes.is_empty());

        // A `synced` folder of another shape gives nothing and no error.
        let tmp = Tmp::new("sk-owned2");
        put(
            &tmp.home().join(".claude/skills/synced/pdf/SKILL.md"),
            SKILL,
        );
        put(&tmp.home().join(".claude/skills/synced/file.txt"), "x");
        assert!(scan_of(&tmp.global()).0.is_empty());
    }

    #[test]
    fn project_scope_reads_the_project_folders_only() {
        let tmp = Tmp::new("sk-project");
        let root = tmp.0.join("proj");
        put(&tmp.home().join(".agents/skills/global/SKILL.md"), SKILL);
        put(&root.join(".agents/skills/shared/SKILL.md"), SKILL);
        put(&root.join(".claude/skills/claude/SKILL.md"), SKILL);
        put(&root.join(".github/skills/gh/SKILL.md"), SKILL);
        put(&root.join(".opencode/skills/oc/SKILL.md"), SKILL);
        put(&root.join(".agent/skills/older/SKILL.md"), SKILL);

        let (rows, _) = scan_of(&tmp.project());
        let names: Vec<&str> = rows.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, ["claude", "gh", "oc", "older", "shared"]);
        assert_eq!(
            states(find(&rows, "shared")),
            ["off", "on", "on", "on", "on"]
        );
        // In a project Copilot CLI reads `.claude/skills` as well.
        assert_eq!(
            states(find(&rows, "claude")),
            ["on", "off", "on", "on", "off"]
        );
        assert_eq!(
            states(find(&rows, "gh")),
            ["off", "off", "off", "on", "off"]
        );
        assert_eq!(
            states(find(&rows, "oc")),
            ["off", "off", "on", "off", "off"]
        );
        assert_eq!(
            states(find(&rows, "older")),
            ["off", "off", "off", "off", "on"]
        );
    }

    #[test]
    fn the_skills_cli_lock_names_the_source() {
        let tmp = Tmp::new("sk-lock");
        let home = tmp.home();
        put(&home.join(".agents/skills/find/SKILL.md"), SKILL);
        put(&home.join(".claude/skills/own/SKILL.md"), SKILL);
        put(
            &home.join(".agents/.skill-lock.json"),
            r#"{"version":3,"skills":{"find":{"source":"vercel-labs/skills"},"own":{"source":"x/y"}}}"#,
        );
        let (rows, _) = scan_of(&tmp.global());
        let source = find(&rows, "find").source.as_ref().unwrap();
        assert_eq!(
            (source.kind, source.label.as_str()),
            ("skills-cli", "vercel-labs/skills")
        );
        // Not in the shared folder: the lock file does not speak for it.
        assert!(find(&rows, "own").source.is_none());

        // Another version of the lock file is ignored.
        put(
            &home.join(".agents/.skill-lock.json"),
            r#"{"version":4,"skills":{"find":{"source":"a/b"}}}"#,
        );
        assert!(find(&scan_of(&tmp.global()).0, "find").source.is_none());
    }

    #[test]
    fn a_moved_claude_folder_is_not_what_opencode_reads() {
        let tmp = Tmp::new("sk-env");
        let home = tmp.home();
        let moved = tmp.0.join("claude-work");
        put(&moved.join("skills/work/SKILL.md"), SKILL);
        put(&home.join(".claude/skills/home/SKILL.md"), SKILL);
        let env = |key: &str| (key == "CLAUDE_CONFIG_DIR").then(|| moved.clone());
        let l = Layout::new(&home, &tmp.0.join("own"), None, &env);
        let (rows, _) = scan_of(&l);
        assert_eq!(
            states(find(&rows, "work")),
            ["on", "off", "off", "off", "off"]
        );
        assert_eq!(
            states(find(&rows, "home")),
            ["off", "off", "on", "off", "off"]
        );
    }
}
