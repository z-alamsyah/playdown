//! Claude Code that runs in a terminal, so that a chat can go on with its
//! conversation (`term_claude`).
//!
//! It keeps a small file about each of its processes that a person types in:
//! `<its folder>/sessions/<pid>.json`, from the first message on. That is no
//! interface it promises anything about: without one there is just nothing to
//! offer. Before the first message, one that was started on a known conversation
//! says so in its own words.

use super::is_uuid;
use crate::procs::{self, Who};
use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Such a file has less than 1 KB.
const MOST: u64 = 64 * 1024;
/// How far below the shell it may be: a script may be in between.
const DEEP: usize = 4;
const LOOKED_AT: usize = 64;
/// How long it has to end. After [`crate::proc::GRACE`] it is made to.
const ENDS: Duration = Duration::from_secs(12);

#[derive(Debug, Clone, PartialEq)]
pub struct Inside {
    who: Who,
    pub session: String,
    pub cwd: PathBuf,
    /// In a turn, or waiting for an answer. `None`: it does not say.
    pub busy: Option<bool>,
}

/// What Claude Code says of the process `who`.
fn record(said: &Value, who: Who) -> Option<Inside> {
    let (pid, started) = who;
    // One that was left there by an earlier process with this number is older.
    let began = said["startedAt"].as_u64().map(|ms| ms / 1000 + 2);
    let is = said["pid"].as_i64() == Some(pid.into())
        && began.is_none_or(|began| began >= started)
        // Nobody types in the others.
        && said["kind"].as_str().is_none_or(|kind| kind == "interactive");
    let session = said["sessionId"].as_str().filter(|id| is && is_uuid(id))?;
    let cwd = PathBuf::from(said["cwd"].as_str()?);
    Some(Inside {
        who,
        session: session.into(),
        cwd: Some(cwd).filter(|cwd| cwd.is_absolute())?,
        busy: said["status"].as_str().map(|status| status != "idle"),
    })
}

/// The program itself, or `node` with it.
fn is_claude(words: &[String]) -> bool {
    let mut words = words.iter();
    words.any(|word| word.to_ascii_lowercase().contains("claude"))
}

/// The conversation that it was started on. Not a fork, which has another ID, and
/// not one that only answers once.
fn begun_on(words: &[String]) -> Option<&str> {
    let no = ["--fork-session", "-p", "--print"];
    if !is_claude(words) || words.iter().any(|word| no.contains(&word.as_str())) {
        return None;
    }
    let next = words.iter().skip(1).map(String::as_str);
    let mut pairs = words.iter().zip(next.chain([""]));
    pairs.find_map(|(word, next)| {
        let same = ["--resume=", "--session-id="];
        let id = match word.as_str() {
            "--resume" | "-r" | "--session-id" => next,
            word => same.iter().find_map(|start| word.strip_prefix(start))?,
        };
        is_uuid(id).then_some(id)
    })
}

/// The one below `shell`: the nearest one that says so itself, or else the nearest
/// that was started on a conversation. `claude`: the folder of Claude Code.
pub fn find(claude: &Path, shell: libc::pid_t) -> Option<Inside> {
    let folder = claude.join("sessions");
    let mut below: HashMap<libc::pid_t, Vec<Who>> = HashMap::new();
    for one in procs::kin() {
        below.entry(one.parent).or_default().push(one.who);
    }
    let (mut level, mut looked_at, mut begun) = (vec![shell], 0, None);
    for _ in 0..DEEP {
        let all = level.iter().filter_map(|pid| below.get(pid)).flatten();
        let all: Vec<Who> = all.copied().take(LOOKED_AT - looked_at).collect();
        looked_at += all.len();
        for who in &all {
            let Some(words) = procs::args(who.0).filter(|words| is_claude(words)) else {
                continue;
            };
            let file = folder.join(format!("{}.json", who.0));
            let good = fs::metadata(&file).is_ok_and(|a| a.is_file() && a.len() <= MOST);
            let said = fs::read(&file).ok().filter(|_| good);
            let said = said.and_then(|said| serde_json::from_slice(&said).ok());
            if let Some(found) = said.and_then(|said| record(&said, *who)) {
                return Some(found);
            }
            if let (None, Some(id)) = (&begun, begun_on(&words)) {
                begun = procs::cwd(who.0).map(|cwd| Inside {
                    who: *who,
                    session: id.into(),
                    cwd,
                    // It has had no message yet.
                    busy: Some(false),
                });
            }
        }
        level = all.into_iter().map(|(pid, _)| pid).collect();
    }
    begun
}

