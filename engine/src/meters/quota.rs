//! What is left of the plans of many agents, through quota-axi (MIT,
//! github.com/kunchenguid/quota-axi): a program of its own that the person
//! installs, and that runs for a moment when someone asks.
//!
//! Each provider has another way to ask for this, and changes it now and then.
//! quota-axi keeps up with them all. What it may do is little:
//!
//! - it reads the logins that the agents have on this computer, and asks each
//!   provider with its own. The engine never sees one, only the answer, which it
//!   keeps in memory for a minute;
//! - macOS asks the person before it may read the Keychain, once;
//! - it renews no login, and does not update itself. This version is installed,
//!   and nothing in the package runs for that;
//! - only the providers that the person has chosen are asked;
//! - what it keeps is in the engine's folder, and goes when it is uninstalled.

use super::accounts::Folders;
use crate::desk::off_the_loop;
use crate::env::{self, Env, Vars};
use crate::home::private_dir;
use crate::tool::{self, Job, Output, Turn};
use serde_json::{json, Value};
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::process::Command;

/// The one that this was tested with.
const VERSION: &str = "0.1.74";
/// What it needs.
const NODE: [u32; 3] = [22, 19, 0];
const NO_NODE: &str = "quota-axi needs Node.js 22.19 or newer";

/// All that it can ask, under the names that people know.
const PROVIDERS: &[(&str, &str)] = &[
    ("claude", "Claude Code"),
    ("codex", "Codex"),
    ("cursor", "Cursor"),
    ("copilot", "GitHub Copilot"),
    ("grok", "Grok"),
    ("kimi", "Kimi"),
    ("zai", "Z.AI"),
    ("agy", "Antigravity"),
    ("alibaba", "Alibaba"),
    ("opencode-go", "OpenCode Go"),
    ("commandcode", "Command Code"),
    ("minimax", "MiniMax"),
    ("mimo", "MiMo"),
    ("deepseek", "DeepSeek"),
    ("openrouter", "OpenRouter"),
    ("elevenlabs", "ElevenLabs"),
    ("devin", "Devin"),
    ("muse", "Muse"),
    ("higgsfield", "Higgsfield"),
];
/// Those whose login can be where macOS asks the person first.
const KEYCHAIN: &[&str] = &["claude", "cursor", "copilot", "muse"];
/// Which login an agent uses: the variable for its folder, and that in which
/// quota-axi gets a list of further ones.
const VARIABLES: &[(&str, &str, &str)] = &[
    ("claude", "CLAUDE_CONFIG_DIR", "QUOTA_AXI_CLAUDE_PROFILES"),
    ("codex", "CODEX_HOME", "QUOTA_AXI_CODEX_HOMES"),
];

const INSTALLS: Duration = Duration::from_secs(10 * 60);
const INSTALLS_NODE: Duration = Duration::from_secs(20 * 60);
/// It gives each provider 15 seconds, and asks several at once.
const READS: Duration = Duration::from_secs(60);
const LOOKS: Duration = Duration::from_secs(20);
/// The person reads what macOS asks, and answers.
const ASKS: Duration = Duration::from_secs(120);
/// The most that it says.
const MOST: usize = 4 << 20;

/// Providers do not like to be asked more often.
const KEPT: Duration = Duration::from_secs(60);
/// How long `limits` waits for a new answer. After that it takes the last one.
const PATIENCE: Duration = Duration::from_secs(8);

fn name_of(id: &str) -> Option<&'static str> {
    let known = PROVIDERS.iter().find(|(known, _)| *known == id);
    known.map(|(_, name)| *name)
}

fn variables(id: &str) -> Option<(&'static str, &'static str)> {
    let known = VARIABLES.iter().find(|(known, ..)| *known == id);
    known.map(|(_, one, list)| (*one, *list))
}

#[derive(Debug, Clone, PartialEq)]
struct Node {
    path: PathBuf,
    version: [u32; 3],
}

impl Node {
    fn is_new_enough(&self) -> bool {
        self.version >= NODE
    }

    fn said(&self) -> String {
        let [major, minor, patch] = self.version;
        format!("{major}.{minor}.{patch}")
    }
}

