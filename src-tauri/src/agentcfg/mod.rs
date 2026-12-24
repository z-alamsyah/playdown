//! Agent setup: one table of the skills, rules and subagents that each coding
//! agent on this computer reads (Claude Code, Codex, OpenCode, Copilot CLI,
//! Antigravity).
//!
//! Everything is worked out from the files on disk each time the tab asks.
//! There is no copy of its own, no cache, no watcher and no background work.
//!
//! A change is asked for by naming the item and the agent, never a path
//! (`Intent`). `agentcfg_plan` works out the steps without touching anything,
//! the tab shows them, and `agentcfg_apply` works them out again and carries
//! them out only if the files are still as the plan saw them. Skills and
//! rules can be changed this way; subagents are only shown.
//!
//! Which agent reads which folder is written down once, in the maps at the
//! top of `skills.rs`, `rules.rs` and `subagents.rs`. Agents change often, so
//! each entry names the docs page it came from and the day it was checked:
//! keeping up should mean editing those maps and nothing else.

mod md;
mod ops;
mod repo;
mod rule_ops;
mod rules;
mod sections;
mod skill_ops;
mod skills;
mod subagents;
mod toml_min;

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// A set of agents: one bit per agent, in column order.
pub(crate) type Mask = u8;
pub(crate) const CLAUDE: Mask = 1;
pub(crate) const CODEX: Mask = 1 << 1;
pub(crate) const OPENCODE: Mask = 1 << 2;
pub(crate) const COPILOT: Mask = 1 << 3;
pub(crate) const ANTIGRAVITY: Mask = 1 << 4;

pub(crate) struct AgentDef {
    pub id: &'static str,
    pub name: &'static str,
    /// The command looked for when the config folder is missing.
    tool: &'static str,
}

/// Column order. A cell's index in a row is the agent's index here.
pub(crate) const AGENTS: [AgentDef; 5] = [
    AgentDef {
        id: "claude",
        name: "Claude Code",
        tool: "claude",
    },
    AgentDef {
        id: "codex",
        name: "Codex",
        tool: "codex",
    },
    AgentDef {
        id: "opencode",
        name: "OpenCode",
        tool: "opencode",
    },
    AgentDef {
        id: "copilot",
        name: "Copilot CLI",
        tool: "copilot",
    },
    AgentDef {
        id: "antigravity",
        name: "Antigravity",
        tool: "agy",
    },
];

pub(crate) fn bit(agent: usize) -> Mask {
    1 << agent
}

/// Every folder this feature looks at, worked out once per call. Tests build
/// one over a temporary folder.
pub(crate) struct Layout {
    pub home: PathBuf,
    /// Some = the project's own files, None = the user's (global) ones.
    pub root: Option<PathBuf>,
    pub claude: PathBuf,
    pub codex: PathBuf,
    pub opencode: PathBuf,
    pub copilot: PathBuf,
    /// `~/.gemini`: Antigravity kept the folder of Gemini CLI.
    pub gemini: PathBuf,
    /// `~/.agents`, read by every agent except Claude Code.
    pub shared: PathBuf,
    /// `~/.playdown`: where a skill came from, and fetched copies.
    pub playdown: PathBuf,
    /// User-level CLAUDE.md files. A project under the home folder has them
    /// "above" it, and they must not count as project files.
    pub user_claude_md: Vec<PathBuf>,
}

