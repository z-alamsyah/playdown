//! Skills, subagents and commands that Claude Code finds here, for the menu that
//! opens with "/" (`list_skills`). Folders are listed, and the first few KB of
//! each file are read. Nothing is kept.

use serde_json::{json, Value};
use std::collections::HashSet;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

const MOST: usize = 1000;
/// What is said about it is at the top.
const HEAD: u64 = 4096;
const DESCRIPTION: usize = 200;
const PLUGINS: u64 = 4 << 20;

/// A field of what stands between the two `---` at the top, in YAML: a word or a
/// quoted text, which may go on in the lines below when those are indented.
pub(crate) fn field(lines: &[&str], name: &str) -> Option<String> {
    let of = |line: &&str| line.strip_prefix(name)?.strip_prefix(':').map(str::len);
    let at = lines.iter().position(|line| of(line).is_some())?;
    let first = lines[at][name.len() + 1..].trim();
    let is_block = matches!(first, ">" | "|" | ">-" | "|-" | ">+" | "|+");
    let below = lines[at + 1..].iter();
    let below = below.take_while(|line| line.starts_with([' ', '\t']) || line.trim().is_empty());
    let parts = std::iter::once(first).filter(|_| !is_block);
    let parts = parts.chain(below.map(|line| line.trim()));
    let parts: Vec<&str> = parts.filter(|part| !part.is_empty()).collect();
    let all = parts.join(" ");
    let quoted = ['"', '\''];
    let bare = quoted
        .iter()
        .find_map(|c| all.strip_prefix(*c)?.strip_suffix(*c));
    let bare = bare.unwrap_or(&all).trim();
    (!bare.is_empty()).then(|| bare.to_string())
}

/// The name and the description at the top of a file.
pub(crate) fn about(text: &str) -> (Option<String>, Option<String>) {
    let mut lines = text.trim_start_matches('\u{feff}').lines();
    if lines.next().map(str::trim_end) != Some("---") {
        return (None, None);
    }
    let lines: Vec<&str> = lines.take_while(|line| line.trim_end() != "---").collect();
    (field(&lines, "name"), field(&lines, "description"))
}

/// What is in a folder, in an order that stays the same.
pub(crate) fn entries(folder: &Path) -> Vec<PathBuf> {
    let all = fs::read_dir(folder).into_iter().flatten().flatten();
    let mut all: Vec<PathBuf> = all.map(|entry| entry.path()).collect();
    all.sort();
    all
}

#[derive(Default)]
struct Found {
    rows: Vec<Value>,
    /// Skills are often links: a file is there once.
    seen: HashSet<PathBuf>,
}

impl Found {
    fn add(&mut self, kind: &str, file: &Path, name: &Path, scope: &str) {
        let real = fs::canonicalize(file).ok();
        if self.rows.len() >= MOST || !real.is_some_and(|real| self.seen.insert(real)) {
            return;
        }
        let mut head = Vec::new();
        if let Ok(file) = File::open(file) {
            let _ = file.take(HEAD).read_to_end(&mut head);
        }
        let (own, about) = about(&String::from_utf8_lossy(&head));
        let short = |about: String| about.chars().take(DESCRIPTION).collect();
        self.rows.push(json!({
            "kind": kind,
            "name": own.unwrap_or_else(|| name.to_string_lossy().into_owned()),
            "description": about.map(short).unwrap_or_else(String::new),
            "path": file.to_string_lossy(),
            "scope": scope,
        }));
    }

    /// `<folder>/<name>/SKILL.md`
    fn skills(&mut self, folder: &Path, scope: &str) {
        for skill in entries(folder) {
            let file = skill.join("SKILL.md");
            if let Some(name) = skill.file_name().filter(|_| file.is_file()) {
                self.add("skill", &file, Path::new(name), scope);
            }
        }
    }

    /// `*.md`, so many folders deep.
    fn texts(&mut self, folder: &Path, kind: &str, deep: usize, scope: &str) {
        for path in entries(folder) {
            if path.is_dir() {
                if deep > 1 {
                    self.texts(&path, kind, deep - 1, scope);
                }
                continue;
            }
            let is = path
                .extension()
                .is_some_and(|end| end.eq_ignore_ascii_case("md"));
            if let Some(name) = path.file_stem().filter(|_| is && path.is_file()) {
                self.add(kind, &path, Path::new(name), scope);
            }
        }
    }

    /// `claude`: the `.claude` in there. `agents`: the `.agents`, that several
    /// agents share.
    fn own(&mut self, claude: &Path, agents: &Path, scope: &str) {
        self.skills(&claude.join("skills"), scope);
        self.skills(&agents.join("skills"), scope);
        self.texts(&claude.join("agents"), "agent", 1, scope);
        self.texts(&claude.join("commands"), "command", 2, scope);
    }
}