/// An answer of the providers.
struct Said {
    at: Instant,
    /// Who was asked.
    of: (Vec<&'static str>, Folders),
    rows: Result<Value, String>,
}

pub struct Quota {
    /// Where the engine keeps such programs.
    tools: PathBuf,
    person: PathBuf,
    env: Arc<Env>,
    node: tokio::sync::Mutex<Option<Node>>,
    last: Mutex<Option<Said>>,
    installs: Job,
    installs_node: Job,
    reads: Job,
    looks: Job,
    asks: Job,
}

impl Quota {
    pub fn new(tools: PathBuf, person: PathBuf, env: Arc<Env>) -> Quota {
        Quota {
            tools,
            person,
            env,
            node: tokio::sync::Mutex::default(),
            last: Mutex::default(),
            installs: Job::default(),
            installs_node: Job::default(),
            reads: Job::default(),
            looks: Job::default(),
            asks: Job::default(),
        }
    }

    fn folder(&self) -> PathBuf {
        self.tools.join("quota-axi")
    }

    /// What it remembers: apart from that of one the person has themselves.
    fn cache(&self) -> PathBuf {
        self.tools.join("quota-axi-cache")
    }

    /// The newest Node.js of this computer, whether or not it is new enough.
    async fn node(&self) -> Option<Node> {
        let mut known = self.node.lock().await;
        if let Some(node) = known.as_ref() {
            if node.is_new_enough() && node.path.is_file() {
                return Some(node.clone());
            }
        }
        let mut newest: Option<Node> = None;
        for path in nodes(&self.person, self.env.last().await.as_ref()) {
            let mut command = Command::new(&path);
            let said = tool::run(command.arg("--version"), Duration::from_secs(5), 100).await;
            let version = said.ok().and_then(|said| version(&said.out));
            let newer = newest.as_ref().map(|node| node.version) < version;
            if let Some(version) = version.filter(|_| newer) {
                newest = Some(Node { path, version });
            }
        }
        known.clone_from(&newest);
        newest
    }

    async fn good_node(&self) -> Result<Node, String> {
        match self.node().await {
            Some(node) if node.is_new_enough() => Ok(node),
            Some(node) => Err(format!("{NO_NODE}; the newest found is {}", node.said())),
            None => Err(format!("{NO_NODE}, and none was found")),
        }
    }

    pub async fn status(&self) -> Value {
        let node = self.node().await;
        let provider = |(id, name): &(&str, &str)| json!({ "id": id, "name": name });
        json!({
            "version": VERSION,
            "installed": installed(&self.folder()),
            "node": node.as_ref().map(Node::said),
            "node_ok": node.as_ref().is_some_and(Node::is_new_enough),
            "brew": self.env.known_program("brew").await.is_some(),
            "installing": self.installs.is_running(),
            "node_installing": self.installs_node.is_running(),
            "providers": PROVIDERS.iter().map(provider).collect::<Vec<_>>(),
        })
    }

    /// Into a new folder, which takes the place of the old one when all of it is
    /// there.
    pub async fn install(&self) -> Result<Value, String> {
        let turn = self.installs.begin()?;
        let node = self.good_node().await?;
        let npm = npm(&node.path).ok_or("npm was not found beside Node.js")?;
        let new = self.folder().with_extension("part");
        remove(&new).await?;
        private_dir(&new).map_err(|e| format!("could not make {}: {e}", new.display()))?;
        let mut command = Command::new(&node.path);
        command
            .arg(npm)
            .args(["install", "--prefix"])
            .arg(&new)
            .arg(format!("quota-axi@{VERSION}"))
            .args([
                "--ignore-scripts",
                "--omit=dev",
                "--no-audit",
                "--no-fund",
                "--no-update-notifier",
                "--loglevel=error",
            ])
            .current_dir(&new);
        self.set_path(&mut command, &node).await;
        let done = turn.run(&mut command, INSTALLS, MOST).await;
        let done = done.and_then(|said| match installed(&new).as_deref() {
            _ if !said.ok => Err(said.end_of_why(4)),
            Some(VERSION) => Ok(()),
            _ => Err("npm finished, but quota-axi is not complete".into()),
        });
        if let Err(why) = done {
            let _ = remove(&new).await;
            return Err(why);
        }
        // Not while the old one runs.
        let _reads = self.reads.turn().await;
        remove(&self.folder()).await?;
        fs::rename(&new, self.folder()).map_err(|e| e.to_string())?;
        Ok(json!(VERSION))
    }

    /// With Homebrew, where there is one.
    pub async fn install_node(&self) -> Result<Value, String> {
        let turn = self.installs_node.begin()?;
        let brew = self.env.program("brew").await.ok_or(
            "Homebrew is needed to install Node.js: get it from brew.sh, or Node.js 22.19 or newer from nodejs.org",
        )?;
        let mut command = brew.command();
        command
            .args(["install", "node"])
            .env("HOMEBREW_NO_ENV_HINTS", "1");
        let said = turn.run(&mut command, INSTALLS_NODE, MOST).await?;
        if !said.ok {
            return Err(said.end_of_why(4));
        }
        Ok(json!(self.good_node().await?.said()))
    }

