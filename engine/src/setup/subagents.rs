//! Subagents: one file per agent definition, in a different folder and a
//! different format for each coding agent. Only the parts they share are
//! read: a name, a description and the prompt.

use super::sections::norm_body;
use super::{
    bit, cell, clip, main_variant, md, read_text, renumber, show, toml_min, Layout, Mask, Place,
    Row, AGENTS,
};
use crate::chat::skills::entries;
use std::path::{Path, PathBuf};

const MAX_FILE: u64 = 256 * 1024;
const MAX_PER_FOLDER: usize = 200;
const MAX_DEPTH: u32 = 6;
/// How much of the prompt a row carries, as a preview.
const PREVIEW: usize = 300;

/// How one agent stores its subagents. Sources, all checked 2026-12-22:
/// - Claude: code.claude.com/docs/en/sub-agents
/// - Codex: learn.chatgpt.com/docs/agent-configuration/subagents.md
/// - OpenCode: opencode.ai/docs/agents
/// - Copilot: docs.github.com/en/copilot/reference/custom-agents-configuration
/// - Antigravity: antigravity.google/docs/subagents.md
#[derive(Clone, Copy)]
enum Format {
    /// Markdown files at any depth; the `name` field is the identity.
    Claude,
    /// One TOML file each; the `name` key is the identity.
    Codex,
    /// Markdown files at any depth; the identity is the path without `.md`,
    /// unless a `name` field says otherwise.
    OpenCode,
    /// `<id>.agent.md` or `<id>.md`; the file name is the identity.
    Copilot,
    /// `<name>.md` or `<name>/agent.md`; the `name` field is the identity.
    Antigravity,
}

/// Folder and format per agent, in column order.
fn folders(l: &Layout) -> [(PathBuf, Format); 5] {
    match &l.root {
        None => [
            (l.claude.join("agents"), Format::Claude),
            (l.codex.join("agents"), Format::Codex),
            (l.opencode.join("agents"), Format::OpenCode),
            (l.copilot.join("agents"), Format::Copilot),
            (l.gemini.join("config/agents"), Format::Antigravity),
        ],
        Some(r) => [
            (r.join(".claude/agents"), Format::Claude),
            (r.join(".codex/agents"), Format::Codex),
            (r.join(".opencode/agents"), Format::OpenCode),
            (r.join(".github/agents"), Format::Copilot),
            (r.join(".agents/agents"), Format::Antigravity),
        ],
    }
}

/// One definition file, read.
struct Item {
    agent: usize,
    path: PathBuf,
    /// What the agent calls it.
    name: String,
    description: String,
    prompt: String,
    note: Option<String>,
    /// Why it could not be read, if so.
    error: Option<String>,
}

/// Files with this ending under `dir`, down to `depth` folders.
fn files(dir: &Path, ending: &str, depth: u32, out: &mut Vec<PathBuf>) {
    for p in entries(dir) {
        if out.len() >= MAX_PER_FOLDER {
            return;
        }
        let hidden = p
            .file_name()
            .is_some_and(|n| n.to_string_lossy().starts_with('.'));
        if hidden {
            continue;
        }
        if p.is_dir() {
            if depth > 1 {
                files(&p, ending, depth - 1, out);
            }
        } else if p.to_string_lossy().ends_with(ending) {
            out.push(p);
        }
    }
}

fn stem(path: &Path, ending: &str) -> String {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    name.strip_suffix(ending).unwrap_or(&name).to_string()
}

fn read(agent: usize, dir: &Path, format: Format) -> Vec<Item> {
    let mut paths = Vec::new();
    match format {
        Format::Claude | Format::OpenCode => files(dir, ".md", MAX_DEPTH, &mut paths),
        Format::Codex => files(dir, ".toml", 1, &mut paths),
        Format::Copilot => files(dir, ".md", 1, &mut paths),
        Format::Antigravity => {
            files(dir, ".md", 1, &mut paths);
            for sub in entries(dir) {
                let file = sub.join("agent.md");
                if file.is_file() && paths.len() < MAX_PER_FOLDER {
                    paths.push(file);
                }
            }
        }
    }
    paths
        .into_iter()
        .map(|path| item(agent, dir, format, path))
        .collect()
}