impl Layout {
    /// `env` gives a variable's value, with unset and empty both as None.
    pub(crate) fn new(
        home: &Path,
        root: Option<&Path>,
        env: &dyn Fn(&str) -> Option<PathBuf>,
    ) -> Self {
        let claude = env("CLAUDE_CONFIG_DIR").unwrap_or_else(|| home.join(".claude"));
        let mut user_claude_md = vec![claude.join("CLAUDE.md")];
        let default = home.join(".claude/CLAUDE.md");
        if !user_claude_md.contains(&default) {
            user_claude_md.push(default);
        }
        Layout {
            home: home.to_path_buf(),
            root: root.map(Path::to_path_buf),
            codex: env("CODEX_HOME").unwrap_or_else(|| home.join(".codex")),
            opencode: env("XDG_CONFIG_HOME")
                .map(|d| d.join("opencode"))
                .unwrap_or_else(|| home.join(".config/opencode")),
            copilot: env("COPILOT_HOME").unwrap_or_else(|| home.join(".copilot")),
            gemini: home.join(".gemini"),
            shared: home.join(".agents"),
            playdown: home.join(".playdown"),
            claude,
            user_claude_md,
        }
    }
}

/// The layout for this process, and the stand-in home folder when a debug
/// build runs with `PLAYDOWN_AGENTCFG_HOME` (for trying things on a copy).
fn current(root: Option<&Path>) -> Option<(Layout, Option<String>)> {
    let real = crate::proc::home()?;
    let fake = std::env::var_os("PLAYDOWN_AGENTCFG_HOME").filter(|v| !v.is_empty());
    if let (true, Some(fake)) = (cfg!(debug_assertions), fake) {
        let fake = PathBuf::from(fake);
        // CLAUDE_CONFIG_DIR and friends point at the real folders: ignore them.
        let mut layout = Layout::new(&fake, root, &|_| None);
        layout.user_claude_md.push(real.join(".claude/CLAUDE.md"));
        return Some((layout, Some(show(&fake))));
    }
    let env = |key: &str| {
        std::env::var_os(key)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
    };
    Some((Layout::new(&real, root, &env), None))
}

// ---- what the tab gets -----------------------------------------------------

#[derive(Serialize, Default)]
pub struct Scan {
    /// False on Windows: this version relies on symlinks.
    supported: bool,
    /// The stand-in home folder of a debug build.
    sandbox: Option<String>,
    home: String,
    root: Option<String>,
    agents: Vec<AgentInfo>,
    skills: Vec<Row>,
    rules: Vec<Row>,
    subagents: Vec<Row>,
    notes: Vec<Note>,
    extras: Vec<Extra>,
}

#[derive(Serialize)]
pub(crate) struct AgentInfo {
    id: &'static str,
    name: &'static str,
    /// Its config folder exists, or its command was found. There is no "not
    /// installed": an app started from the Dock cannot see every PATH folder.
    present: bool,
    dir: String,
    /// Why this agent's rules cannot be changed from here, if so.
    rules_locked: Option<String>,
}

/// One skill, rule or subagent.
#[derive(Serialize, Default)]
pub(crate) struct Row {
    pub id: String,
    pub name: String,
    pub description: String,
    /// One per agent, in `AGENTS` order.
    pub cells: Vec<Cell>,
    pub places: Vec<Place>,
    pub source: Option<Source>,
    /// Why this row belongs to something else and is only shown.
    pub read_only: Option<String>,
    /// Rule: the section text. Subagent: the start of its prompt.
    pub body: Option<String>,
}

#[derive(Serialize)]
pub(crate) struct Cell {
    /// "on" | "off" | "differs" | "unknown"
    pub state: &'static str,
    /// "claude" when OpenCode gets the rule from Claude Code's file.
    pub via: Option<&'static str>,
    pub locked: Option<String>,
}

/// Where a copy of the item is.
#[derive(Serialize, Default)]
pub(crate) struct Place {
    pub path: String,
    /// The real folder, when `path` is a link.
    pub link_to: Option<String>,
    pub broken: bool,
    /// 0 = the row's main version; other numbers have different content.
    pub variant: usize,
    /// Rule: the heading's line in the file.
    pub line: Option<usize>,
    pub note: Option<String>,
    /// Rule: names the text this place holds, for a change that picks one.
    pub mark: Option<String>,
}

