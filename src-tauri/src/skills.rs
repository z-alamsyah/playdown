//! Find skill, agent and command files (Claude Code and `.agents` layouts) for
//! the "browse skills" picker. Read-only: it lists folders and reads the first
//! few KB of each file, nothing else. No cache and no watcher; the picker asks
//! again each time it opens.

use crate::proc::home;
use serde::Serialize;
use std::collections::HashSet;
use std::io::Read;
use std::path::{Path, PathBuf};

const MAX_ENTRIES: usize = 1000;
/// Frontmatter sits at the top; no need to read whole files.
const READ_BYTES: u64 = 4096;
const MAX_DESCRIPTION: usize = 200;

#[derive(Serialize, Debug)]
pub struct SkillEntry {
    /// "skill" | "agent" | "command"
    pub kind: &'static str,
    pub name: String,
    pub description: String,
    /// Absolute path of the .md file.
    pub path: String,
    /// "project" | "user" | "plugin:<plugin key>"
    pub scope: String,
}

// ---- frontmatter -----------------------------------------------------------

/// `name` and `description` from a YAML frontmatter block, read line by line
/// (no YAML crate). Understands plain and quoted values, indented
/// continuation lines, and block scalars (`>` / `|`).
pub(crate) fn parse_frontmatter(text: &str) -> (Option<String>, Option<String>) {
    let text = text.trim_start_matches('\u{feff}');
    let mut lines = text.lines();
    if lines.next().map(str::trim_end) != Some("---") {
        return (None, None);
    }
    // No closing "---" (the read was cut short): use what there is.
    let body: Vec<&str> = lines.take_while(|l| l.trim_end() != "---").collect();
    (field(&body, "name"), field(&body, "description"))
}

fn field(body: &[&str], key: &str) -> Option<String> {
    let at = body.iter().position(|l| {
        l.strip_prefix(key)
            .is_some_and(|rest| rest.starts_with(':'))
    })?;
    let inline = body[at][key.len() + 1..].trim();
    let is_block = matches!(inline, ">" | "|" | ">-" | "|-" | ">+" | "|+");
    let mut parts: Vec<&str> = Vec::new();
    if !inline.is_empty() && !is_block {
        parts.push(inline);
    }
    // Indented lines belong to this key; a blank line inside is allowed.
    for l in &body[at + 1..] {
        if l.starts_with([' ', '\t']) {
            let t = l.trim();
            if !t.is_empty() {
                parts.push(t);
            }
        } else if !l.trim().is_empty() {
            break;
        }
    }
    let joined = parts.join(" ");
    let unquoted = [('"', '"'), ('\'', '\'')]
        .iter()
        .find_map(|&(a, b)| {
            joined
                .strip_prefix(a)
                .and_then(|r| r.strip_suffix(b))
                .map(str::to_string)
        })
        .unwrap_or(joined);
    let unquoted = unquoted.trim().to_string();
    (!unquoted.is_empty()).then_some(unquoted)
}

// ---- scanning --------------------------------------------------------------

struct Scan {
    out: Vec<SkillEntry>,
    seen: HashSet<PathBuf>,
}

impl Scan {
    fn full(&self) -> bool {
        self.out.len() >= MAX_ENTRIES
    }

    fn add(&mut self, kind: &'static str, file: &Path, fallback: &str, scope: &str) {
        if self.full() {
            return;
        }
        // Skills are often symlinks: one real file is listed once.
        let Ok(real) = file.canonicalize() else {
            return;
        };
        if !self.seen.insert(real) {
            return;
        }
        let mut head = String::new();
        if let Ok(f) = std::fs::File::open(file) {
            let mut bytes = Vec::new();
            let _ = f.take(READ_BYTES).read_to_end(&mut bytes);
            head = String::from_utf8_lossy(&bytes).into_owned();
        }
        let (name, description) = parse_frontmatter(&head);
        self.out.push(SkillEntry {
            kind,
            name: name.unwrap_or_else(|| fallback.to_string()),
            description: description
                .map(|d| d.chars().take(MAX_DESCRIPTION).collect())
                .unwrap_or_default(),
            path: file.to_string_lossy().into_owned(),
            scope: scope.to_string(),
        });
    }

    /// `<dir>/<name>/SKILL.md`
    fn skills(&mut self, dir: &Path, scope: &str) {
        for sub in sorted_entries(dir) {
            let file = sub.join("SKILL.md");
            if file.is_file() {
                let fallback = sub
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                self.add("skill", &file, &fallback, scope);
            }
        }
    }

