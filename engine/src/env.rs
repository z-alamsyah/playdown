//! The environment that a program has in a terminal, for the programs of the person
//! that the engine runs without one, and where those programs are.
//!
//! The system starts the engine with hardly anything. What a terminal adds comes
//! from the person's shell files, and a good part of those (`~/.zshrc`, the usual
//! place for PATH and for the tokens that MCP servers ask for) is read by
//! interactive shells only. So a shell is run as a terminal runs it, and asked
//! what it ended up with.
//!
//! The answer stays in memory. It is never logged, written or sent anywhere.

use crate::desk::off_the_loop;
use crate::term::{Shell, NOT_PASSED_ON};
use crate::tool::{self, Job, Turn};
use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::process::Command;

pub type Vars = Arc<Vec<(OsString, OsString)>>;

/// A shell that takes longer is slow, or waits for something it will not get.
const PATIENCE: Duration = Duration::from_secs(10);
/// How long an answer stands, or that there was none. Tokens run out and files
/// change: what is started later asks again, as a new terminal would.
const FRESH: Duration = Duration::from_secs(60);
const MOST: usize = 1 << 20;
/// Said right before the environment: shell files may print things too.
const MARK: &[u8] = b"__PLAYDOWN_ENV__";
/// In a shell of its own, so that nothing which the person's shell prints around
/// a command gets between the mark and the environment. These words mean the same
/// in zsh, bash, ksh, dash and fish.
const PRINT: &str = "/bin/sh -c 'printf %s __PLAYDOWN_ENV__; exec /usr/bin/env -0'";
/// About the shell that was asked.
const OF_THE_SHELL: &[&str] = &["PWD", "OLDPWD", "SHLVL", "_"];
/// Taken from a login shell that is not interactive, or not at all.
///
/// `ANTHROPIC_API_KEY`: without a terminal Claude Code uses it instead of the
/// person's plan, even when they turned it down in a terminal.
/// `CLAUDE_CONFIG_DIR`: one that only some terminals have is not the one that
/// conversations are looked for in.
const LOGIN_ONLY: &[&str] = &["ANTHROPIC_API_KEY", CLAUDE];
/// The folder of an agent, where it is not the usual one.
const CLAUDE: &str = "CLAUDE_CONFIG_DIR";
const CODEX: &str = "CODEX_HOME";

#[derive(Default)]
struct Known {
    /// It stays when the shell gives no answer later on.
    vars: Option<Vars>,
    /// When it was asked the last time, and whether it answered.
    asked: Option<(Instant, bool)>,
}

#[derive(Default)]
pub struct Env {
    known: Mutex<Known>,
    job: Job,
}

impl Env {
    /// Waits as long as the person's shell takes to start. `None`: it did not say.
    pub async fn vars(&self) -> Option<Vars> {
        let turn = self.job.turn().await;
        {
            let known = self.known.lock().unwrap();
            let good = known.vars.as_ref().is_some_and(|vars| {
                // Installed just now: found without a wait.
                find(Some(vars), "claude").is_some()
            });
            let fresh = |(at, answered): (Instant, bool)| at.elapsed() < FRESH && good | !answered;
            if known.asked.is_some_and(fresh) {
                return known.vars.clone();
            }
        }
        let shell = Shell::of_person(None);
        let vars = ask(&turn, shell.program(), &|_| {}).await;
        let mut known = self.known.lock().unwrap();
        known.asked = Some((Instant::now(), vars.is_some()));
        if let Some(vars) = vars {
            known.vars = Some(Arc::new(vars));
        }
        known.vars.clone()
    }

    /// What the shell said last, however long ago. It is asked only when it never
    /// said anything: for what clients want to know all the time.
    pub async fn last(&self) -> Option<Vars> {
        let known = self.known.lock().unwrap().vars.clone();
        match known {
            None => self.vars().await,
            known => known,
        }
    }

    /// A program of the person, as a terminal finds it.
    pub async fn program(&self, name: &'static str) -> Option<Program> {
        Program::find(self.vars().await, name).await
    }

    /// The same, with what the shell said last.
    pub async fn known_program(&self, name: &'static str) -> Option<Program> {
        Program::find(self.last().await, name).await
    }

    /// The folder of Claude Code of a person with this home folder.
    pub async fn claude(&self, person: &Path) -> PathBuf {
        self.folder(CLAUDE, person, ".claude").await
    }

    pub async fn codex(&self, person: &Path) -> PathBuf {
        self.folder(CODEX, person, ".codex").await
    }

    async fn folder(&self, name: &str, person: &Path, usual: &str) -> PathBuf {
        let own = folder(self.last().await.as_ref(), name);
        own.unwrap_or_else(|| person.join(usual))
    }

    pub async fn end(&self) {
        self.job.close().await;
    }