#[derive(Serialize)]
pub(crate) struct Source {
    /// "repo" | "skills-cli" | "plugin" | "synced"
    pub kind: &'static str,
    pub label: String,
}

/// Something the user should know: a trap or a limit, never an error.
#[derive(Serialize)]
pub(crate) struct Note {
    /// "skills" | "rules" | "subagents"
    pub kind: &'static str,
    pub agent: Option<&'static str>,
    pub text: String,
    /// The tab can put this right: "link_agents_md".
    pub fix: Option<&'static str>,
}

/// Read by an agent too, but not handled in this table.
#[derive(Serialize)]
pub(crate) struct Extra {
    pub kind: &'static str,
    pub agent: Option<&'static str>,
    pub text: String,
    pub path: String,
}

// ---- helpers shared by the three scans -------------------------------------

pub(crate) fn show(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

/// For messages: with `~` for the home folder, as the user writes it.
pub(crate) fn tilde(l: &Layout, p: &Path) -> String {
    match p.strip_prefix(&l.home) {
        Ok(rest) => format!("~/{}", rest.display()),
        Err(_) => show(p),
    }
}

/// For messages about a file of the scope on screen: as written from the
/// project folder, or with `~` for the user's own files. Two files with one
/// name (`CLAUDE.md` and `.claude/CLAUDE.md`) must not read the same.
pub(crate) fn named(l: &Layout, p: &Path) -> String {
    match l.root.as_deref().and_then(|r| p.strip_prefix(r).ok()) {
        Some(rest) => rest.display().to_string(),
        None => tilde(l, p),
    }
}

/// The top folder of the repository `root` is inside of, unless `root` is
/// that top folder. Agents started in `root` also read what is in the
/// folders above it, and this feature reads `root` only.
pub(crate) fn repo_above(root: &Path) -> Option<PathBuf> {
    if root.join(".git").exists() {
        return None;
    }
    root.ancestors()
        .skip(1)
        .find(|a| a.join(".git").exists())
        .map(Path::to_path_buf)
}

pub(crate) fn clip(text: &str, max_chars: usize) -> String {
    text.chars().take(max_chars).collect()
}

/// Ok(None) = no such file. Err = there is one, but it cannot be handled.
pub(crate) fn read_text(path: &Path, max_bytes: u64) -> Result<Option<String>, &'static str> {
    let Ok(meta) = std::fs::metadata(path) else {
        return Ok(None);
    };
    if !meta.is_file() {
        return Ok(None);
    }
    if meta.len() > max_bytes {
        return Err("it is too large");
    }
    let bytes = std::fs::read(path).map_err(|_| "it could not be read")?;
    String::from_utf8(bytes)
        .map(Some)
        .map_err(|_| "it is not UTF-8 text")
}

/// The version held by the most agents; on a tie, by the leftmost column.
pub(crate) fn main_variant(holders: &[Mask]) -> usize {
    let mut best = 0;
    for (i, m) in holders.iter().enumerate() {
        let b = holders[best];
        if m.count_ones() > b.count_ones()
            || (m.count_ones() == b.count_ones() && m.trailing_zeros() < b.trailing_zeros())
        {
            best = i;
        }
    }
    best
}

/// A cell from what its agent reads: the main version, another version, or a
/// place nobody can vouch for.
pub(crate) fn cell(main: bool, other: bool, unknown: bool) -> Cell {
    let state = if other {
        "differs"
    } else if main {
        "on"
    } else if unknown {
        "unknown"
    } else {
        "off"
    };
    Cell {
        state,
        via: None,
        locked: None,
    }
}

/// Main version first, the others after it in the order they were found.
pub(crate) fn renumber(variant: usize, main: usize) -> usize {
    match variant.cmp(&main) {
        std::cmp::Ordering::Equal => 0,
        std::cmp::Ordering::Less => variant + 1,
        std::cmp::Ordering::Greater => variant,
    }
}

// ---- scan ------------------------------------------------------------------