fn item(agent: usize, dir: &Path, format: Format, path: PathBuf) -> Item {
    // The name to fall back on, and for some agents the identity itself.
    let fallback = match format {
        Format::Codex => stem(&path, ".toml"),
        Format::Copilot => {
            let s = stem(&path, ".md");
            s.strip_suffix(".agent").unwrap_or(&s).to_string()
        }
        Format::OpenCode => {
            let rel = path
                .strip_prefix(dir)
                .unwrap_or(&path)
                .to_string_lossy()
                .into_owned();
            rel.strip_suffix(".md").unwrap_or(&rel).to_string()
        }
        // `<name>/agent.md`: the folder carries the name.
        Format::Antigravity if path.parent() != Some(dir) => {
            path.parent().map(|p| stem(p, "")).unwrap_or_default()
        }
        Format::Claude | Format::Antigravity => stem(&path, ".md"),
    };
    let mut it = Item {
        agent,
        path,
        name: fallback,
        description: String::new(),
        prompt: String::new(),
        note: None,
        error: None,
    };
    let text = match read_text(&it.path, MAX_FILE) {
        Ok(Some(text)) => text,
        Ok(None) => String::new(),
        Err(why) => {
            it.error = Some(format!("Could not read this file: {why}."));
            return it;
        }
    };
    if let Format::Codex = format {
        match toml_min::parse(&text) {
            Ok(doc) => {
                if let Some(name) = doc.get("name").filter(|n| !n.trim().is_empty()) {
                    it.name = name.trim().to_string();
                }
                it.description = doc
                    .get("description")
                    .unwrap_or_default()
                    .trim()
                    .to_string();
                it.prompt = norm_body(doc.get("developer_instructions").unwrap_or_default());
            }
            Err(why) => it.error = Some(format!("Could not read this file: {why}.")),
        }
        return it;
    }
    let (front, body) = md::split(&text);
    it.description = md::value(&front, "description").unwrap_or_default();
    it.prompt = norm_body(body);
    // For Copilot CLI the file name is the identity whatever `name` says.
    if !matches!(format, Format::Copilot) {
        if let Some(name) = md::value(&front, "name") {
            it.name = name;
        }
    }
    if let Format::OpenCode = format {
        // Without `mode`, OpenCode treats the file as a primary agent.
        let mode = md::value(&front, "mode").unwrap_or_else(|| "primary".to_string());
        if mode != "subagent" && mode != "all" {
            it.note = Some(format!(
                "mode: {mode} (a main agent in OpenCode, not a subagent)"
            ));
        }
    }
    it
}

/// Names match across agents whatever their case, and with `-` and `_`
/// taken as the same.
fn key(name: &str) -> String {
    name.trim().to_lowercase().replace('_', "-")
}

pub(super) fn scan(l: &Layout) -> Vec<Row> {
    let mut items: Vec<Item> = Vec::new();
    for (agent, (dir, format)) in folders(l).iter().enumerate() {
        items.extend(read(agent, dir, *format));
    }

    let mut rows = Vec::new();
    // Files that could not be read get a row each: they match nothing.
    let (bad, good): (Vec<Item>, Vec<Item>) = items.into_iter().partition(|i| i.error.is_some());
    let mut keys: Vec<String> = good.iter().map(|i| key(&i.name)).collect();
    keys.sort();
    keys.dedup();
    for k in keys {
        let group: Vec<&Item> = good.iter().filter(|i| key(&i.name) == k).collect();
        rows.push(row(&group));
    }
    for it in bad {
        rows.push(Row {
            id: format!("unreadable:{}", show(&it.path)),
            name: it.name,
            cells: (0..AGENTS.len())
                .map(|_| cell(false, false, false))
                .collect(),
            places: vec![Place {
                path: show(&it.path),
                ..Place::default()
            }],
            read_only: it.error,
            ..Row::default()
        });
    }
    rows
}

