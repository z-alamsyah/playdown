//! Agent setup: one table of the skills, rules and subagents that each coding
//! agent on this computer reads (Claude Code, Codex, OpenCode, Copilot CLI,
//! Antigravity).
//!
//! Everything is worked out from the files on disk each time a client asks.
//! There is no copy of its own, no cache, no watcher and no background work.
//!
//! A change is asked for by naming the item and the agent, never a path
//! (`Intent`). `agentcfg_plan` works out the steps without touching anything,
//! the client shows them, and `agentcfg_apply` works them out again and carries
//! them out only if the files are still as the plan saw them. Skills and
//! rules can be changed this way; subagents are only shown.
//!
//! Which agent reads which folder is written down once, in the maps at the
//! top of `skills.rs`, `rules.rs` and `subagents.rs`. Agents change often, so
//! each entry names the docs page it came from and the day it was checked:
//! keeping up should mean editing those maps and nothing else.

/// A struct that is sent as an object, with its fields under their own names.
macro_rules! sent {
    ($(#[$of:meta])* $see:vis struct $name:ident {
        $($(#[$about:meta])* $seen:vis $field:ident: $what:ty),+ $(,)?
    }) => {
        $(#[$of])* $see struct $name { $($(#[$about])* $seen $field: $what),+ }

        impl serde::Serialize for $name {
            fn serialize<S: serde::Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
                use serde::ser::SerializeMap;
                let mut map = to.serialize_map(None)?;
                $(map.serialize_entry(stringify!($field), &self.$field)?;)+
                map.end()
            }
        }
    };
}

mod backups;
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

use crate::desk::off_the_loop;
use crate::env::{self, Env, Vars};
use crate::files::trash;
use repo::Repo;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::sync::Mutex;

const BAD: &str = "bad arguments";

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
    /// The engine's own folder: where a skill came from, backups, and fetched
    /// copies.
    pub playdown: PathBuf,
    /// User-level CLAUDE.md files. A project under the home folder has them
    /// "above" it, and they must not count as project files.
    pub user_claude_md: Vec<PathBuf>,
}

impl Layout {
    /// `env` gives a folder that the person has set.
    pub(crate) fn new(
        home: &Path,
        playdown: &Path,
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
            playdown: playdown.into(),
            claude,
            user_claude_md,
        }
    }
}

// ---- what a client gets ---------------------------------------------------

