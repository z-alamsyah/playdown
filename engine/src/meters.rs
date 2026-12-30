//! What this computer and the agents on it have used: the processor and the
//! memory, tokens, and what is left of the plans. For every client: the commands
//! that Playdown answered before 2.0 (`frozen/rpc/` in the contract), and those of
//! the group `quota`.
//!
//! All of it is read when someone asks, and nothing is sent anywhere. Only
//! quota-axi, which the person installs, asks the providers.

mod accounts;
pub mod computer;
mod limits;
mod quota;
mod status_line;
mod usage;

use crate::desk::{off_the_loop, VIEW_ONLY};
use crate::files::is_in;
use crate::home::Home;
use crate::procs::{self, Procs};
use crate::settings::Settings;
use crate::tool;
use accounts::{Accounts, Folders};
use computer::Computer;
use quota::Quota;
use serde_json::{json, Value};
use status_line::StatusLine;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};
pub use usage::project;
use usage::Usage;

const BAD: &str = "bad arguments";

/// Answers what clients ask of these.
pub struct Meters {
    /// The home folder of the person.
    person: PathBuf,
    settings: Arc<Settings>,
    computer: Computer,
    procs: Arc<Procs>,
    /// The folder of Claude Code.
    claude: PathBuf,
    usage: Arc<Mutex<Usage>>,
    line: Arc<StatusLine>,
    accounts: Accounts,
    quota: Arc<Quota>,
}

impl Meters {
    pub fn new(home: &Home, person: &Path, settings: Arc<Settings>) -> Meters {
        let claude = own_folder("CLAUDE_CONFIG_DIR", person, ".claude");
        let line = StatusLine::new(
            home.meters(),
            home.programs().join("pd-meter"),
            claude.join("settings.json"),
        );
        Meters {
            person: person.into(),
            settings,
            computer: Computer::default(),
            procs: Arc::default(),
            claude,
            usage: Arc::default(),
            line: Arc::new(line),
            accounts: Accounts::default(),
            quota: Arc::new(Quota::new(home.tools(), person.into())),
        }
    }

    pub fn knows(cmd: &str) -> bool {
        matches!(
            cmd,
            "sys_sample"
                | "top_processes"
                | "kill_process"
                | "agent_usage"
                | "agent_meters"
                | "agent_providers"
                | "limits"
                | "agent_folder_add"
                | "agent_folders_found"
                | "claude_meter_connect"
        ) || cmd.starts_with("quota_")
    }

    /// `open`: this client may only look, and only at what is in these folders.
    /// It gets none of the commands of the group `quota` (`api.rs`).
    pub async fn answer(
        &self,
        cmd: &str,
        args: &Value,
        open: Option<Vec<String>>,
    ) -> Result<Value, String> {
        let missing = |name: &str| format!("missing argument: {name}");
        match cmd {
            "sys_sample" => Ok(self.computer.sample()),
            "top_processes" => {
                let procs = self.procs.clone();
                let by = args["by"].as_str().unwrap_or("cpu").to_string();
                let most = args["limit"].as_u64().unwrap_or(10).clamp(1, 50) as usize;
                off_the_loop(move || procs.top(&by, most)).await
            }
            "agent_usage" => {
                let (usage, projects) = (self.usage.clone(), self.claude.join("projects"));
                let folders = texts(&args["cwds"]);
                let seen = move |folder: &String| match &open {
                    Some(open) => is_in(Path::new(folder), open),
                    None => true,
                };
                off_the_loop(move || {
                    let folders = folders.into_iter().filter(seen);
                    let folders: Vec<String> = folders.take(usage::MOST_FOLDERS).collect();
                    usage.lock().unwrap().of(&projects, &folders)
                })
                .await
            }
            "agent_meters" => {
                let (line, ids) = (self.line.clone(), texts(&args["ids"]));
                off_the_loop(move || line.of(&ids)).await
            }
            "agent_providers" => Ok(self.providers().await),
            "limits" => Ok(self.limits().await),
            _ if open.is_some() => Err(VIEW_ONLY.into()),
            "kill_process" => {
                let pid = args["pid"].as_i64().ok_or_else(|| missing("pid"))?;
                let started = args["started"].as_u64();
                let started = started.ok_or_else(|| missing("started"))?;
                procs::end(pid, started, args["force"] == true)?;
                Ok(Value::Null)
            }
            "claude_meter_connect" => {
                let on = args["on"].as_bool().ok_or(BAD)?;
                if on {
                    self.accounts.can_connect().await?;
                }
                let line = self.line.clone();
                off_the_loop(move || line.connect(on)).await??;
                Ok(self.providers().await)
            }
            "agent_folder_add" => {
                let provider = args["provider"].as_str().ok_or(BAD)?.to_string();
                let input = args["input"].as_str().ok_or(BAD)?.to_string();
                let person = self.person.clone();
                let add = move || accounts::add_folder(&provider, &input, &person);
                Ok(json!(off_the_loop(add).await??))
            }
            "agent_folders_found" => {
                let person = self.person.clone();
                off_the_loop(move || accounts::found_folders(&person)).await
            }
            "quota_status" => Ok(self.quota.status().await),
            "quota_install" => self.quota.install().await,
            "quota_install_node" => self.quota.install_node().await,
            "quota_setup_stop" => {
                self.quota.stop(args["job"].as_str()).ok_or(BAD)?;
                Ok(Value::Null)
            }
            "quota_uninstall" => self.quota.uninstall().await,
            "quota_auth" => self.quota.auth(&self.folders()).await,
            "quota_read" => {
                let providers = texts(&self.settings.get("meterProviders"));
                self.quota.read(&providers, self.folders(), true).await
            }
            "quota_allow_keychain" => {
                let provider = args["provider"].as_str().ok_or(BAD)?;
                let folder = match &args["folder"] {
                    Value::Null => None,
                    folder => Some(folder.as_str().ok_or(BAD)?),
                };
                self.quota.allow(provider, folder, &self.folders()).await
            }
            _ => Err(format!("not in this engine yet: {cmd}")),
        }
    }