/// `found` says whether an agent's command is on this computer.
pub(crate) fn scan(l: &Layout, sandbox: Option<String>, found: &dyn Fn(&str) -> bool) -> Scan {
    let mut notes = Vec::new();
    let mut extras = Vec::new();
    if let Some(top) = l.root.as_deref().and_then(repo_above) {
        let top = tilde(l, &top);
        for (kind, what) in [("skills", "skills"), ("rules", "rule files")] {
            notes.push(Note {
                kind,
                agent: None,
                text: format!(
                    "This folder is inside the repository {top}. Agents can also read the {what} in the folders above it, and those are not shown here."
                ),
                fix: None,
            });
        }
    }
    let skills = skills::scan(l, &mut notes);
    let rules = rules::scan(l, &mut notes, &mut extras);
    let subagents = subagents::scan(l);
    let dirs = [&l.claude, &l.codex, &l.opencode, &l.copilot, &l.gemini];
    let agents = AGENTS
        .iter()
        .zip(dirs)
        .zip(rules.locked)
        .map(|((a, dir), rules_locked)| AgentInfo {
            id: a.id,
            name: a.name,
            present: dir.is_dir() || found(a.tool),
            dir: show(dir),
            rules_locked,
        })
        .collect();
    Scan {
        supported: true,
        sandbox,
        home: show(&l.home),
        root: l.root.as_deref().map(show),
        agents,
        skills,
        rules: rules.rows,
        subagents,
        notes,
        extras,
    }
}

fn scan_now(l: &Layout, sandbox: Option<String>) -> Scan {
    scan(l, sandbox, &|tool| crate::proc::find_tool(tool).is_some())
}

/// `root` = the open project folder for the project's own files, or nothing
/// for the user's. Reads only.
#[tauri::command(async)]
pub fn agentcfg_scan(root: Option<String>) -> Scan {
    if cfg!(windows) {
        return Scan::default();
    }
    let root = root.map(PathBuf::from).filter(|r| r.is_dir());
    let Some((layout, sandbox)) = current(root.as_deref()) else {
        return Scan {
            supported: true,
            ..Scan::default()
        };
    };
    scan_now(&layout, sandbox)
}

// ---- changes ---------------------------------------------------------------

/// What the user asks for. It names the item and the agent, never a path:
/// which files that means is worked out here, from the disk.
#[derive(Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum Intent {
    /// A click on a cell: this agent should (not) read the skill.
    SkillSet {
        name: String,
        agent: String,
        on: bool,
    },
    /// The copies differ: version `keep` (as numbered in the row) wins.
    SkillKeep {
        name: String,
        keep: usize,
    },
    SkillDelete {
        name: String,
    },
    /// Copy a skill that Claude Code manages to the shared folder.
    SkillAdopt {
        row: String,
    },
    /// A click on a cell: this agent should (not) read the rule. `text` is
    /// the mark of the text it gets (`Place::mark`); left out, it is the
    /// main one.
    RuleSet {
        title: String,
        agent: String,
        on: bool,
        text: Option<String>,
    },
    /// The texts differ: the one with this mark goes to every agent that
    /// has the rule.
    RuleKeep {
        title: String,
        text: String,
    },
    /// Add a rule for these agents, or give the rule they have a new text.
    RulePut {
        title: String,
        body: String,
        agents: Vec<String>,
    },
    RuleDelete {
        title: String,
    },
    /// In a project: let Claude Code read AGENTS.md, with a `@AGENTS.md`
    /// line in its own file.
    RuleLinkAgentsMd,
}

impl Intent {
    fn about_a_skill(&self) -> bool {
        matches!(
            self,
            Intent::SkillSet { .. }
                | Intent::SkillKeep { .. }
                | Intent::SkillDelete { .. }
                | Intent::SkillAdopt { .. }
        )
    }