sent! {
#[derive(Default)]
pub(crate) struct Scan {
    /// This version relies on symlinks.
    supported: bool,
    /// The stand-in home folder of a debug build, before 2.0.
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
}

sent! {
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
}

sent! {
/// One skill, rule or subagent.
#[derive(Default)]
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
}

sent! {
pub(crate) struct Cell {
    /// "on" | "off" | "differs" | "unknown"
    pub state: &'static str,
    /// "claude" when OpenCode gets the rule from Claude Code's file.
    pub via: Option<&'static str>,
    pub locked: Option<String>,
}
}

sent! {
/// Where a copy of the item is.
#[derive(Default)]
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
}

sent! {
pub(crate) struct Source {
    /// "repo" | "skills-cli" | "plugin" | "synced"
    pub kind: &'static str,
    pub label: String,
}
}

sent! {
/// Something the user should know: a trap or a limit, never an error.
pub(crate) struct Note {
    /// "skills" | "rules" | "subagents"
    pub kind: &'static str,
    pub agent: Option<&'static str>,
    pub text: String,
    /// A client can offer to put this right: "link_agents_md".
    pub fix: Option<&'static str>,
}
}

sent! {
/// Read by an agent too, but not handled in this table.
pub(crate) struct Extra {
    pub kind: &'static str,
    pub agent: Option<&'static str>,
    pub text: String,
    pub path: String,
}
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
pub(crate) fn scan(l: &Layout, found: &dyn Fn(&str) -> bool) -> Scan {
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
        sandbox: None,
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

// ---- changes ---------------------------------------------------------------

/// What the user asks for. It names the item and the agent, never a path:
/// which files that means is worked out here, from the disk.
pub(crate) enum Intent {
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
    fn of(said: &Value) -> Option<Intent> {
        let text = |key: &str| said[key].as_str().map(str::to_string);
        let on = || said["on"].as_bool();
        let agents = || -> Option<Vec<String>> {
            let all = said["agents"].as_array()?.iter();
            all.map(|agent| agent.as_str().map(str::to_string))
                .collect()
        };
        Some(match said["do"].as_str()? {
            "skill_set" => Intent::SkillSet {
                name: text("name")?,
                agent: text("agent")?,
                on: on()?,
            },
            "skill_keep" => Intent::SkillKeep {
                name: text("name")?,
                keep: said["keep"].as_u64()? as usize,
            },
            "skill_delete" => Intent::SkillDelete {
                name: text("name")?,
            },
            "skill_adopt" => Intent::SkillAdopt { row: text("row")? },
            "rule_set" => Intent::RuleSet {
                title: text("title")?,
                agent: text("agent")?,
                on: on()?,
                text: text("text"),
            },
            "rule_keep" => Intent::RuleKeep {
                title: text("title")?,
                text: text("text")?,
            },
            "rule_put" => Intent::RulePut {
                title: text("title")?,
                body: text("body")?,
                agents: agents()?,
            },
            "rule_delete" => Intent::RuleDelete {
                title: text("title")?,
            },
            "rule_link_agents_md" => Intent::RuleLinkAgentsMd,
            _ => return None,
        })
    }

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

// ---- the commands ----------------------------------------------------------

pub struct Setup {
    env: Arc<Env>,
    person: PathBuf,
    /// The engine's own folder.
    home: PathBuf,
    /// One change at a time, whoever asks for it.
    changes: Arc<Mutex<()>>,
    repo: Arc<Repo>,
}

/// Where a command looks.
struct Looked {
    l: Layout,
    vars: Option<Vars>,
}

impl Looked {
    fn scan(&self) -> Value {
        let found = |tool: &str| env::find(self.vars.as_ref(), tool).is_some();
        json!(scan(&self.l, &found))
    }

    /// The table after a change, a line to show, and the files that have a new
    /// text: clients that show them read them again.
    fn changed(&self, message: impl Into<String>, touched: Vec<String>) -> Value {
        json!({ "scan": self.scan(), "message": message.into(), "touched": touched })
    }

    fn run(&self, steps: &[ops::Op]) -> Result<(), String> {
        self.with_trash(|env| ops::run(&self.l, steps, env))
    }

    fn with_trash<T>(&self, work: impl FnOnce(&ops::Env) -> T) -> T {
        work(&ops::Env {
            trash: &|path| trash::take(path, &self.l.home),
            copy_moves: false,
        })
    }
}

fn text<'a>(args: &'a Value, key: &str) -> Result<&'a str, String> {
    args[key].as_str().ok_or(BAD.into())
}

impl Setup {
    pub fn new(home: &Path, person: &Path, env: Arc<Env>) -> Setup {
        let setup = Setup {
            env,
            person: person.into(),
            home: home.into(),
            changes: Arc::default(),
            repo: Arc::default(),
        };
        // Of an engine that was killed.
        setup.clear();
        setup
    }

    /// Of the person's own files, or of a project.
    fn layout(&self, root: Option<&Path>, vars: Option<&Vars>) -> Layout {
        let set = |name: &str| env::folder(vars, name);
        Layout::new(&self.person, &self.home, root, &set)
    }

    fn clear(&self) {
        let l = self.layout(None, None);
        repo::clear(&l);
        rule_ops::clear_diffs(&l);
    }

    /// When the engine ends: no git, no half of a change, no fetched copy and no
    /// file to compare stays behind.
    pub async fn end(&self) {
        self.repo.job.close().await;
        std::mem::forget(self.changes.clone().lock_owned().await);
        self.clear();
    }

    pub fn knows(cmd: &str) -> bool {
        cmd.starts_with("agentcfg_")
    }

    async fn look(&self, args: &Value) -> Result<Looked, String> {
        let root = args["root"].as_str().map(PathBuf::from);
        let vars = self.env.last().await;
        let l = self.layout(root.as_deref(), vars.as_ref());
        // Not the person's own files instead: those would be the wrong ones.
        let there = off_the_loop(move || root.is_none_or(|r| r.is_absolute() && r.is_dir()));
        match there.await? {
            true => Ok(Looked { l, vars }),
            false => Err("The project folder is not there any more.".into()),
        }
    }

    /// Work that changes something. It is done to its end, whatever becomes of who
    /// asked for it.
    async fn change(
        &self,
        work: impl FnOnce() -> Result<Value, String> + Send + 'static,
    ) -> Result<Value, String> {
        let turn = self.changes.clone().lock_owned().await;
        off_the_loop(move || {
            let _turn = turn;
            work()
        })
        .await?
    }

    pub async fn answer(&self, cmd: &str, args: Value) -> Result<Value, String> {
        if cmd == "agentcfg_repo_cancel" {
            return self.cancel(args["session"].as_str()).await;
        }
        let at = self.look(&args).await?;
        let intent = || Intent::of(&args["intent"]).ok_or(BAD);
        match cmd {
            "agentcfg_scan" => off_the_loop(move || at.scan()).await,
            "agentcfg_plan" => {
                let intent = intent()?;
                off_the_loop(move || Ok(json!(ops::Plan::of(&at.l, &intent.draft(&at.l)?)))).await?
            }
            "agentcfg_apply" => {
                let (intent, token) = (intent()?, text(&args, "token")?.to_string());
                self.change(move || apply(&at, &intent, &token)).await
            }
            "agentcfg_rule_diff" => {
                let said = |key| text(&args, key).map(str::to_string);
                let (title, a, b) = (said("title")?, said("a")?, said("b")?);
                let files = off_the_loop(move || rule_ops::diff_files(&at.l, &title, &a, &b));
                Ok(json!(files.await??))
            }
            "agentcfg_backups" => off_the_loop(move || backups::list(&at.l)).await,
            "agentcfg_restore" => {
                let id = text(&args, "id")?.to_string();
                self.change(move || {
                    let steps = backups::steps(&at.l, &id)?;
                    let touched = ops::written(&steps);
                    at.run(&steps)?;
                    let said = format!("Restored {}.", backups::named(&at.l, &steps));
                    Ok(at.changed(said, touched))
                })
                .await
            }
            "agentcfg_repo_fetch" => {
                let source = text(&args, "source")?;
                let list = self.repo.fetch(Arc::new(at.l), source, at.vars).await?;
                Ok(json!(list))
            }
            "agentcfg_repo_install" => self.install(at, &args).await,
            _ => Err(format!("not in this engine yet: {cmd}")),
        }
    }

    async fn install(&self, at: Looked, args: &Value) -> Result<Value, String> {
        let _turn = self.repo.job.begin().map_err(|_| repo::BUSY)?;
        let session = self.repo.session(text(args, "session")?)?;
        let picks = args["picks"].as_array().ok_or(BAD)?.iter();
        let picks = picks.map(|pick| pick.as_str().map(str::to_string));
        let picks: Vec<String> = picks.collect::<Option<_>>().ok_or(BAD)?;
        let replace = args["replace"] == true;
        let of = session.clone();
        let done = self.change(move || {
            let install = |env: &ops::Env| repo::install(&at.l, &of, &picks, replace, env);
            Ok(at.changed(at.with_trash(install)?, Vec::new()))
        });
        let done = done.await?;
        self.repo.forget(&session.id);
        Ok(done)
    }

    /// Without a session: stop the fetch that is running. With one: remove the copy
    /// that it left, because nobody wants to choose from it anymore.
    async fn cancel(&self, session: Option<&str>) -> Result<Value, String> {
        match session {
            None => self.repo.job.stop(),
            Some(id) => {
                let l = Arc::new(self.layout(None, None));
                self.repo.discard(&l, id).await;
            }
        }
        Ok(Value::Null)
    }
}

/// Carry a change out, if the files are still as the plan with this token saw them.
fn apply(at: &Looked, intent: &Intent, token: &str) -> Result<Value, String> {
    let draft = intent.draft(&at.l)?;
    if let Some(why) = draft.blocked {
        return Err(why);
    }
    if draft.token() != token {
        return Err(ops::CHANGED.into());
    }
    let touched = ops::written(&draft.ops);
    at.run(&draft.ops)?;
    let message = match intent.about_a_skill() {
        true => "Done. Some agents only notice in a new session.",
        false => "Saved. Agents read rule files when a session starts.",
    };
    Ok(at.changed(message, touched))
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
            Layout::new(&self.home(), &self.0.join("own"), None, &|_| None)
        }

        pub(crate) fn project(&self) -> Layout {
            let root = self.0.join("proj");
            Layout::new(&self.home(), &self.0.join("own"), Some(&root), &|_| None)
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
        let own = Path::new("/h/.playdown");
        let l = Layout::new(home, own, None, &|_| None);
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
        let l = Layout::new(home, own, Some(Path::new("/p")), &env);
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
        let s = scan(&tmp.global(), &|_| false);
        assert!(s.supported && s.skills.is_empty() && s.rules.is_empty());
        assert!(s.subagents.is_empty() && s.notes.is_empty() && s.extras.is_empty());
        assert_eq!(s.agents.len(), 5);
        assert!(s.agents.iter().all(|a| !a.present));

        // A config folder or a found command makes the agent "present".
        std::fs::create_dir_all(tmp.home().join(".codex")).unwrap();
        let s = scan(&tmp.global(), &|tool| tool == "agy");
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
            scan(l, &|_| false)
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
        let s = scan(&tmp.project(), &|_| false);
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
}
