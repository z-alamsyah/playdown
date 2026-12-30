//! Who is logged in to an agent on this computer, and the folders of further
//! accounts: Claude Code and Codex keep each login in a folder of its own.

use crate::tool;
use serde_json::{json, Value};
use std::fs;
use std::io::ErrorKind;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, Instant};
use tokio::process::Command;
use tokio::sync::Mutex;

pub const CLAUDE_LOGIN: &str = "claude auth login";
/// Claude Code is not asked again so soon.
const KEPT: Duration = Duration::from_secs(10);
const PATIENCE: Duration = Duration::from_secs(15);
/// The most that Claude Code says of it.
const MOST: usize = 64 * 1024;

/// What Claude Code says of its account. Nothing else of it is kept.
#[derive(Debug, Default, Clone, PartialEq)]
struct Login {
    /// `None`: it cannot be said.
    signed_in: Option<bool>,
    account: Option<String>,
    plan: Option<String>,
}

#[derive(Default)]
pub struct Accounts {
    /// One asks, the others wait for that answer.
    last: Mutex<Option<(Instant, Login)>>,
}

impl Accounts {
    async fn login(&self, claude: &Path) -> Login {
        let mut last = self.last.lock().await;
        if let Some((at, login)) = last.as_ref() {
            if at.elapsed() < KEPT {
                return login.clone();
            }
        }
        let login = ask(claude).await;
        *last = Some((Instant::now(), login.clone()));
        login
    }

    /// `claude_status`. `claude`: the program, if there is one.
    pub async fn status(&self, claude: Option<&Path>) -> Value {
        let Some(claude) = claude else {
            return json!({ "found": false });
        };
        let mut said = json!({ "found": true });
        let (version, login) = tokio::join!(version(claude), self.login(claude));
        if let Some(version) = version {
            said["version"] = version.into();
        }
        if let Some(signed_in) = login.signed_in {
            said["signed_in"] = signed_in.into();
        }
        if let Some(plan) = login.plan {
            said["plan"] = plan.into();
        }
        said
    }

    /// `agent_providers`. `connected`: the status line goes through `pd-meter`.
    pub async fn all(&self, connected: bool) -> Value {
        let claude = tool::find("claude");
        let login = match &claude {
            Some(claude) => self.login(claude).await,
            None => Login::default(),
        };
        json!([{
            "id": "claude",
            "name": "Claude Code",
            "installed": claude.is_some(),
            "logged_in": login.signed_in,
            "account": login.account,
            "plan": login.plan,
            "login_cmd": CLAUDE_LOGIN,
            "limits": "bridge",
            "connected": connected,
        }])
    }

    /// Without a login the status line has no limits in it.
    pub async fn can_connect(&self) -> Result<(), String> {
        let claude = tool::find("claude").ok_or("Claude Code is not installed")?;
        // They may have logged in just now.
        let login = ask(&claude).await;
        let signed_in = login.signed_in;
        *self.last.lock().await = Some((Instant::now(), login));
        match signed_in {
            Some(false) => Err("Claude Code is not logged in: log in first".into()),
            _ => Ok(()),
        }
    }
}

async fn ask(claude: &Path) -> Login {
    let said = said(claude, &["auth", "status", "--json"]).await;
    said.map_or_else(Login::default, |said| login(&said))
}

/// "2.1.92 (Claude Code)"
async fn version(claude: &Path) -> Option<String> {
    let said = said(claude, &["--version"]).await?;
    let version = std::str::from_utf8(&said).ok()?.split_whitespace().next()?;
    let good = version.len() <= 32 && version.starts_with(|c: char| c.is_ascii_digit());
    good.then(|| version.to_string())
}

async fn said(claude: &Path, args: &[&str]) -> Option<Vec<u8>> {
    let mut command = Command::new(claude);
    command.args(args);
    // It says no when it runs inside of itself.
    command.env_remove("CLAUDECODE");
    if let Some(path) = path_with(claude.parent()) {
        command.env("PATH", path);
    }
    let said = tool::run(&mut command, PATIENCE, MOST).await;
    said.ok().map(|said| said.out)
}

fn login(said: &[u8]) -> Login {
    let said: Value = serde_json::from_slice(said).unwrap_or_default();
    let signed_in = said["loggedIn"].as_bool();
    let text = |name: &str| {
        let text = said[name].as_str().filter(|text| !text.is_empty())?;
        (signed_in == Some(true)).then(|| text.to_string())
    };
    Login {
        account: text("email"),
        plan: text("subscriptionType"),
        signed_in,
    }
}