    fn draft(&self, l: &Layout) -> Result<ops::Draft, String> {
        match self.about_a_skill() {
            true => skill_ops::plan(l, self),
            false => rule_ops::plan(l, self),
        }
    }
}

/// The table after a change, and a line to show.
#[derive(Serialize)]
pub struct Applied {
    scan: Scan,
    message: String,
    /// Files that got a new text: tabs that show them read them again.
    touched: Vec<String>,
}

/// The layout for a command that may change files. Unlike the scan, it
/// refuses a project folder that is gone: falling back to the user's own
/// folders would change the wrong files.
fn layout(root: Option<String>) -> Result<(Layout, Option<String>), String> {
    if cfg!(windows) {
        return Err("Not available on Windows yet.".into());
    }
    let root = root.map(PathBuf::from);
    if root.as_deref().is_some_and(|r| !r.is_dir()) {
        return Err("The project folder is not there any more.".into());
    }
    current(root.as_deref()).ok_or_else(|| "The home folder was not found.".to_string())
}

fn real_env() -> ops::Env<'static> {
    ops::Env {
        trash: &ops::system_trash,
        copy_moves: false,
    }
}

/// The steps a change would take. Touches nothing.
#[tauri::command(async)]
pub fn agentcfg_plan(root: Option<String>, intent: Intent) -> Result<ops::Plan, String> {
    let (l, _) = layout(root)?;
    Ok(ops::Plan::of(&l, &intent.draft(&l)?))
}

/// Carry a change out, if the files are still as the plan with this token
/// saw them.
#[tauri::command(async)]
pub fn agentcfg_apply(
    root: Option<String>,
    intent: Intent,
    token: String,
) -> Result<Applied, String> {
    let (l, sandbox) = layout(root)?;
    let draft = intent.draft(&l)?;
    if let Some(why) = &draft.blocked {
        return Err(why.clone());
    }
    if draft.token() != token {
        return Err(ops::CHANGED.into());
    }
    let touched = ops::written(&draft.ops);
    ops::run(&l, &draft.ops, &real_env())?;
    let message = match intent.about_a_skill() {
        true => "Done. Some agents only notice in a new session.",
        false => "Saved. Agents read rule files when a session starts.",
    };
    Ok(Applied {
        scan: scan_now(&l, sandbox),
        message: message.into(),
        touched,
    })
}

/// Two texts of a rule as two small files, for the compare view. `a` and
/// `b` are their marks (`Place::mark`).
#[tauri::command(async)]
pub fn agentcfg_rule_diff(
    root: Option<String>,
    title: String,
    a: String,
    b: String,
) -> Result<(String, String), String> {
    let (l, _) = layout(root)?;
    rule_ops::diff_files(&l, &title, &a, &b)
}

/// Fetch a repository and list the skills in it. Runs git, so it can take a
/// while: `agentcfg_repo_cancel` stops it.
#[tauri::command]
pub async fn agentcfg_repo_fetch(
    root: Option<String>,
    source: String,
) -> Result<repo::Listing, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (l, _) = layout(root)?;
        repo::fetch(&l, &source)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Install the chosen skills from the copy that `agentcfg_repo_fetch` made.