    /// `*.md` files, looking `depth` folders deep (1 = only `dir` itself).
    fn markdown(&mut self, dir: &Path, kind: &'static str, depth: u32, scope: &str) {
        for p in sorted_entries(dir) {
            if p.is_dir() {
                if depth > 1 {
                    self.markdown(&p, kind, depth - 1, scope);
                }
            } else if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("md")) && p.is_file() {
                let stem = p
                    .file_stem()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                self.add(kind, &p, &stem, scope);
            }
        }
    }

    /// The `.claude` and `.agents` layouts under a project or home folder.
    fn base(&mut self, base: &Path, scope: &str) {
        self.skills(&base.join(".claude/skills"), scope);
        self.skills(&base.join(".agents/skills"), scope);
        self.markdown(&base.join(".claude/agents"), "agent", 1, scope);
        self.markdown(&base.join(".claude/commands"), "command", 2, scope);
    }

    /// A plugin's own folder: `skills/`, `agents/`, `commands/`.
    fn plugin(&mut self, dir: &Path, scope: &str) {
        self.skills(&dir.join("skills"), scope);
        self.markdown(&dir.join("agents"), "agent", 1, scope);
        self.markdown(&dir.join("commands"), "command", 1, scope);
    }
}

/// Entries of `dir`, sorted so the list does not change between runs.
fn sorted_entries(dir: &Path) -> Vec<PathBuf> {
    let Ok(read) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut v: Vec<PathBuf> = read.filter_map(|e| e.ok()).map(|e| e.path()).collect();
    v.sort();
    v
}