    /// One whose shell gives no answer: the tests do not run that of the person.
    #[cfg(test)]
    pub fn without_a_shell() -> Env {
        let env = Env::default();
        let long = Instant::now() + Duration::from_secs(3600);
        env.known.lock().unwrap().asked = Some((long, false));
        env
    }
}

/// A program of the person, and what it is run with.
pub struct Program {
    pub path: PathBuf,
    vars: Option<Vars>,
}

impl Program {
    async fn find(vars: Option<Vars>, name: &'static str) -> Option<Program> {
        let found = off_the_loop(move || {
            let path = find(vars.as_ref(), name)?;
            Some(Program { path, vars })
        });
        found.await.ok()?
    }

    /// Of the environment of a terminal it gets what it needs to be found and to
    /// find its own things. Nothing else: it is asked something, it does no work.
    pub fn command(&self) -> Command {
        let mut command = Command::new(&self.path);
        let vars = self.vars.as_ref();
        if let Some(path) = path_with(self.path.parent(), vars) {
            command.env("PATH", path);
        }
        for name in [CLAUDE, CODEX] {
            if let Some(folder) = vars.and_then(|vars| get(vars, name)) {
                command.env(name, folder);
            }
        }
        command
    }
}

/// A folder that the person has set, for an agent say.
pub fn folder(vars: Option<&Vars>, name: &str) -> Option<PathBuf> {
    let of_shell = vars.and_then(|vars| get(vars, name));
    let own = of_shell.map(OsString::from).or(std::env::var_os(name));
    own.map(PathBuf::from).filter(|own| own.is_absolute())
}

pub fn get<'a>(vars: &'a Vars, name: &str) -> Option<&'a OsStr> {
    let var = vars.iter().find(|(key, _)| key == name);
    var.map(|(_, value)| value.as_os_str())
}

/// The PATH of a terminal, with these folders before it: what npm installs is run
/// by the `node` beside it.
pub fn path_with(
    first: impl IntoIterator<Item = impl AsRef<Path>>,
    vars: Option<&Vars>,
) -> Option<OsString> {
    let first = first
        .into_iter()
        .map(|folder| folder.as_ref().to_path_buf());
    let of_shell = vars.and_then(|vars| get(vars, "PATH"));
    let path = of_shell.map(OsString::from).or(std::env::var_os("PATH"));
    let path = path.unwrap_or_default();
    let all = first.chain(std::env::split_paths(&path));
    std::env::join_paths(all.filter(|folder| folder.is_absolute())).ok()
}

/// On the PATH of a terminal, or in one of the usual places: a shell alias may be
/// all that points there.
pub fn find(vars: Option<&Vars>, name: &str) -> Option<PathBuf> {
    let path = vars.and_then(|vars| get(vars, "PATH"));
    let folders = path.into_iter().flat_map(std::env::split_paths);
    let mut programs = folders
        .filter(|folder| folder.is_absolute())
        .map(|folder| folder.join(name));
    programs
        .find(|program| tool::is_runnable(program))
        .or_else(|| tool::find(name))
}

type Asked = Vec<(OsString, OsString)>;

async fn ask(turn: &Turn<'_>, shell: &OsStr, set: &(dyn Fn(&mut Command) + Sync)) -> Option<Asked> {
    let run = async |flags: &[&str]| {
        let mut command = Command::new(shell);
        for name in NOT_PASSED_ON {
            command.env_remove(name);
        }
        command.args(flags).arg("-c").arg(PRINT);
        set(&mut command);
        let output = turn.run_shell(&mut command, PATIENCE, MOST).await.ok()?;
        parse(&output.out)
    };
    let login_only = |key: &OsString| LOGIN_ONLY.iter().any(|name| key == name);
    let mut vars = run(&["-l", "-i"]).await?;
    if vars.iter().any(|(key, _)| login_only(key)) {
        vars.retain(|(key, _)| !login_only(key));
        // fish and nu take these flags for something else.
        let name = Path::new(shell).file_name();
        let name = name.and_then(OsStr::to_str);
        if matches!(name, Some("zsh" | "bash" | "sh" | "dash" | "ksh")) {
            let login = run(&["-l"]).await.unwrap_or_default();
            vars.extend(login.into_iter().filter(|(key, _)| login_only(key)));
        }
    }
    Some(vars)
}

