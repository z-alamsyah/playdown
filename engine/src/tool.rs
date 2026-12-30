//! Programs that the engine runs for an answer, such as git: found where people
//! have them, ended when they take too long, and never left behind.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::pin::pin;
use std::process::Stdio;
use std::sync::Mutex;
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::process::Command;

/// The most that is kept of what a program complains about.
const COMPLAINT: usize = 16 * 1024;

#[derive(Debug)]
pub struct Output {
    pub ok: bool,
    pub out: Vec<u8>,
    /// There was more than was asked for, and it was ended for that.
    pub cut: bool,
    /// Why not, in its own words.
    pub why: String,
}

fn is_runnable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

/// A program on the PATH, or in the usual places: launchd and systemd start the
/// engine with a short PATH, without what the person installed.
pub fn find(name: &str) -> Option<PathBuf> {
    // Only what was found: one that is installed later is noticed.
    static FOUND: Mutex<Option<HashMap<String, PathBuf>>> = Mutex::new(None);
    let mut found = FOUND.lock().unwrap();
    let found = found.get_or_insert_default();
    if let Some(path) = found.get(name).filter(|path| is_runnable(path)) {
        return Some(path.clone());
    }
    let mut folders: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|path| std::env::split_paths(&path).collect())
        .unwrap_or_default();
    let usual = [
        "/opt/homebrew/bin",
        "/usr/local/bin",
        "/home/linuxbrew/.linuxbrew/bin",
    ];
    folders.extend(usual.map(PathBuf::from));
    if let Some(person) = std::env::home_dir() {
        folders.push(person.join(".local/bin"));
        // Older ones of Claude Code are here, behind a shell alias.
        folders.push(person.join(".claude/local"));
    }
    let path = folders
        .into_iter()
        .filter(|folder| folder.is_absolute())
        .map(|folder| folder.join(name))
        .find(|path| is_runnable(path))?;
    found.insert(name.into(), path.clone());
    Some(path)
}

/// Run it to its end, for at most `most` bytes. `Err`: it did not start, or did
/// not end `within` this time, and is gone. It has nobody to ask.
pub async fn run(command: &mut Command, within: Duration, most: usize) -> Result<Output, String> {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| e.to_string())?;
    let (out, err) = (child.stdout.take(), child.stderr.take());
    let work = async {
        // Ended as soon as there is too much, whatever it still has to say.
        let mut why = Vec::new();
        let (out, cut) = {
            let (mut out, mut err) = (pin!(up_to(out, most)), pin!(complaint(err)));
            let mut complained = false;
            loop {
                tokio::select! {
                    (out, cut) = &mut out => {
                        if !cut && !complained {
                            why = err.await;
                        }
                        break (out, cut);
                    }
                    said = &mut err, if !complained => (why, complained) = (said, true),
                }
            }
        };
        if cut {
            let _ = child.start_kill();
        }
        let ended = child.wait().await.map_err(|e| e.to_string())?;
        let mut why = String::from_utf8_lossy(&why).trim().to_string();
        if why.is_empty() && !ended.success() {
            why = String::from_utf8_lossy(&out[..out.len().min(COMPLAINT)])
                .trim()
                .to_string();
        }
        if why.is_empty() {
            why = format!("exited with {ended}");
        }
        Ok(Output {
            ok: ended.success(),
            out,
            cut,
            why,
        })
    };
    let ended = tokio::time::timeout(within, work)
        .await
        .unwrap_or_else(|_| Err(format!("no answer within {} seconds", within.as_secs())));
    if ended.is_err() {
        // Waited for, too: no zombie.
        let _ = child.kill().await;
    }
    ended
}

/// The first `most` bytes, and whether there were more.
async fn up_to(from: Option<impl AsyncRead + Unpin>, most: usize) -> (Vec<u8>, bool) {
    let mut kept = Vec::new();
    let Some(from) = from else {
        return (kept, false);
    };
    let _ = from.take(most as u64 + 1).read_to_end(&mut kept).await;
    let more = kept.len() > most;
    kept.truncate(most);
    (kept, more)
}

/// Read to its end, or the program would wait for someone to read on.
async fn complaint(from: Option<impl AsyncRead + Unpin>) -> Vec<u8> {
    let Some(mut from) = from else {
        return Vec::new();
    };
    let (kept, _) = up_to(Some(&mut from), COMPLAINT).await;
    let _ = tokio::io::copy(&mut from, &mut tokio::io::sink()).await;
    kept
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sh(script: &str) -> Command {
        let mut command = Command::new("/bin/sh");
        command.args(["-c", script]);
        command
    }

    #[tokio::test]
    async fn a_program_is_run_to_its_end_and_not_beyond_what_it_may() {
        let second = Duration::from_secs(1);
        let said = run(&mut sh("echo out; echo why >&2; exit 3"), second, 100)
            .await
            .unwrap();
        assert_eq!(
            (said.ok, &said.out[..], &said.why[..]),
            (false, &b"out\n"[..], "why")
        );
        let said = run(&mut sh("read x; echo $?"), second, 100).await.unwrap();
        assert!(said.ok && said.out == b"1\n", "nobody types");
        let much = run(&mut sh("yes; echo no >&2"), second, 1000)
            .await
            .unwrap();
        assert!(much.cut && !much.ok && much.out.len() == 1000);

        let place = std::env::temp_dir().join(format!("pde-tool-{}", std::process::id()));
        let long = format!("echo $$ > '{}'; sleep 30", place.display());
        let slow = run(&mut sh(&long), Duration::from_millis(300), 100).await;
        assert_eq!(slow.err().unwrap(), "no answer within 0 seconds");
        let pid = std::fs::read_to_string(&place).unwrap();
        // SAFETY: a plain question.
        let there = unsafe { libc::kill(pid.trim().parse().unwrap(), 0) } == 0;
        assert!(!there, "it is gone, and was waited for");
        std::fs::remove_file(place).unwrap();
        assert!(find("sh").is_some() && find("no-such-program-at-all").is_none());
    }
}