/// `(plugin key, install folder)` from Claude Code's plugin registry. Any
/// other shape (or no file) just yields nothing.
fn installed_plugins(home: &Path) -> Vec<(String, PathBuf)> {
    let Ok(text) = std::fs::read_to_string(home.join(".claude/plugins/installed_plugins.json"))
    else {
        return Vec::new();
    };
    let Ok(json) = serde_json::from_str::<serde_json::Value>(&text) else {
        return Vec::new();
    };
    let Some(map) = json.get("plugins").and_then(|p| p.as_object()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (key, entries) in map {
        let list: Vec<&serde_json::Value> = match entries {
            serde_json::Value::Array(a) => a.iter().collect(),
            other => vec![other],
        };
        for e in list {
            if let Some(path) = e.get("installPath").and_then(|p| p.as_str()) {
                out.push((key.clone(), PathBuf::from(path)));
            }
        }
    }
    out.sort();
    out
}

/// Project first, then the user's own, then plugins.
pub(crate) fn list_in(root: Option<&Path>, home: Option<&Path>) -> Vec<SkillEntry> {
    let mut scan = Scan {
        out: Vec::new(),
        seen: HashSet::new(),
    };
    if let Some(r) = root {
        scan.base(r, "project");
    }
    if let Some(h) = home {
        scan.base(h, "user");
        for (key, dir) in installed_plugins(h) {
            scan.plugin(&dir, &format!("plugin:{key}"));
        }
    }
    scan.out
}

#[tauri::command(async)]
pub fn list_skills(root: Option<String>) -> Vec<SkillEntry> {
    list_in(root.as_deref().map(Path::new), home().as_deref())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fm(text: &str) -> (Option<String>, Option<String>) {
        parse_frontmatter(text)
    }

    #[test]
    fn frontmatter_plain_and_quoted() {
        let (n, d) = fm("---\nname: deploy\ndescription: Ship it to prod\n---\nbody");
        assert_eq!(
            (n.as_deref(), d.as_deref()),
            (Some("deploy"), Some("Ship it to prod"))
        );
        let (n, d) = fm("---\nname: \"quoted name\"\ndescription: 'single: with colon'\n---\n");
        assert_eq!(
            (n.as_deref(), d.as_deref()),
            (Some("quoted name"), Some("single: with colon"))
        );
    }

    #[test]
    fn frontmatter_block_scalars_and_continuation() {
        let (_, d) = fm("---\nname: x\ndescription: >\n  First line\n  second line\n---\n");
        assert_eq!(d.as_deref(), Some("First line second line"));
        let (_, d) = fm("---\ndescription: |-\n  Keep\n\n  this\nname: x\n---\n");
        assert_eq!(d.as_deref(), Some("Keep this"));
        // A plain value that continues on indented lines.
        let (_, d) = fm("---\ndescription: Starts here\n  and goes on\nname: x\n---\n");
        assert_eq!(d.as_deref(), Some("Starts here and goes on"));
    }

    #[test]
    fn frontmatter_missing_or_odd() {
        assert_eq!(fm("# Just a heading\n"), (None, None));
        assert_eq!(fm(""), (None, None));
        // `namespace:` is not `name:`.
        let (n, d) = fm("---\nnamespace: team\ndescription: d\n---\n");
        assert_eq!((n, d.as_deref()), (None, Some("d")));
        // Empty value.
        assert_eq!(fm("---\nname:\n---\n").0, None);
        // BOM, and no closing marker (read was cut off).
        let (n, d) = fm("\u{feff}---\nname: cut\ndescription: half");
        assert_eq!((n.as_deref(), d.as_deref()), (Some("cut"), Some("half")));
    }

    struct Tmp(PathBuf);
    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn put(p: &Path, text: &str) {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    #[test]
    fn scans_project_user_and_plugin_folders() {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let base = std::env::temp_dir().join(format!("pdsk-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(&base).unwrap();
        let base = base.canonicalize().unwrap();
        let _tmp = Tmp(base.clone());
        let (home, root, plug) = (base.join("home"), base.join("proj"), base.join("plug"));

        put(
            &home.join(".claude/skills/alpha/SKILL.md"),
            "---\nname: alpha\ndescription: Alpha skill\n---\n",
        );
        put(
            &home.join(".claude/skills/beta/SKILL.md"),
            "no frontmatter here\n",
        );
        put(
            &home.join(".claude/agents/reviewer.md"),
            "---\ndescription: Reviews code\n---\n",
        );
        put(&home.join(".claude/agents/notes.txt"), "not markdown");
        put(
            &home.join(".claude/commands/ship.md"),
            "---\ndescription: Ship\n---\n",
        );
        put(&home.join(".claude/commands/team/deploy.md"), "deploy\n");
        put(
            &home.join(".claude/commands/team/deep/too-deep.md"),
            "beyond two levels\n",
        );
        put(
            &root.join(".claude/skills/proj/SKILL.md"),
            "---\nname: proj\n---\n",
        );
        put(
            &root.join(".agents/skills/shared/SKILL.md"),
            "---\nname: shared\n---\n",
        );
        put(&plug.join("skills/s1/SKILL.md"), "---\nname: s1\n---\n");
        put(&plug.join("agents/a.md"), "a\n");
        put(&plug.join("commands/c.md"), "c\n");
        put(
            &home.join(".claude/plugins/installed_plugins.json"),
            &format!(
                r#"{{"version":2,"plugins":{{"tools@market":[{{"installPath":"{}","scope":"user","version":"1"}}]}}}}"#,
                plug.display()
            ),
        );
        // A symlink to a skill that is already listed must not show twice.
        #[cfg(unix)]
        std::os::unix::fs::symlink(
            root.join(".claude/skills/proj"),
            home.join(".claude/skills/linked"),
        )
        .unwrap();

        let all = list_in(Some(&root), Some(&home));
        let find = |kind: &str, name: &str| all.iter().find(|e| e.kind == kind && e.name == name);

        // Project entries come first.
        assert_eq!(all[0].scope, "project");
        assert!(find("skill", "proj").is_some() && find("skill", "shared").is_some());

        let alpha = find("skill", "alpha").unwrap();
        assert_eq!(
            (alpha.scope.as_str(), alpha.description.as_str()),
            ("user", "Alpha skill")
        );
        // Name falls back to the folder / file name.
        assert!(find("skill", "beta").is_some());
        assert_eq!(
            find("agent", "reviewer").unwrap().description,
            "Reviews code"
        );
        assert!(find("agent", "notes").is_none());
        assert!(find("command", "ship").is_some() && find("command", "deploy").is_some());
        assert!(find("command", "too-deep").is_none());

        // Plugin entries carry the plugin key.
        assert_eq!(find("skill", "s1").unwrap().scope, "plugin:tools@market");
        assert!(find("agent", "a").is_some() && find("command", "c").is_some());

        #[cfg(unix)]
        assert_eq!(
            all.iter().filter(|e| e.name == "proj").count(),
            1,
            "symlink listed twice"
        );
    }

    /// Reads the real home folder:
    /// `cargo test --lib skills::tests::live -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn live() {
        let all = list_in(None, home().as_deref());
        for e in &all {
            println!(
                "{:8} {:28} {:34} {}",
                e.kind, e.name, e.scope, e.description
            );
        }
        println!("{} entries", all.len());
    }

    #[test]
    fn missing_folders_and_bad_registry_give_an_empty_list() {
        let nowhere = std::env::temp_dir().join("pdsk-does-not-exist-xyz");
        assert!(list_in(Some(&nowhere), Some(&nowhere)).is_empty());
        assert!(list_in(None, None).is_empty());
    }
}