    /// `None`: there is no such work.
    pub fn stop(&self, work: Option<&str>) -> Option<()> {
        match work? {
            "install" => self.installs.stop(),
            "node" => self.installs_node.stop(),
            _ => return None,
        }
        Some(())
    }

    /// With all that it remembers, also that it may read the Keychain.
    pub async fn uninstall(&self) -> Result<Value, String> {
        let _nobody = [
            self.installs.end().await,
            self.reads.end().await,
            self.looks.end().await,
            self.asks.end().await,
        ];
        *self.last.lock().unwrap() = None;
        remove(&self.folder()).await?;
        remove(&self.cache()).await?;
        Ok(Value::Null)
    }

    /// End all of it, for good.
    pub async fn end(&self) {
        for job in [
            &self.installs,
            &self.installs_node,
            &self.reads,
            &self.looks,
            &self.asks,
        ] {
            job.close().await;
        }
    }

    async fn set_path(&self, command: &mut Command, node: &Node) {
        // Its own Node.js first. Then the agents: it asks some of them.
        let folders = [
            node.path.parent().unwrap_or(Path::new("/")).to_path_buf(),
            "/opt/homebrew/bin".into(),
            "/usr/local/bin".into(),
            self.person.join(".local/bin"),
        ];
        if let Some(path) = env::path_with(folders, self.env.last().await.as_ref()) {
            command.env("PATH", path);
        }
    }

    fn is_installed(&self) -> Result<(), String> {
        let there = installed(&self.folder()).is_some();
        there
            .then_some(())
            .ok_or("quota-axi is not installed".into())
    }

    /// `quota-axi` with these words after it.
    async fn command(&self, args: &[&str]) -> Result<Command, String> {
        self.is_installed()?;
        let node = self.good_node().await?;
        let folder = self.folder();
        let mut command = Command::new(&node.path);
        // The person may have set these where the engine was started. Without
        // them the default account is always the usual folder.
        for (_, one, list) in VARIABLES {
            command.env_remove(one).env_remove(list);
        }
        command
            .env_remove("CLAUDE_SECURESTORAGE_CONFIG_DIR")
            .env_remove("QUOTA_AXI_CLAUDE_SWAP")
            .arg(program(&folder))
            .args(args)
            .env("XDG_CACHE_HOME", self.cache())
            .env("NO_COLOR", "1")
            .current_dir(folder);
        self.set_path(&mut command, &node).await;
        Ok(command)
    }

    /// Which logins there are. Nobody is asked for that.
    pub async fn auth(&self, folders: &Folders) -> Result<Value, String> {
        let turn = self.looks.turn().await;
        let mut rows = Vec::new();
        for (id, state) in self.look(&turn, None).await? {
            let row = |state: &str, folder: Option<&str>| json!({ "id": id, "name": name_of(id), "state": state, "folder": folder });
            rows.push(row(state, None));
            for folder in folders.for_provider(id) {
                let found = self.look(&turn, Some((id, folder))).await?;
                let found = found.iter().find(|(of, _)| *of == id);
                rows.push(row(found.map_or("none", |(_, state)| state), Some(folder)));
            }
        }
        Ok(rows.into())
    }

    /// `only`: the login of one provider in this folder.
    async fn look(
        &self,
        turn: &Turn<'_>,
        only: Option<(&str, &str)>,
    ) -> Result<Vec<(&'static str, &'static str)>, String> {
        let mut args = vec!["auth", "--json"];
        if let Some((id, _)) = only {
            args.extend(["--provider", id]);
        }
        let mut command = self.command(&args).await?;
        if let Some((id, folder)) = only {
            if let Some((variable, _)) = variables(id) {
                command.env(variable, folder);
            }
        }
        let said = turn.run(&mut command, LOOKS, MOST).await?;
        logins(&said.out).ok_or_else(|| said.end_of_why(3))
    }