    async fn providers(&self) -> Value {
        let line = self.line.clone();
        let connected = off_the_loop(move || line.is_connected()).await;
        self.accounts.all(connected.unwrap_or(false)).await
    }

    /// `claude_status`
    pub async fn claude_status(&self, claude: Option<PathBuf>) -> Value {
        self.accounts.status(claude.as_deref()).await
    }

    /// The other accounts that the person has added.
    fn folders(&self) -> Folders {
        Folders::of(&self.settings.get("agentFolders"), &self.person)
    }

    async fn limits(&self) -> Value {
        let chosen = texts(&self.settings.get("meterProviders"));
        let line = self.line.clone();
        let line = off_the_loop(move || line.freshest()).await;
        let codex = own_folder("CODEX_HOME", &self.person, ".codex");
        let quota = if ["claude", "codex"]
            .iter()
            .any(|id| chosen.iter().any(|c| c == id))
        {
            self.quota.known(&chosen, self.folders()).await
        } else {
            None
        };
        limits::Known {
            line: line.ok().flatten(),
            quota,
            chosen,
            claude: tool::find("claude").is_some(),
            codex: tool::find("codex").is_some(),
            // Only that there is one: it is not looked into.
            codex_login: std::fs::metadata(codex.join("auth.json"))
                .is_ok_and(|meta| meta.is_file() && meta.len() > 2),
        }
        .answer()
    }

    /// Where a terminal puts what the status line of Claude Code says in it.
    pub fn of_terminals(&self) -> &Path {
        self.line.folder()
    }

    /// What the status line of Claude Code last said in a terminal.
    pub fn line_of(&self, id: &str) -> Option<Value> {
        self.line.read(id)
    }

    /// A terminal was closed.
    pub fn closed(&self, id: &str) {
        self.line.forget(id);
    }

    /// End every program that still runs for an answer.
    pub async fn end(&self) {
        self.quota.end().await;
    }
}

/// The folder of an agent: what the person has set for it, or the usual one.
pub fn own_folder(variable: &str, person: &Path, usual: &str) -> PathBuf {
    let set = std::env::var_os(variable).map(PathBuf::from);
    set.filter(|folder| folder.is_absolute())
        .unwrap_or_else(|| person.join(usual))
}

/// The texts in a list. Anything else is none.
fn texts(list: &Value) -> Vec<String> {
    let texts = list.as_array().into_iter().flatten();
    texts
        .filter_map(|text| text.as_str().map(String::from))
        .collect()
}

/// In Unix seconds.
fn epoch(at: SystemTime) -> u64 {
    at.duration_since(UNIX_EPOCH).map_or(0, |t| t.as_secs())
}

/// The command that logs in to an agent. Nothing of it comes from a client.
pub fn login_command(provider: &str) -> Result<&'static str, String> {
    let (command, program, name) = match provider {
        "claude" => (accounts::CLAUDE_LOGIN, "claude", "Claude Code"),
        "codex" => ("codex login", "codex", "Codex"),
        _ => return Err(format!("unknown provider: {provider}")),
    };
    match tool::find(program) {
        Some(_) => Ok(command),
        None => Err(format!("{name} is not installed on this computer")),
    }
}
