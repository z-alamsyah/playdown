//! What git says of a folder: the marks in a list of files, and a file as it was
//! committed. Git itself is asked, in a way that starts nothing that stays, waits
//! for nobody, and is never in the way of the person's own commands.

use crate::tool::{self, Output};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::process::Command;

const LONGEST: Duration = Duration::from_secs(10);
/// The most files with a mark.
const MARKED: usize = 5000;

/// Git of this computer.
pub fn program() -> Option<PathBuf> {
    let git = tool::find("git")?;
    if !cfg!(target_os = "macos") || git != Path::new("/usr/bin/git") {
        return Some(git);
    }
    // This one looks for the git of Apple's tools, and when there is none, opens a
    // window that offers to install them.
    let tools = [
        "/var/db/xcode_select_link",
        "/Library/Developer/CommandLineTools",
        "/Applications/Xcode.app/Contents/Developer",
    ];
    let tools = tools.map(|tools| Path::new(tools).join("usr/bin/git"));
    tools.into_iter().find(|git| git.is_file())
}

/// It asks nobody, and takes nothing for its own that is meant for another.
pub fn command(git: &Path) -> Command {
    let mut command = Command::new(git);
    command
        // No lock, no process of its own that watches the folder.
        .args(["--no-optional-locks", "-c", "core.fsmonitor=false"])
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("LC_ALL", "C");
    for of_another in ["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE"] {
        command.env_remove(of_another);
    }
    command
}

async fn ask(folder: &Path, what: &[&str]) -> Result<Output, String> {
    let git = program().ok_or("git was not found on this computer")?;
    let mut command = command(&git);
    command.current_dir(folder).args(what);
    tool::run(&mut command, LONGEST, super::MOST_TEXT as usize).await
}

pub async fn is_repo(folder: &Path) -> bool {
    let said = ask(folder, &["rev-parse", "--is-inside-work-tree"]).await;
    said.is_ok_and(|said| said.ok)
}

/// A file as it was committed last.
pub async fn head_content(root: &Path, path: &Path) -> Result<String, String> {
    let name = path
        .strip_prefix(root)
        .map_err(|_| "File is outside the workspace")?;
    let said = ask(root, &["show", &format!("HEAD:./{}", name.display())]).await?;
    if said.cut {
        return Err(super::TOO_LARGE.into());
    }
    if !said.ok {
        return Err(said.why);
    }
    Ok(String::from_utf8(said.out)
        .unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned()))
}

/// The branch, and which files are not as they were committed. Null: git does not
/// look after this folder.
pub async fn status(root: &Path) -> Result<Value, String> {
    if !root.is_absolute() {
        return Err(super::NO_FULL_PATH.into());
    }
    if !root.is_dir() {
        return Err(super::NO_FOLDER.into());
    }
    let prefix = ask(root, &["rev-parse", "--show-prefix"]).await?;
    if !prefix.ok {
        return Ok(Value::Null);
    }
    let prefix = String::from_utf8_lossy(&prefix.out);
    let what = [
        "status",
        "--porcelain=v1",
        "-z",
        "--branch",
        "--untracked-files=all",
        "--",
        ".",
    ];
    let said = ask(root, &what).await?;
    if !said.ok && !said.cut {
        return Err(said.why);
    }
    let mut status = read(&said.out, root, prefix.trim_end_matches('\n'));
    if said.cut {
        status["truncated"] = json!(true);
    }
    if status["branch"].is_null() {
        if let Some(id) = crate::desk::branch(root) {
            status["branch"] = json!(id);
            status["detached"] = json!(true);
        }
    }
    Ok(status)
}

/// What `git status` says. It names files from the top of the repository;
/// `prefix` is where the folder is in it.
fn read(said: &[u8], root: &Path, prefix: &str) -> Value {
    // What follows the last zero is not whole.
    let end = said.iter().rposition(|b| *b == 0).unwrap_or(0);
    let mut parts = said[..end].split(|b| *b == 0).map(String::from_utf8_lossy);
    let full = |name: &str| Some(root.join(name.strip_prefix(prefix)?));
    let mut status = json!({ "branch": null });
    let mut files = Vec::new();
    while let Some(part) = parts.next() {
        if let Some(branch) = part.strip_prefix("## ") {
            read_branch(branch, &mut status);
            continue;
        }
        let Some((marks, name)) = part.split_at_checked(3) else {
            continue;
        };
        // Its name before comes next.
        let from = marks.contains(['R', 'C']).then(|| parts.next()).flatten();
        let (Some(mark), Some(path)) = (mark(marks.as_bytes()), full(name)) else {
            continue;
        };
        if files.len() == MARKED {
            status["truncated"] = json!(true);
            break;
        }
        let mut file = json!({ "path": path.to_string_lossy(), "mark": mark });
        if let Some(from) = from.and_then(|from| full(&from)) {
            file["from"] = json!(from.to_string_lossy());
        }
        files.push(file);
    }
    status["files"] = files.into();
    status
}