    /// Ask the providers, or take what they said within the last minute. `anew`:
    /// not if that was no answer.
    ///
    /// It goes on when nobody waits for it any more: the next one has it then.
    pub async fn read(
        self: &Arc<Self>,
        providers: &[String],
        folders: Folders,
        anew: bool,
    ) -> Result<Value, String> {
        self.is_installed()?;
        // In one order, and only those that are known.
        let ids = PROVIDERS.iter().map(|(id, _)| *id);
        let ids: Vec<&str> = ids.filter(|id| providers.iter().any(|p| p == id)).collect();
        if ids.is_empty() {
            return Ok(json!([]));
        }
        let quota = self.clone();
        let reads = tokio::spawn(async move {
            let turn = quota.reads.turn().await;
            let of = (ids, folders);
            if let Some(said) = quota.last.lock().unwrap().as_ref() {
                let good = said.rows.is_ok() || !anew;
                if said.of == of && said.at.elapsed() < KEPT && good {
                    return said.rows.clone();
                }
            }
            let args = ["--max-age", "60"];
            let rows = quota.ask(&turn, READS, &of.0, &args, &of.1, None).await;
            if turn.is_stopped() {
                return rows;
            }
            *quota.last.lock().unwrap() = Some(Said {
                at: Instant::now(),
                of,
                rows: rows.clone(),
            });
            rows
        });
        reads.await.map_err(|e| e.to_string())?
    }

    /// Like `read`, but not for longer than a phone wants to wait.
    pub async fn known(self: &Arc<Self>, providers: &[String], folders: Folders) -> Option<Value> {
        let read = self.read(providers, folders, false);
        if let Ok(rows) = tokio::time::timeout(PATIENCE, read).await {
            return rows.ok();
        }
        let last = self.last.lock().unwrap();
        last.as_ref().and_then(|said| said.rows.clone().ok())
    }

    /// Ask one provider, and have macOS ask the person for its login.
    pub async fn allow(
        &self,
        provider: &str,
        folder: Option<&str>,
        folders: &Folders,
    ) -> Result<Value, String> {
        self.is_installed()?;
        let id = KEYCHAIN.iter().find(|id| **id == provider);
        let id = *id.ok_or("this provider keeps nothing in the Keychain")?;
        if folder.is_some_and(|wanted| !folders.for_provider(id).any(|known| known == wanted)) {
            return Err("no such account folder".into());
        }
        let turn = self.asks.begin()?;
        let args = ["--allow-keychain-prompt", "--max-age", "0"];
        let none = Folders::default();
        // As the agent itself would be told of it: what it has in the Keychain is
        // named after its folder.
        let mut rows = self.ask(&turn, ASKS, &[id], &args, &none, folder).await?;
        for row in rows.as_array_mut().into_iter().flatten() {
            row["folder"] = json!(folder);
        }
        // What it could not read before it can now.
        *self.last.lock().unwrap() = None;
        Ok(rows)
    }