fn row(group: &[&Item]) -> Row {
    // A version is a description plus a prompt.
    let mut versions: Vec<(&str, &str)> = Vec::new();
    let variant: Vec<usize> = group
        .iter()
        .map(|i| {
            let v = (i.description.as_str(), i.prompt.as_str());
            versions.iter().position(|x| *x == v).unwrap_or_else(|| {
                versions.push(v);
                versions.len() - 1
            })
        })
        .collect();
    let mut holders = vec![0 as Mask; versions.len()];
    for (i, v) in group.iter().zip(&variant) {
        holders[*v] |= bit(i.agent);
    }
    let main = main_variant(&holders);
    let first = group
        .iter()
        .zip(&variant)
        .find(|(_, v)| **v == main)
        .map_or(group[0], |(i, _)| *i);
    let cells = (0..AGENTS.len())
        .map(|a| {
            let other = holders
                .iter()
                .enumerate()
                .any(|(i, h)| i != main && h & bit(a) != 0);
            cell(holders[main] & bit(a) != 0, other, false)
        })
        .collect();
    Row {
        id: key(&first.name),
        name: first.name.clone(),
        description: first.description.clone(),
        cells,
        places: group
            .iter()
            .zip(&variant)
            .map(|(i, v)| Place {
                path: show(&i.path),
                variant: renumber(*v, main),
                note: i.note.clone(),
                ..Place::default()
            })
            .collect(),
        body: Some(clip(&first.prompt, PREVIEW)),
        ..Row::default()
    }
}

#[cfg(test)]
mod tests {
    use super::super::testutil::*;
    use super::*;

    const PROMPT: &str = "You review code.\nBe brief.\n";

    fn md_agent(extra: &str) -> String {
        format!("---\nname: code-reviewer\ndescription: Reviews code\n{extra}---\n{PROMPT}")
    }

    #[test]
    fn the_five_formats_are_read_as_one_row() {
        let tmp = Tmp::new("sa-five");
        let home = tmp.home();
        put(
            &home.join(".claude/agents/team/reviewer.md"),
            &md_agent("tools: Read, Grep\n"),
        );
        put(
            &home.join(".codex/agents/code_reviewer.toml"),
            "name = \"code_reviewer\"\ndescription = \"Reviews code\"\nmodel = \"gpt-5\"\ndeveloper_instructions = \"\"\"\nYou review code.\nBe brief.\n\"\"\"\n\n[features]\nweb_search = false\n",
        );
        put(
            &home.join(".config/opencode/agents/code-reviewer.md"),
            &format!("---\ndescription: Reviews code\nmode: subagent\n---\n{PROMPT}"),
        );
        put(
            &home.join(".copilot/agents/code-reviewer.agent.md"),
            &format!("---\nname: Shown name\ndescription: Reviews code\n---\n{PROMPT}"),
        );
        put(
            &home.join(".gemini/config/agents/code-reviewer/agent.md"),
            &md_agent(""),
        );

        let rows = scan(&tmp.global());
        assert_eq!(rows.len(), 1);
        let r = &rows[0];
        // Claude Code's `name` field, not its file name; `-` and `_` match.
        assert_eq!(
            (r.id.as_str(), r.name.as_str()),
            ("code-reviewer", "code-reviewer")
        );
        assert_eq!(states(r), ["on", "on", "on", "on", "on"]);
        assert_eq!(r.description, "Reviews code");
        assert_eq!(r.body.as_deref(), Some("You review code.\nBe brief."));
        assert_eq!(r.places.len(), 5);
        assert!(r.places.iter().all(|p| p.variant == 0 && p.note.is_none()));
    }

    #[test]
    fn different_prompts_or_descriptions_are_versions() {
        let tmp = Tmp::new("sa-differs");
        let home = tmp.home();
        put(
            &home.join(".claude/agents/a.md"),
            "---\nname: a\ndescription: One\n---\nPrompt\n",
        );
        put(
            &home.join(".gemini/config/agents/a.md"),
            "---\nname: a\ndescription: One\n---\nPrompt\n\n",
        );
        put(
            &home.join(".copilot/agents/a.md"),
            "---\ndescription: One\n---\nAnother prompt\n",
        );
        put(
            &home.join(".codex/agents/a.toml"),
            "name = \"a\"\ndescription = \"Two\"\ndeveloper_instructions = \"Prompt\"\n",
        );

        let rows = scan(&tmp.global());
        assert_eq!(rows.len(), 1);
        assert_eq!(states(&rows[0]), ["on", "differs", "off", "differs", "on"]);
        let variants: Vec<usize> = rows[0].places.iter().map(|p| p.variant).collect();
        assert_eq!(variants, [0, 1, 2, 0]);
    }