/// Of the two letters of git (in the index, in the folder), what a list shows.
fn mark(marks: &[u8]) -> Option<&'static str> {
    Some(match (marks[0], marks[1]) {
        (b'!', _) => return None,
        (b'?', _) => "U",
        // Both sides have changed it.
        (b'U', _) | (_, b'U') | (b'A', b'A') | (b'D', b'D') => "M",
        (b'D', _) | (_, b'D') => "D",
        (b'R' | b'C' | b'A', _) | (_, b'R' | b'C' | b'A') => "A",
        _ => "M",
    })
}

/// `main...origin/main [ahead 1, behind 2]`
fn read_branch(said: &str, status: &mut Value) {
    if said.starts_with("HEAD (no branch)") {
        return;
    }
    if let Some(new) = said.strip_prefix("No commits yet on ") {
        status["branch"] = json!(new);
        return;
    }
    let (names, counts) = said.split_once(" [").unwrap_or((said, ""));
    let (branch, upstream) = match names.split_once("...") {
        Some((branch, upstream)) => (branch, Some(upstream)),
        None => (names, None),
    };
    status["branch"] = json!(branch);
    if let Some(upstream) = upstream {
        status["upstream"] = json!(upstream);
    }
    for count in counts.trim_end_matches(']').split(", ") {
        if let Some((which @ ("ahead" | "behind"), n)) = count.split_once(' ') {
            status[which] = json!(n.parse::<u64>().unwrap_or(0));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::Place;
    use super::*;

    #[test]
    fn what_git_says_becomes_a_list_of_files() {
        let said = b"## main...origin/main [ahead 2, behind 1]\0 M src/a b.rs\0?? src/new.txt\0\
            R  src/now.rs\0old.rs\0C  src/c2\0src/c1\0 D src/gone\0UU src/both\0AA src/two\0\
            !! src/no\0A  other/x\0T  src/t\0 M src/not all of";
        let file = |name: &str, mark: &str| json!({ "path": format!("/p/{name}"), "mark": mark });
        let mut copy = file("c2", "A");
        copy["from"] = json!("/p/c1");
        let files = json!([
            file("a b.rs", "M"),
            file("new.txt", "U"),
            // From outside of the folder.
            file("now.rs", "A"),
            copy,
            file("gone", "D"),
            file("both", "M"),
            file("two", "M"),
            file("t", "M"),
        ]);
        let all = json!({
            "branch": "main", "upstream": "origin/main", "ahead": 2, "behind": 1, "files": files,
        });
        assert_eq!(read(said, Path::new("/p"), "src/"), all);
        let branch = |said: &str| read(format!("## {said}\0").as_bytes(), Path::new("/"), "");
        let none = json!([]);
        assert_eq!(branch("a/b"), json!({ "branch": "a/b", "files": none }));
        let gone = json!({ "branch": "x", "upstream": "o/x", "files": none });
        assert_eq!(branch("x...o/x [gone]"), gone);
        assert_eq!(branch("No commits yet on new")["branch"], "new");
        assert_eq!(branch("HEAD (no branch)")["branch"], Value::Null);
        assert_eq!(
            read(b"", Path::new("/"), ""),
            json!({ "branch": null, "files": none })
        );
        let top = read(b" M a\0", Path::new("/"), "");
        assert_eq!(top["files"], json!([{ "path": "/a", "mark": "M" }]));
        let many = read(&b"?? a\0".repeat(MARKED + 1), Path::new("/"), "");
        assert_eq!(many["files"].as_array().unwrap().len(), MARKED);
        assert_eq!(many["truncated"], true);
    }

    #[tokio::test]
    async fn a_folder_that_git_looks_after() {
        let place = Place::new("git");
        let git = |what: &[&str]| {
            let mut git = std::process::Command::new(program().expect("git"));
            let said = git
                .current_dir(&place.0)
                .args(["-c", "user.name=x", "-c", "user.email=x@example.com"])
                .args(what)
                .env("GIT_CONFIG_GLOBAL", "/dev/null")
                .output()
                .unwrap();
            assert!(said.status.success(), "{said:?}");
        };
        assert!(!is_repo(&place.0).await);
        assert_eq!(status(&place.0).await, Ok(Value::Null));
        git(&["init", "-q", "-b", "work"]);
        assert_eq!(status(&place.0).await.unwrap()["branch"], "work");
        let file = place.with("sub/a.txt", "one\n");
        git(&["add", "."]);
        git(&["commit", "-q", "-m", "one"]);
        git(&["checkout", "-q", "--detach"]);
        place.with("sub/a.txt", "two\n");
        place.with("b.txt", "");
        let sub = place.0.join("sub");
        let now = status(&sub).await.unwrap();
        assert_eq!(now["files"], json!([{ "path": file, "mark": "M" }]));
        assert_eq!(now["detached"], true);
        assert_eq!(now["branch"].as_str().unwrap().len(), 7);
        assert_eq!(head_content(&sub, &file).await, Ok("one\n".into()));
        let why = head_content(&place.0, &place.0.join("b.txt")).await;
        assert!(why.unwrap_err().starts_with("fatal: path 'b.txt'"));
        let why = head_content(&sub, &place.0.join("b.txt")).await;
        assert_eq!(why.unwrap_err(), "File is outside the workspace");
        assert_eq!(
            status(&place.0.join("none")).await,
            Err("no such folder".into())
        );
    }
}