    /// One report. `folders`: also of these accounts. `instead`: of this one, not
    /// of the default one.
    async fn ask(
        &self,
        turn: &Turn<'_>,
        within: Duration,
        ids: &[&str],
        more: &[&str],
        folders: &Folders,
        instead: Option<&str>,
    ) -> Result<Value, String> {
        let list = ids.join(",");
        // `--full` says which folder and which account a row is of.
        let mut args = vec!["--json", "--full", "--no-credential-refresh"];
        args.extend(["--provider", &list]);
        args.extend(more);
        let mut command = self.command(&args).await?;
        for id in ids {
            let Some((one, several)) = variables(id) else {
                continue;
            };
            let own: Vec<&str> = folders.for_provider(id).collect();
            if !own.is_empty() {
                command.env(several, own.join(":"));
            }
            if let Some(folder) = instead {
                command.env(one, folder);
            }
        }
        let said: Output = turn.run(&mut command, within, MOST).await?;
        // It says that it failed when every provider did, and has a report still.
        rows(&said.out, folders).ok_or_else(|| said.end_of_why(3))
    }
}

/// A folder with all that is in it, which can be a lot.
async fn remove(folder: &Path) -> Result<(), String> {
    let gone = folder.to_path_buf();
    match off_the_loop(move || fs::remove_dir_all(gone)).await? {
        Err(e) if e.kind() != ErrorKind::NotFound => {
            Err(format!("could not remove {}: {e}", folder.display()))
        }
        _ => Ok(()),
    }
}

fn program(folder: &Path) -> PathBuf {
    folder.join("node_modules/quota-axi/dist/bin/quota-axi.js")
}

/// The version in there, if all of it is.
fn installed(folder: &Path) -> Option<String> {
    let about = fs::read(folder.join("node_modules/quota-axi/package.json")).ok()?;
    let about: Value = serde_json::from_slice(&about).ok()?;
    let version = about["version"].as_str()?.to_string();
    program(folder).is_file().then_some(version)
}

/// Every Node.js that this computer may have. Those of the version managers are
/// only on the PATH of a shell.
fn nodes(person: &Path, vars: Option<&Vars>) -> Vec<PathBuf> {
    let mut all: Vec<PathBuf> = env::find(vars, "node").into_iter().collect();
    all.push("/opt/homebrew/bin/node".into());
    all.push("/usr/local/bin/node".into());
    all.push(person.join(".volta/bin/node"));
    for (versions, node) in [
        (".nvm/versions/node", "bin/node"),
        (".local/share/fnm/node-versions", "installation/bin/node"),
        (".asdf/installs/nodejs", "bin/node"),
        (".local/share/mise/installs/node", "bin/node"),
    ] {
        let entries = fs::read_dir(person.join(versions)).into_iter().flatten();
        all.extend(entries.flatten().map(|entry| entry.path().join(node)));
    }
    let mut found: Vec<PathBuf> = Vec::new();
    for node in all {
        if tool::is_runnable(&node) && !found.contains(&node) {
            found.push(node);
        }
    }
    found
}

/// "v22.19.0"
fn version(said: &[u8]) -> Option<[u32; 3]> {
    let said = std::str::from_utf8(said).ok()?.trim();
    let mut parts = said.trim_start_matches('v').splitn(3, '.').map(|part| {
        let end = part.find(|c: char| !c.is_ascii_digit());
        part[..end.unwrap_or(part.len())].parse().ok()
    });
    Some([parts.next()??, parts.next()??, parts.next()??])
}

/// The npm that came with a Node.js. It is run by that one, not by whichever is
/// first on a PATH.
fn npm(node: &Path) -> Option<PathBuf> {
    let real = fs::canonicalize(node).unwrap_or_default();
    let found = [node, &real]
        .into_iter()
        .filter_map(|node| node.parent())
        .flat_map(|folder| {
            let own = "node_modules/npm/bin/npm-cli.js";
            [folder.join("../lib").join(own), folder.join(own)]
        })
        .find(|path| path.is_file());
    found
}

/// `auth --json`: the logins that each provider has here, never what is in them.
/// Of several the best counts.
fn logins(said: &[u8]) -> Option<Vec<(&'static str, &'static str)>> {
    let said: Value = serde_json::from_slice(said).ok()?;
    let mut all: Vec<(&str, &str)> = Vec::new();
    for provider in said["auth"].as_array()? {
        let known = PROVIDERS.iter().find(|(id, _)| provider["provider"] == *id);
        let Some((id, _)) = known else {
            continue;
        };
        let state = login(&provider["sources"]);
        match all.iter_mut().find(|(of, _)| of == id) {
            Some((_, before)) if rank(state) < rank(before) => *before = state,
            Some(_) => {}
            None => all.push((id, state)),
        }
    }
    Some(all)
}

fn rank(state: &str) -> Option<usize> {
    let best_first = ["found", "keychain", "expired", "none"];
    best_first.iter().position(|known| *known == state)
}

fn login(sources: &Value) -> &'static str {
    let any =
        |is: &dyn Fn(&Value) -> bool| sources.as_array().is_some_and(|all| all.iter().any(is));
    let there = |source: &Value| source["credentialPresent"] == true;
    if any(&|source| source["status"] == "available") {
        "found"
    } else if any(&|source| there(source) && source["error"] == "keychain_prompt_required") {
        "keychain"
    } else if any(&|source| source["status"] == "expired") {
        "expired"
    } else if any(&there) {
        "found"
    } else {
        "none"
    }
}

/// The report, as far as a client gets it. A provider that is not known here is
/// left out.
fn rows(said: &[u8], folders: &Folders) -> Option<Value> {
    let said: Value = serde_json::from_slice(said).ok()?;
    let all = said["providers"].as_array()?.iter();
    Some(all.filter_map(|of| row(of, folders)).collect())
}