/// The plugins that the person has installed, as `<name>@<where it is from>`, and
/// where each of them is.
pub(crate) fn installed(claude: &Path) -> Vec<(String, PathBuf)> {
    let file = claude.join("plugins/installed_plugins.json");
    let good = fs::metadata(&file).is_ok_and(|about| about.len() <= PLUGINS);
    let said = fs::read(&file).ok().filter(|_| good);
    let said: Value = said
        .and_then(|said| serde_json::from_slice(&said).ok())
        .unwrap_or_default();
    let all = said["plugins"].as_object().into_iter().flatten();
    let mut plugins: Vec<(String, PathBuf)> = all
        .flat_map(|(key, of)| {
            let one = std::slice::from_ref(of);
            let of = of.as_array().map_or(one, Vec::as_slice).iter();
            of.filter_map(|of| Some((key.clone(), of["installPath"].as_str()?.into())))
        })
        .collect();
    plugins.sort();
    plugins
}

/// Those of a project first, then the person's own, then those of plugins.
/// `claude`: the folder of Claude Code of this person.
pub fn list(root: Option<&Path>, claude: &Path, person: &Path) -> Value {
    let mut found = Found::default();
    if let Some(root) = root {
        found.own(&root.join(".claude"), &root.join(".agents"), "project");
    }
    found.own(claude, &person.join(".agents"), "user");
    for (key, folder) in installed(claude) {
        let scope = format!("plugin:{}", key.split('@').next().unwrap_or(&key));
        found.skills(&folder.join("skills"), &scope);
        found.texts(&folder.join("agents"), "agent", 1, &scope);
        found.texts(&folder.join("commands"), "command", 1, &scope);
    }
    found.rows.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(text: &str) -> (String, String) {
        let (name, about) = about(text);
        (name.unwrap_or_default(), about.unwrap_or_default())
    }

    #[test]
    fn what_stands_at_the_top_is_read() {
        for (text, name, about) in [
            (
                "---\nname: ship\ndescription: To prod\n---\nx",
                "ship",
                "To prod",
            ),
            (
                "---\nname: \"a b\"\ndescription: 'one: two'\n---",
                "a b",
                "one: two",
            ),
            (
                "---\nname: x\ndescription: >\n  First\n  second\n---\n",
                "x",
                "First second",
            ),
            (
                "---\ndescription: |-\n  Keep\n\n  this\nname: x\n---\n",
                "x",
                "Keep this",
            ),
            (
                "---\ndescription: Begins\n  and goes on\nname: x\n---\n",
                "x",
                "Begins and goes on",
            ),
            // Another field, an empty one, and one that was cut off.
            ("---\nnamespace: team\nname:\n---", "", ""),
            ("\u{feff}---\nname: cut\ndescription: ha", "cut", "ha"),
            ("# Only a heading\n", "", ""),
            ("", "", ""),
        ] {
            assert_eq!(said(text), (name.into(), about.into()), "{text}");
        }
    }

    #[test]
    fn those_of_the_project_come_first_and_each_file_once() {
        let base = crate::home::of_a_test("chat-skills");
        let put = |path: &str, text: &str| {
            let path = base.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        };
        put("me/.claude/skills/b/SKILL.md", "nothing about it");
        put("me/.agents/skills/a/SKILL.md", "---\nname: alpha\n---");
        put("me/.claude/agents/look.md", "---\ndescription: Looks\n---");
        put("me/.claude/agents/notes.txt", "no");
        put("me/.claude/commands/team/ship.md", "x");
        put("me/.claude/commands/team/deep/no.md", "x");
        put("shop/.claude/skills/own/SKILL.md", "x");
        put("office/skills/slides/SKILL.md", "x");
        let plugins = json!({ "version": 2, "plugins": {
            "office@market": [{ "installPath": base.join("office") }], "odd": 1,
        }});
        let plugins = plugins.to_string();
        put("me/.claude/plugins/installed_plugins.json", &plugins);
        let link = base.join("me/.claude/skills/linked");
        std::os::unix::fs::symlink(base.join("me/.agents/skills/a"), link).unwrap();
        let me = base.join("me");
        let rows = |root: Option<&Path>| -> Vec<String> {
            let rows = list(root, &me.join(".claude"), &me);
            let text = |row: &Value, key: &str| row[key].as_str().unwrap().to_string();
            let row = |row| {
                ["kind", "name", "scope"]
                    .map(|key| text(row, key))
                    .join(" ")
            };
            rows.as_array().unwrap().iter().map(row).collect()
        };
        let own = [
            "skill b user",
            "skill alpha user",
            "agent look user",
            "command ship user",
            "skill slides plugin:office",
        ];
        assert_eq!(rows(None), own);
        let with_project = rows(Some(&base.join("shop")));
        assert_eq!(with_project[0], "skill own project");
        assert_eq!(with_project[1..], own);
        fs::remove_dir_all(base).unwrap();
    }
}