/// The PATH with these folders before it: what npm installs is run by the
/// `node` beside it, which the PATH of the engine may not have.
pub fn path_with(first: impl IntoIterator<Item = impl AsRef<Path>>) -> Option<std::ffi::OsString> {
    let first = first
        .into_iter()
        .map(|folder| folder.as_ref().to_path_buf());
    let path = std::env::var_os("PATH").unwrap_or_default();
    let all = first.chain(std::env::split_paths(&path));
    std::env::join_paths(all.filter(|folder| folder.is_absolute())).ok()
}

// ---- the folders of further accounts ----

/// The agents that have such folders, with the usual one.
const FOLDERS: [(&str, &str); 2] = [("claude", ".claude"), ("codex", ".codex")];
/// The most of one agent.
const MOST_FOLDERS: usize = 8;

fn usual_folder(provider: &str) -> Option<&'static str> {
    let known = FOLDERS.iter().find(|(id, _)| *id == provider);
    known.map(|(_, usual)| *usual)
}

/// The folders in the setting `agentFolders`. Each as it is written there: Claude
/// Code names what it has in the Keychain after exactly that text.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Folders(Vec<(&'static str, String)>);

impl Folders {
    pub fn of(setting: &Value, person: &Path) -> Folders {
        let mut all = Vec::new();
        for (id, usual) in FOLDERS {
            let good = |folder: &String| is_good(folder) && Path::new(folder) != person.join(usual);
            let folders = super::texts(&setting[id]).into_iter().filter(good);
            all.extend(folders.take(MOST_FOLDERS).map(|folder| (id, folder)));
        }
        Folders(all)
    }

    pub fn for_provider<'a>(&'a self, id: &'a str) -> impl Iterator<Item = &'a str> {
        let own = self.0.iter().filter(move |(of, _)| *of == id);
        own.map(|(_, folder)| folder.as_str())
    }
}

/// A full path without a turn in it, and without what would be read as the end
/// of it: they are handed on in a list, and in a command.
fn is_good(folder: &str) -> bool {
    folder.starts_with('/')
        && folder.len() <= 512
        && !folder.ends_with('/')
        && !folder.contains("//")
        && !folder.contains(|c: char| c.is_control() || c == ':' || c == '\'')
        && Path::new(folder)
            .components()
            .all(|part| matches!(part, Component::RootDir | Component::Normal(_)))
        && !folder.contains("/./")
}

/// "work" is `~/.claude-work`. Anything with a `/` is a path.
fn folder(provider: &str, input: &str, person: &Path) -> Result<String, String> {
    let usual = usual_folder(provider).ok_or("this provider has one account only")?;
    let input = input.trim();
    let named = |c: char| c.is_ascii_alphanumeric() || "-_.".contains(c);
    let path = if let Some(rest) = input.strip_prefix("~/") {
        person.join(rest)
    } else if input.starts_with('/') {
        input.into()
    } else if !input.is_empty()
        && input.len() <= 40
        && !input.starts_with('.')
        && input.chars().all(named)
    {
        person.join(format!("{usual}-{input}"))
    } else {
        return Err("a short name (letters, digits, - and _), or the full path of a folder".into());
    };
    // Written in the one way: without "//", "/./" and a "/" at its end.
    let path: PathBuf = path.components().collect();
    if path == person.join(usual) || path == person {
        return Err("this is the default account".into());
    }
    let path = path.to_str().filter(|path| is_good(path));
    let path = path.ok_or("a folder without \"..\", \":\" and quotes in its path")?;
    Ok(path.to_string())
}

/// Codex wants its folder to be there.
pub fn add_folder(provider: &str, input: &str, person: &Path) -> Result<String, String> {
    let path = folder(provider, input, person)?;
    match fs::metadata(&path) {
        Ok(meta) if meta.is_dir() => Ok(path),
        Ok(_) => Err("not a folder".into()),
        Err(e) if e.kind() == ErrorKind::NotFound => {
            let made = fs::DirBuilder::new().mode(0o700).create(&path);
            made.map_err(|e| format!("could not make {path}: {e}"))?;
            Ok(path)
        }
        Err(e) => Err(format!("could not open {path}: {e}")),
    }
}