fn row(of: &Value, folders: &Folders) -> Option<Value> {
    let id = of["provider"].as_str()?;
    let (name, state) = (name_of(id)?, &of["state"]);
    let account = &of["account"];
    let account = account["email"]
        .as_str()
        .or(account["organization"].as_str());
    let key = match of["accountKey"].as_str() {
        Some(key) => format!("{id}:{key}"),
        None => id.to_string(),
    };
    let own: Vec<&str> = folders.for_provider(id).collect();
    let folder = match (of["accountLocator"]["path"].as_str(), &own[..]) {
        (Some(path), _) => own.iter().find(|folder| **folder == path).copied(),
        // Alone it does not say where it is from. That of Codex has a key which
        // tells it from the default one.
        (None, [only]) if id == "codex" => {
            let key = of["accountKeys"][0].as_str().unwrap_or_default();
            key.starts_with("codex-home:").then_some(*only)
        }
        _ => None,
    };
    let windows = of["windows"].as_array().into_iter().flatten();
    Some(json!({
        "key": key,
        "id": id,
        "name": name,
        "plan": of["plan"].as_str(),
        "account": account,
        "status": state["status"].as_str().unwrap_or("error"),
        "reason": state["reason"].as_str(),
        "auth": state["authStatus"].as_str(),
        "error": state["error"].as_str(),
        "refreshed_at": state["refreshedAt"].as_str().and_then(seconds),
        "windows": windows.filter_map(window).collect::<Vec<_>>(),
        "credits": credits(&of["credits"]),
        "folder": folder,
        "not_set_up": of["notSetUp"] == true,
    }))
}

fn window(of: &Value) -> Option<Value> {
    let part = |value: &Value| value.as_f64().map(|v| (v / 100.0).clamp(0.0, 1.0));
    let spend = match (of["spentUsd"].as_f64(), of["limitUsd"].as_f64()) {
        (Some(spent), Some(most)) => {
            Some(format!("{} of {}", money(spent, "usd"), money(most, "usd")))
        }
        (Some(spent), None) => Some(format!("{} spent", money(spent, "usd"))),
        _ => None,
    };
    Some(json!({
        "id": of["id"].as_str()?,
        "label": of["label"].as_str().unwrap_or_default(),
        "kind": of["kind"].as_str().unwrap_or("unknown"),
        "left": part(&of["percentRemaining"]),
        "used": part(&of["percentUsed"]),
        "resets_at": of["resetsAt"].as_str().and_then(seconds),
        "time_left": part(&of["pace"]["timeRemainingPercent"]),
        "pace": of["pace"]["status"].as_str(),
        "spend": spend,
    }))
}

fn credits(of: &Value) -> Option<String> {
    if of["unlimited"] == true {
        return Some("unlimited".into());
    }
    let unit = of["unit"].as_str().unwrap_or("credits");
    Some(format!("{} left", money(of["remaining"].as_f64()?, unit)))
}

fn money(much: f64, unit: &str) -> String {
    match unit {
        "usd" => format!("${much:.2}"),
        "cny" => format!("\u{a5}{much:.2}"),
        _ => format!("{much:.0} credits"),
    }
}