#[tauri::command]
pub async fn agentcfg_repo_install(
    root: Option<String>,
    session: String,
    picks: Vec<String>,
    replace: bool,
) -> Result<Applied, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (l, sandbox) = layout(root)?;
        let message = repo::install(&l, &session, &picks, replace, &real_env())?;
        Ok(Applied {
            scan: scan_now(&l, sandbox),
            message,
            touched: Vec::new(),
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Without a session: stop the fetch that is running. With one: remove the
/// copy that fetch left, because its list was closed without an install.
#[tauri::command(async)]
pub fn agentcfg_repo_cancel(session: Option<String>) {
    match session {
        None => repo::stop_fetch(),
        Some(session) => {
            if let Ok((l, _)) = layout(None) {
                repo::discard(&l, &session);
            }
        }
    }
}

/// When the app starts: remove what a fetch left behind if the app was
/// killed in the middle of one.
pub fn startup() {
    if let Ok((l, _)) = layout(None) {
        repo::clear(&l);
        rule_ops::clear_diffs(&l);
    }
}

/// When the app quits: no git process, no fetched copy and no compare file
/// stays behind.
pub fn shutdown() {
    let l = layout(None).ok().map(|(l, _)| l);
    repo::shutdown(l.as_ref());
    if let Some(l) = &l {
        rule_ops::clear_diffs(l);
    }
}

#[cfg(test)]
pub(crate) mod testutil {
    use super::*;

    /// A temporary folder that is removed when the test ends.
    pub(crate) struct Tmp(pub PathBuf);

    impl Tmp {
        pub(crate) fn new(tag: &str) -> Self {
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let base =
                std::env::temp_dir().join(format!("pdac-{tag}-{}-{nanos}", std::process::id()));
            std::fs::create_dir_all(&base).unwrap();
            Tmp(base.canonicalize().unwrap())
        }

        pub(crate) fn home(&self) -> PathBuf {
            self.0.join("home")
        }

        /// The user's (global) layout, without any environment override.
        pub(crate) fn global(&self) -> Layout {
            Layout::new(&self.home(), None, &|_| None)
        }

        pub(crate) fn project(&self) -> Layout {
            Layout::new(&self.home(), Some(&self.0.join("proj")), &|_| None)
        }
    }

    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    pub(crate) fn put(p: &Path, text: &str) {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    #[cfg(unix)]
    pub(crate) fn link(target: &Path, at: &Path) {
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(target, at).unwrap();
    }

    pub(crate) fn states(row: &Row) -> Vec<&'static str> {
        row.cells.iter().map(|c| c.state).collect()
    }

    pub(crate) fn find<'a>(rows: &'a [Row], name: &str) -> &'a Row {
        rows.iter()
            .find(|r| r.name == name)
            .unwrap_or_else(|| panic!("no row named {name}"))
    }
}

#[cfg(test)]
mod tests {
    use super::testutil::*;
    use super::*;

    #[test]
    fn layout_defaults_and_overrides() {
        let home = Path::new("/h");
        let l = Layout::new(home, None, &|_| None);
        assert_eq!(l.claude, home.join(".claude"));
        assert_eq!(l.codex, home.join(".codex"));
        assert_eq!(l.opencode, home.join(".config/opencode"));
        assert_eq!(l.copilot, home.join(".copilot"));
        assert_eq!(l.gemini, home.join(".gemini"));
        assert_eq!(l.shared, home.join(".agents"));
        assert_eq!(l.playdown, home.join(".playdown"));
        assert_eq!(l.user_claude_md, vec![home.join(".claude/CLAUDE.md")]);

        let env = |key: &str| match key {
            "CLAUDE_CONFIG_DIR" => Some(PathBuf::from("/x/claude")),
            "CODEX_HOME" => Some(PathBuf::from("/x/codex")),
            "XDG_CONFIG_HOME" => Some(PathBuf::from("/x/cfg")),
            "COPILOT_HOME" => Some(PathBuf::from("/x/copilot")),
            _ => None,
        };
        let l = Layout::new(home, Some(Path::new("/p")), &env);
        assert_eq!(l.claude, Path::new("/x/claude"));
        assert_eq!(l.codex, Path::new("/x/codex"));
        assert_eq!(l.opencode, Path::new("/x/cfg/opencode"));
        assert_eq!(l.copilot, Path::new("/x/copilot"));
        assert_eq!(l.root.as_deref(), Some(Path::new("/p")));
        // Both the moved file and the default one are user files.
        assert_eq!(l.user_claude_md.len(), 2);
    }