/// `NAME=value`, each ended by a zero. What comes before the mark, or after the
/// last zero (the words of a logout file), is not part of the answer. The last
/// mark counts: a shell that shows its commands shows it too.
fn parse(out: &[u8]) -> Option<Asked> {
    let from = memchr::memmem::rfind(out, MARK)? + MARK.len();
    let vars = &out[from..];
    let end = vars.iter().rposition(|byte| *byte == 0)?;
    let vars = vars[..end].split(|byte| *byte == 0).filter_map(|var| {
        let is = var.iter().position(|byte| *byte == b'=')?;
        let some = |bytes: &[u8]| OsString::from_vec(bytes.to_vec());
        (is > 0).then(|| (some(&var[..is]), some(&var[is + 1..])))
    });
    let skip = |key: &OsString| OF_THE_SHELL.iter().any(|name| key == name);
    let vars: Asked = vars.filter(|(key, _)| !skip(key)).collect();
    vars.iter().any(|(key, _)| key == "PATH").then_some(vars)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn get<'a>(vars: &'a Asked, name: &str) -> Option<&'a str> {
        let var = vars.iter().find(|(key, _)| key == name);
        var.and_then(|(_, value)| value.to_str())
    }

    #[tokio::test]
    async fn a_program_is_found_and_run_as_in_a_terminal() {
        use std::os::unix::fs::PermissionsExt;
        let home = crate::home::of_a_test("env-program");
        let own = home.join("only/the/shell/knows");
        std::fs::create_dir_all(&own).unwrap();
        let said = "#!/bin/sh\necho \"$PATH $CLAUDE_CONFIG_DIR $PD_TOKEN\"\n";
        std::fs::write(own.join("pd-test-agent"), said).unwrap();
        let may_run = std::fs::Permissions::from_mode(0o755);
        std::fs::set_permissions(own.join("pd-test-agent"), may_run).unwrap();

        let env = Env::without_a_shell();
        assert!(env.program("pd-test-agent").await.is_none());
        assert_eq!(env.claude(&home).await, home.join(".claude"));
        let text = |path: &Path| path.to_str().unwrap().to_string();
        let vars = [
            ("PATH", format!("/usr/bin:{}", text(&own))),
            ("CLAUDE_CONFIG_DIR", text(&home.join("mine"))),
            ("CODEX_HOME", "relative".into()),
            ("PD_TOKEN", "secret".into()),
        ];
        let vars = vars.map(|(key, value)| (key.into(), value.into()));
        env.known.lock().unwrap().vars = Some(Arc::new(vars.into()));
        assert_eq!(env.claude(&home).await, home.join("mine"));
        assert_eq!(env.codex(&home).await, home.join(".codex"));
        for program in [
            env.program("pd-test-agent").await,
            env.known_program("pd-test-agent").await,
        ] {
            let program = program.unwrap();
            assert_eq!(program.path, own.join("pd-test-agent"));
            let said = program.command().output().await.unwrap().stdout;
            let (own, mine) = (text(&own), text(&home.join("mine")));
            let wanted = format!("{own}:/usr/bin:{own} {mine} \n");
            assert_eq!(String::from_utf8(said).unwrap(), wanted);
        }
        std::fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn only_what_follows_the_mark_counts() {
        let out = b"Welcome! A=no\n__PLAYDOWN_ENV__PATH=/a:/b\0TWO=x\ny=z\0PWD=/tmp\0_=/usr/bin/env\0bye A=no";
        let vars = parse(out).unwrap();
        assert_eq!(get(&vars, "PATH"), Some("/a:/b"));
        assert_eq!(get(&vars, "TWO"), Some("x\ny=z"));
        assert_eq!(vars.len(), 2);
        assert!(parse(b"nothing here").is_none());
        assert!(parse(b"__PLAYDOWN_ENV__").is_none());
        assert!(parse(b"__PLAYDOWN_ENV__HOME=/x\0").is_none(), "no PATH");
    }

    #[tokio::test]
    async fn an_interactive_shell_says_what_only_it_knows() {
        let zsh = "/bin/zsh";
        if !std::path::Path::new(zsh).exists() {
            return;
        }
        let home = crate::home::of_a_test("chat-env");
        std::fs::create_dir_all(&home).unwrap();
        let rc = "echo hello\nexport PD_TOKEN='a b'\nexport ANTHROPIC_API_KEY=rc\n";
        std::fs::write(home.join(".zshrc"), rc).unwrap();
        let ask_it = async || {
            let env = Env::default();
            let turn = env.job.turn().await;
            let set = |command: &mut Command| {
                command.env("ZDOTDIR", &home).env("HOME", &home);
                command.env_remove("ANTHROPIC_API_KEY");
            };
            ask(&turn, OsStr::new(zsh), &set).await.unwrap()
        };
        let vars = ask_it().await;
        assert_eq!(get(&vars, "PD_TOKEN"), Some("a b"));
        assert_eq!(get(&vars, "ANTHROPIC_API_KEY"), None);
        // One that every shell has is the person's choice.
        std::fs::write(home.join(".zprofile"), "export ANTHROPIC_API_KEY=login\n").unwrap();
        assert_eq!(get(&ask_it().await, "ANTHROPIC_API_KEY"), Some("login"));
        std::fs::remove_dir_all(&home).unwrap();
    }
}