    #[test]
    fn opencode_identity_and_mode() {
        let tmp = Tmp::new("sa-opencode");
        let dir = tmp.home().join(".config/opencode/agents");
        put(
            &dir.join("team/helper.md"),
            "---\ndescription: Helps\nmode: all\n---\nP\n",
        );
        put(&dir.join("main.md"), "---\ndescription: Main\n---\nP\n");
        put(
            &dir.join("named.md"),
            "---\nname: other-name\ndescription: N\nmode: primary\n---\nP\n",
        );

        let rows = scan(&tmp.global());
        let names: Vec<&str> = rows.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, ["main", "other-name", "team/helper"]);
        assert!(find(&rows, "team/helper").places[0].note.is_none());
        // No mode, or `primary`: read by OpenCode, but not as a subagent.
        for name in ["main", "other-name"] {
            let r = find(&rows, name);
            assert_eq!(states(r)[2], "on");
            assert!(r.places[0]
                .note
                .as_deref()
                .unwrap()
                .starts_with("mode: primary"));
        }
    }

    #[test]
    fn copilot_and_antigravity_file_shapes() {
        let tmp = Tmp::new("sa-shapes");
        let home = tmp.home();
        put(
            &home.join(".copilot/agents/plain.md"),
            "---\ndescription: P\n---\nx\n",
        );
        put(
            &home.join(".copilot/agents/deep/skipped.md"),
            "---\ndescription: S\n---\nx\n",
        );
        put(&home.join(".copilot/agents/notes.txt"), "x");
        put(
            &home.join(".gemini/config/agents/flat.md"),
            "---\nname: flat-name\ndescription: F\n---\nx\n",
        );
        put(
            &home.join(".gemini/config/agents/folder/agent.md"),
            "---\ndescription: no name\n---\nx\n",
        );
        put(
            &home.join(".gemini/config/agents/folder/other.md"),
            "---\nname: ignored\n---\nx\n",
        );

        let rows = scan(&tmp.global());
        let names: Vec<&str> = rows.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, ["flat-name", "folder", "plain"]);
        assert_eq!(
            states(find(&rows, "plain")),
            ["off", "off", "off", "on", "off"]
        );
        assert_eq!(
            states(find(&rows, "folder")),
            ["off", "off", "off", "off", "on"]
        );
    }

    #[test]
    fn broken_files_get_their_own_read_only_row() {
        let tmp = Tmp::new("sa-broken");
        let home = tmp.home();
        put(
            &home.join(".codex/agents/bad.toml"),
            "name = \"never closed\n",
        );
        put(
            &home.join(".claude/agents/bad.md"),
            "---\nname: bad\ndescription: Fine\n---\nP\n",
        );
        std::fs::write(home.join(".claude/agents/bytes.md"), [0xff, 0xfe, 0x00]).unwrap();

        let rows = scan(&tmp.global());
        assert_eq!(rows.len(), 3);
        // The readable one is a normal row; the broken ones match nothing.
        assert_eq!(
            states(find(&rows, "bad")),
            ["on", "off", "off", "off", "off"]
        );
        let broken: Vec<&Row> = rows.iter().filter(|r| r.read_only.is_some()).collect();
        assert_eq!(broken.len(), 2);
        assert!(broken.iter().all(|r| r.id.starts_with("unreadable:")));
        assert!(broken.iter().all(|r| states(r).iter().all(|s| *s == "off")));
        assert!(broken
            .iter()
            .any(|r| r.read_only.as_deref().unwrap().contains("not UTF-8")));
    }

    #[test]
    fn project_scope_uses_the_project_folders() {
        let tmp = Tmp::new("sa-project");
        let root = tmp.0.join("proj");
        put(&tmp.home().join(".claude/agents/global.md"), &md_agent(""));
        put(
            &root.join(".claude/agents/p.md"),
            "---\nname: p\ndescription: d\n---\nx\n",
        );
        put(
            &root.join(".codex/agents/p.toml"),
            "name = \"p\"\ndescription = \"d\"\ndeveloper_instructions = \"x\"\n",
        );
        put(
            &root.join(".opencode/agents/p.md"),
            "---\ndescription: d\nmode: subagent\n---\nx\n",
        );
        put(
            &root.join(".github/agents/p.agent.md"),
            "---\ndescription: d\n---\nx\n",
        );
        put(
            &root.join(".agents/agents/p.md"),
            "---\nname: p\ndescription: d\n---\nx\n",
        );

        let rows = scan(&tmp.project());
        assert_eq!(rows.len(), 1);
        assert_eq!(states(&rows[0]), ["on", "on", "on", "on", "on"]);
    }
}