/// Folders beside the usual ones that someone has logged in with already. Only
/// that they are there: nothing in them is read.
pub fn found_folders(person: &Path) -> Value {
    let mut found = json!({ "claude": [], "codex": [] });
    let names = fs::read_dir(person).into_iter().flatten().flatten();
    let mut names: Vec<String> = names
        .filter_map(|entry| entry.file_name().into_string().ok())
        .collect();
    names.sort();
    for name in names {
        for (id, login) in [("claude", ".claude.json"), ("codex", "auth.json")] {
            let usual = usual_folder(id).unwrap_or_default();
            let more = name.strip_prefix(usual).unwrap_or_default();
            let path = person.join(&name);
            if more.starts_with(['-', '_']) && path.join(login).exists() {
                if let (Some(path), Some(list)) = (path.to_str(), found[id].as_array_mut()) {
                    list.push(path.into());
                }
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_account_is_only_told_of_who_is_logged_in() {
        let said =
            br#"{"loggedIn":true,"email":"me@example.com","subscriptionType":"max","orgId":"x"}"#;
        let known = Login {
            signed_in: Some(true),
            account: Some("me@example.com".into()),
            plan: Some("max".into()),
        };
        assert_eq!(login(said), known);
        let out = login(br#"{"loggedIn":false,"email":"me@example.com"}"#);
        assert_eq!((out.signed_in, out.account), (Some(false), None));
        assert_eq!(login(b"Usage: claude"), Login::default());
    }

    #[test]
    fn a_name_or_a_path_is_the_folder_of_an_account() {
        let me = Path::new("/home/me");
        let is = |provider: &str, input: &str| folder(provider, input, me);
        for (input, path) in [
            ("work", "/home/me/.claude-work"),
            (" ~/x/ ", "/home/me/x"),
            ("/a//b/./c/", "/a/b/c"),
        ] {
            assert_eq!(is("claude", input).unwrap(), path);
        }
        assert_eq!(is("codex", "two").unwrap(), "/home/me/.codex-two");
        for usual in ["~/.claude", "/home/me/.claude/", "~/"] {
            assert_eq!(
                is("claude", usual).unwrap_err(),
                "this is the default account"
            );
        }
        let why = is("cursor", "work").unwrap_err();
        assert_eq!(why, "this provider has one account only");
        for bad in ["", ".hidden", "a b", "a/b", "~/../x", "/a:b", "/it's"] {
            assert!(is("claude", bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn only_good_folders_are_handed_on() {
        let me = Path::new("/home/me");
        let setting = json!({
            "claude": ["/home/me/.claude-work", "/home/me/.claude", "x", "/a:b", "/a/./b", "/a/../b", 7],
            "codex": (0..12).map(|n| format!("/c{n}")).collect::<Vec<_>>(),
            "cursor": ["/c"],
        });
        let folders = Folders::of(&setting, me);
        let claude: Vec<&str> = folders.for_provider("claude").collect();
        assert_eq!(claude, ["/home/me/.claude-work"]);
        assert_eq!(folders.for_provider("codex").count(), MOST_FOLDERS);
        assert_eq!(folders.for_provider("cursor").count(), 0);
        assert_eq!(Folders::of(&Value::Null, me), Folders::default());
    }

    #[test]
    fn a_folder_is_made_and_found_once_someone_logged_in() {
        let home = crate::home::of_a_test("accounts");
        let person = &home;
        let work = add_folder("claude", "work", person).unwrap();
        assert_eq!(add_folder("claude", "work", person).unwrap(), work);
        let nothing = json!({ "claude": [], "codex": [] });
        assert_eq!(found_folders(person), nothing);
        fs::write(Path::new(&work).join(".claude.json"), "{}").unwrap();
        for (folder, login) in [(".codex_two", "auth.json"), (".codextra", "auth.json")] {
            fs::create_dir(person.join(folder)).unwrap();
            fs::write(person.join(folder).join(login), "{}").unwrap();
        }
        let two = person.join(".codex_two");
        let found = json!({ "claude": [work], "codex": [two] });
        assert_eq!(found_folders(person), found);
        fs::write(person.join("file"), "").unwrap();
        assert_eq!(
            add_folder("codex", "~/file", person).unwrap_err(),
            "not a folder"
        );
    }
}