/// "2026-12-18T09:15:00.123Z" and "...+07:00" in Unix seconds.
fn seconds(text: &str) -> Option<i64> {
    let (at, zone) = text.split_at_checked(19)?;
    let number = |from: usize, to: usize| at.get(from..to)?.parse::<i64>().ok();
    let (year, month, day) = (number(0, 4)?, number(5, 7)?, number(8, 10)?);
    let (hour, minute, second) = (number(11, 13)?, number(14, 16)?, number(17, 19)?);
    // The days since 1970, counted in years that begin in March: the day that is
    // not in every year is then the last one.
    let (year, month) = if month > 2 {
        (year, month - 3)
    } else {
        (year - 1, month + 9)
    };
    let days = 365 * year + year / 4 - year / 100 + year / 400 + (153 * month + 2) / 5 + day;
    let time = (days - 719_469) * 86_400 + hour * 3600 + minute * 60 + second;
    let zone = zone.trim_start_matches(|c: char| c == '.' || c.is_ascii_digit());
    if matches!(zone, "" | "Z" | "z") {
        return Some(time);
    }
    let (sign, zone) = zone.split_at_checked(1)?;
    let digits = zone.replace(':', "");
    let away =
        digits.get(..2)?.parse::<i64>().ok()? * 3600 + digits.get(2..4)?.parse::<i64>().ok()? * 60;
    match sign {
        "+" => Some(time - away),
        "-" => Some(time + away),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn versions_and_times_are_read() {
        assert_eq!(version(b"v22.19.0\n"), Some([22, 19, 0]));
        assert_eq!(version(b"v26.5.0-nightly"), Some([26, 5, 0]));
        assert_eq!(version(b"node"), None);
        assert!(version(b"v22.14.0").unwrap() < NODE && version(b"v24.1.0").unwrap() >= NODE);
        for (text, at) in [
            ("1970-01-01T00:00:00Z", 0),
            ("2026-12-18T09:15:30.250Z", 1_797_585_330),
            ("2026-12-18T16:15:30+07:00", 1_797_585_330),
            ("2026-12-18T04:45:30-0430", 1_797_585_330),
            ("2024-02-29T00:00:00", 1_709_164_800),
            ("2024-03-01T00:00:00Z", 1_709_251_200),
        ] {
            assert_eq!(seconds(text), Some(at), "{text}");
        }
        for bad in [
            "soon",
            "2026-12-18",
            "2026-12-18T09:15:30 later",
            "2026-12-18T09:15:30+x",
        ] {
            assert_eq!(seconds(bad), None, "{bad}");
        }
    }

    #[test]
    fn an_account_is_known_by_its_folder() {
        // As 0.1.74 says it with `--full`, and one more folder of each.
        let said = json!({ "providers": [
            {
                "provider": "claude",
                "accountKey": "profile:254c",
                "accountLocator": { "kind": "config-dir", "path": "/home/me/.claude-work" },
                "notSetUp": true,
                "state": { "status": "auth_required" },
            },
            {
                "provider": "codex",
                "accountKey": "codex-home:144b",
                "accountKeys": ["codex-home:144b"],
                "credits": { "unlimited": true },
                "state": {},
            },
        ]});
        let folders = json!({ "claude": ["/home/me/.claude-work"], "codex": ["/c"] });
        let folders = Folders::of(&folders, Path::new("/home/me"));
        let rows = rows(said.to_string().as_bytes(), &folders).unwrap();
        assert_eq!(rows[0]["key"], "claude:profile:254c");
        assert_eq!(rows[0]["folder"], "/home/me/.claude-work");
        assert_eq!(rows[0]["not_set_up"], true);
        assert_eq!(
            (&rows[1]["folder"], &rows[1]["status"]),
            (&json!("/c"), &json!("error"))
        );
        assert_eq!(rows[1]["credits"], "unlimited");
    }

    /// Someone with a made-up Node.js, and where that is.
    fn someone(name: &str) -> (Arc<Quota>, PathBuf) {
        let home = crate::home::of_a_test(name);
        let node = home.join(".volta");
        let npm = node.join("lib/node_modules/npm/bin");
        fs::create_dir_all(&npm).unwrap();
        fs::write(npm.join("npm-cli.js"), "").unwrap();
        fs::create_dir(node.join("bin")).unwrap();
        fs::write(node.join("bin/node"), include_str!("../../tests/node.sh")).unwrap();
        let may_run = fs::Permissions::from_mode(0o755);
        fs::set_permissions(node.join("bin/node"), may_run).unwrap();
        let env = Arc::new(Env::without_a_shell());
        let quota = Quota::new(home.join("tools"), home.clone(), env);
        (Arc::new(quota), node.join("bin"))
    }

    #[tokio::test]
    async fn it_is_installed_asked_and_removed() {
        let (quota, node) = someone("quota");
        let chosen = ["zai", "--allow-keychain-prompt", "claude"].map(String::from);
        let work = quota.person.join(".claude-work").display().to_string();
        let folders = Folders::of(&json!({ "claude": [work] }), &quota.person);
        let not = "quota-axi is not installed";
        assert_eq!(quota.auth(&folders).await.unwrap_err(), not);
        let read = quota.read(&chosen, folders.clone(), true).await;
        assert_eq!(read.unwrap_err(), not);

        fs::write(node.join("broken"), "").unwrap();
        let why = quota.install().await.unwrap_err();
        assert_eq!(why, "npm error code E404\nnpm error 404 Not Found");
        assert_eq!(fs::read_dir(&quota.tools).unwrap().count(), 0);
        fs::remove_file(node.join("broken")).unwrap();
        assert_eq!(quota.install().await.unwrap(), VERSION);
        assert_eq!(quota.install().await.unwrap(), VERSION, "once more");
        let status = quota.status().await;
        assert_eq!(status["installed"], VERSION);
        assert_eq!(
            (&status["node"], &status["node_ok"]),
            (&json!("99.0.1"), &json!(true))
        );
        assert_eq!(status["installing"], false);

        let rows = quota.auth(&folders).await.unwrap();
        let row = |id: &str, name: &str, state: &str, folder: Option<&str>| json!({ "id": id, "name": name, "state": state, "folder": folder });
        let known = json!([
            row("claude", "Claude Code", "keychain", None),
            row("claude", "Claude Code", "none", Some(&work)),
            row("codex", "Codex", "expired", None),
            row("zai", "Z.AI", "found", None),
            row("grok", "Grok", "none", None),
        ]);
        assert_eq!(rows, known);

        // Two that want to know at the same time are one question.
        fs::remove_file(node.join("asked")).unwrap();
        let (rows, same) = tokio::join!(
            quota.read(&chosen, folders.clone(), true),
            quota.known(&chosen, folders.clone()),
        );
        let rows = rows.unwrap();
        assert_eq!(same.as_ref(), Some(&rows));
        let asked = || fs::read_to_string(node.join("asked")).unwrap();
        let once = format!("--json --full --no-credential-refresh --provider claude,zai --max-age 60|claude=|more={work}\n");
        assert_eq!(asked(), once);
        let first = json!({
            "key": "claude:profile:db85",
            "id": "claude",
            "name": "Claude Code",
            "plan": "max",
            "account": "me@example.com",
            "status": "fresh",
            "reason": null,
            "auth": "usable",
            "error": null,
            "refreshed_at": 1_797_584_400,
            "windows": [
                {
                    "id": "five_hour",
                    "label": "5-hour",
                    "kind": "session",
                    "left": 0.6,
                    "used": 0.4,
                    "resets_at": 1_797_591_600,
                    "time_left": 0.4,
                    "pace": "ahead",
                    "spend": null,
                },
                {
                    "id": "extra",
                    "label": "Extra",
                    "kind": "monthly",
                    "left": null,
                    "used": null,
                    "resets_at": null,
                    "time_left": null,
                    "pace": null,
                    "spend": "$4.20 of $20.00",
                },
            ],
            "credits": null,
            "folder": null,
            "not_set_up": false,
        });
        assert_eq!(rows[0], first);
        assert_eq!(
            (&rows[1]["folder"], &rows[1]["not_set_up"]),
            (&json!(work), &json!(true))
        );
        assert_eq!(rows[2]["credits"], "$12.40 left");
        assert_eq!(rows.as_array().unwrap().len(), 3);
        assert_eq!(
            quota.read(&[], folders.clone(), true).await.unwrap(),
            json!([])
        );

        // The Keychain: of one account, and only of one that is known.
        let no = |provider: &'static str, folder: Option<&'static str>| {
            let (quota, folders) = (quota.clone(), folders.clone());
            async move { quota.allow(provider, folder, &folders).await.unwrap_err() }
        };
        let why = "this provider keeps nothing in the Keychain";
        assert_eq!(no("codex", None).await, why);
        assert_eq!(no("claude", Some("/etc")).await, "no such account folder");
        let rows = quota.allow("claude", Some(&work), &folders).await.unwrap();
        assert_eq!(rows[0]["folder"], work);
        let granted =
            format!("--provider claude --allow-keychain-prompt --max-age 0|claude={work}|more=\n");
        assert!(asked().ends_with(&granted), "{}", asked());
        // What was known is asked again after that.
        quota.known(&chosen, folders.clone()).await.unwrap();
        assert_eq!(asked().lines().count(), 3);

        assert_eq!(quota.uninstall().await.unwrap(), Value::Null);
        assert_eq!(fs::read_dir(&quota.tools).unwrap().count(), 0);
        assert_eq!(quota.known(&chosen, folders).await, None);
    }

    #[tokio::test]
    async fn an_install_is_stopped_with_all_of_it() {
        let (quota, node) = someone("quota-stop");
        fs::write(node.join("slow"), "").unwrap();
        let stop = async {
            let pid = loop {
                let pid = fs::read_to_string(node.join("slow")).unwrap();
                if let Ok(pid) = pid.trim().parse::<libc::pid_t>() {
                    break pid;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            };
            assert_eq!(quota.status().await["installing"], true);
            assert_eq!(quota.install().await.unwrap_err(), tool::ALREADY);
            assert!(quota.stop(Some("coffee")).is_none() && quota.stop(None).is_none());
            quota.stop(Some("install")).unwrap();
            pid
        };
        let begun = Instant::now();
        let (installed, pid) = tokio::join!(quota.install(), stop);
        assert_eq!(installed.unwrap_err(), tool::STOPPED);
        while !crate::proc::has_ended(pid) {
            assert!(begun.elapsed() < Duration::from_secs(10));
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        assert_eq!(fs::read_dir(&quota.tools).unwrap().count(), 0);
        // Once the engine ends nothing begins any more.
        quota.end().await;
        assert_eq!(quota.install().await.unwrap_err(), tool::ALREADY);
    }
}