impl Inside {
    /// Wait until it has ended: the conversation is only one's at a time. `false`:
    /// it does not.
    pub async fn has_ended(&self) -> bool {
        let until = tokio::time::Instant::now() + ENDS;
        while procs::one(self.who.0).is_some_and(|(now, _)| now == self.who) {
            if tokio::time::Instant::now() >= until {
                return false;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        true
    }
}

/// The title of a terminal without the sign that Claude Code puts before it.
pub fn bare_title(title: &str) -> Option<String> {
    let bare = title.trim_start_matches(|c: char| !c.is_alphanumeric());
    let bare = bare.trim_end();
    (!bare.is_empty()).then(|| bare.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::process::{Command, Stdio};

    const ID: &str = "00000001-1111-4111-8111-000000000001";

    #[test]
    fn a_record_has_to_be_of_this_process() {
        let good = json!({ "pid": 42, "sessionId": ID, "cwd": "/w", "startedAt": 100_500,
            "kind": "interactive", "status": "idle" });
        let found = record(&good, (42, 101)).unwrap();
        assert_eq!((found.busy, found.cwd), (Some(false), "/w".into()));
        assert!(record(&good, (43, 101)).is_none());
        assert!(record(&good, (42, 200)).is_none(), "of an earlier one");
        let with = |key: &str, value: Value| {
            let mut said = good.clone();
            said[key] = value;
            record(&said, (42, 101))
        };
        assert_eq!(with("status", "busy".into()).unwrap().busy, Some(true));
        assert_eq!(with("status", Value::Null).unwrap().busy, None);
        assert!(with("kind", "print".into()).is_none());
        assert!(with("sessionId", "../x".into()).is_none());
        assert!(with("cwd", "w".into()).is_none());
    }

    #[test]
    fn the_words_say_which_conversation_it_was_started_on() {
        let on = |words: &str| {
            let words: Vec<String> = words.split(' ').map(str::to_string).collect();
            begun_on(&words).map(str::to_string)
        };
        for good in [
            format!("claude --resume {ID}"),
            format!("node /x/claude-code/cli.js -r {ID}"),
            format!("claude --session-id={ID} --model opus"),
        ] {
            assert_eq!(on(&good).as_deref(), Some(ID), "{good}");
        }
        for bad in [
            "claude --resume".to_string(),
            format!("vim {ID}"),
            format!("claude -p --resume {ID}"),
            format!("claude --resume {ID} --fork-session"),
        ] {
            assert_eq!(on(&bad), None, "{bad}");
        }
    }

    #[test]
    fn it_is_found_below_a_shell() {
        let folder = std::fs::canonicalize(std::env::temp_dir()).unwrap();
        let folder = folder.join(format!("pde-inside-{}", std::process::id()));
        fs::create_dir_all(folder.join("sessions")).unwrap();
        let claude = folder.join("claude");
        std::os::unix::fs::symlink("/bin/sleep", &claude).unwrap();
        // `sleep` does not take the words of Claude Code, so a shell has them.
        let line = format!("/bin/sh -c 'sleep 30; :' claude --resume {ID}; :");
        let mut shell = Command::new("/bin/sh")
            .args(["-c", &line])
            .current_dir(&folder)
            .stdin(Stdio::null())
            .spawn()
            .unwrap();
        let pid = shell.id() as libc::pid_t;
        let until = std::time::Instant::now() + Duration::from_secs(5);
        let found = loop {
            match find(&folder, pid) {
                Some(found) => break found,
                None => assert!(std::time::Instant::now() < until, "not found"),
            }
            std::thread::sleep(Duration::from_millis(20));
        };
        assert_eq!((found.session.as_str(), found.busy), (ID, Some(false)));
        assert_eq!(found.cwd, folder);
        // What it says itself counts more.
        let other = ID.replace('1', "2");
        let said = json!({ "pid": found.who.0, "sessionId": other, "cwd": "/w", "status": "busy" });
        let file = folder.join(format!("sessions/{}.json", found.who.0));
        fs::write(file, said.to_string()).unwrap();
        let said = find(&folder, pid).unwrap();
        assert_eq!((said.session, said.busy), (other, Some(true)));
        for one in procs::kin() {
            let above = [pid, found.who.0];
            if above.contains(&one.parent) {
                // SAFETY: a signal to a process of this test.
                unsafe { libc::kill(one.who.0, libc::SIGKILL) };
            }
        }
        shell.kill().unwrap();
        shell.wait().unwrap();
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_title_loses_the_sign_before_it() {
        assert_eq!(bare_title("✳ Fix login").as_deref(), Some("Fix login"));
        assert_eq!(bare_title("⠂ "), None);
    }
}