    #[test]
    fn main_variant_prefers_most_agents_then_leftmost() {
        assert_eq!(main_variant(&[CLAUDE, CODEX | COPILOT]), 1);
        assert_eq!(main_variant(&[CODEX, CLAUDE]), 1);
        assert_eq!(main_variant(&[CLAUDE | OPENCODE, CODEX | COPILOT]), 0);
        assert_eq!((renumber(2, 2), renumber(0, 2), renumber(3, 2)), (0, 1, 3));
    }

    #[test]
    fn an_empty_home_gives_an_empty_table() {
        let tmp = Tmp::new("empty");
        let s = scan(&tmp.global(), None, &|_| false);
        assert!(s.supported && s.skills.is_empty() && s.rules.is_empty());
        assert!(s.subagents.is_empty() && s.notes.is_empty() && s.extras.is_empty());
        assert_eq!(s.agents.len(), 5);
        assert!(s.agents.iter().all(|a| !a.present));

        // A config folder or a found command makes the agent "present".
        std::fs::create_dir_all(tmp.home().join(".codex")).unwrap();
        let s = scan(&tmp.global(), None, &|tool| tool == "agy");
        let present: Vec<&str> = s
            .agents
            .iter()
            .filter(|a| a.present)
            .map(|a| a.id)
            .collect();
        assert_eq!(present, ["codex", "antigravity"]);
    }

    #[test]
    fn a_folder_inside_a_repository_says_that_more_is_read() {
        let tmp = Tmp::new("inrepo");
        let proj = tmp.0.join("proj");
        std::fs::create_dir_all(&proj).unwrap();
        let about_repo = |l: &Layout| -> Vec<&'static str> {
            scan(l, None, &|_| false)
                .notes
                .iter()
                .filter(|n| n.text.contains("inside the repository"))
                .map(|n| n.kind)
                .collect()
        };
        // No repository at all, and the user's own files: nothing to say.
        assert_eq!(repo_above(&proj), None);
        assert!(about_repo(&tmp.project()).is_empty());

        // `.git` is a folder, or a file in a linked worktree.
        put(&tmp.0.join(".git"), "gitdir: elsewhere\n");
        assert_eq!(repo_above(&proj), Some(tmp.0.clone()));
        assert_eq!(about_repo(&tmp.project()), ["skills", "rules"]);
        assert!(about_repo(&tmp.global()).is_empty());
        let s = scan(&tmp.project(), None, &|_| false);
        assert!(
            s.notes[0].text.contains(&show(&tmp.0)),
            "{}",
            s.notes[0].text
        );

        // The open folder is the top of a repository of its own.
        std::fs::create_dir_all(proj.join(".git")).unwrap();
        assert_eq!(repo_above(&proj), None);
        assert!(about_repo(&tmp.project()).is_empty());
    }

    /// Reads the real home folder and prints a summary. Changes nothing:
    /// `cargo test --lib agentcfg::tests::live -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn live() {
        let root = std::env::var_os("PLAYDOWN_AGENTCFG_ROOT").map(PathBuf::from);
        let (layout, _) = current(root.as_deref()).unwrap();
        let s = scan(&layout, None, &|tool| {
            crate::proc::find_tool(tool).is_some()
        });
        for a in &s.agents {
            println!("{:12} present={} {}", a.id, a.present, a.dir);
        }
        for (kind, rows) in [
            ("skill", &s.skills),
            ("rule", &s.rules),
            ("subagent", &s.subagents),
        ] {
            for r in rows {
                let ro = if r.read_only.is_some() {
                    " (read only)"
                } else {
                    ""
                };
                println!("{kind:8} {:34} {:?}{ro}", r.name, states(r));
            }
        }
        for n in &s.notes {
            println!("note  {:9} {:?} {}", n.kind, n.agent, n.text);
        }
        for e in &s.extras {
            println!("extra {:9} {:?} {} [{}]", e.kind, e.agent, e.text, e.path);
        }
    }
}
