//! Git worktrees: one folder per agent, so agents never overwrite each other's
//! files. Plain `git` calls on demand, nothing running in the background.
//!
//! New worktrees go in a sibling folder, `<repo>.worktrees/<branch>`, not
//! inside the repo: the file watcher, search and file tree would otherwise
//! read every copy of the project.

use crate::proc::{failure_text, find_tool, run};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

const QUICK: Duration = Duration::from_secs(10);
/// Checking out a big repo can take a while.
const CHECKOUT: Duration = Duration::from_secs(120);

#[derive(Serialize, Clone, Debug)]
pub struct Worktree {
    pub path: String,
    /// None = detached HEAD.
    pub branch: Option<String>,
    pub head: String,
    /// The first entry of `git worktree list`: the repo's own folder.
    pub main: bool,
    /// The one `root` (the open folder) belongs to.
    pub current: bool,
    pub locked: bool,
    pub prunable: bool,
}

fn git_command(root: &str, args: &[&str]) -> Result<Command, String> {
    let git = find_tool("git").ok_or_else(|| "git was not found on this computer".to_string())?;
    let mut c = Command::new(git);
    c.arg("-C").arg(root).args(args);
    Ok(c)
}

/// Run git. Ok(stdout) when it succeeds, Err(git's own message) when not.
fn git_out(root: &str, args: &[&str], timeout: Duration) -> Result<String, String> {
    let o = run(&mut git_command(root, args)?, timeout)?;
    if o.status.success() {
        Ok(String::from_utf8_lossy(&o.stdout).into_owned())
    } else {
        Err(failure_text(&o))
    }
}

fn git_succeeds(root: &str, args: &[&str]) -> bool {
    git_command(root, args)
        .ok()
        .and_then(|mut c| run(&mut c, QUICK).ok())
        .is_some_and(|o| o.status.success())
}

/// Same folder, even through symlinks (/var vs /private/var on macOS).
fn same_path(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(x), Ok(y)) => x == y,
        _ => a == b,
    }
}

/// Parse `git worktree list --porcelain`: blocks separated by a blank line,
/// the first one is the main worktree. Bare entries are left out.
pub(crate) fn parse_worktrees(text: &str) -> Vec<Worktree> {
    let mut out = Vec::new();
    let mut index = 0;
    for block in text.split("\n\n") {
        let mut wt = Worktree {
            path: String::new(),
            branch: None,
            head: String::new(),
            main: false,
            current: false,
            locked: false,
            prunable: false,
        };
        let (mut has_path, mut bare) = (false, false);
        for line in block.lines() {
            if let Some(p) = line.strip_prefix("worktree ") {
                wt.path = p.to_string();
                has_path = true;
            } else if let Some(h) = line.strip_prefix("HEAD ") {
                wt.head = h.to_string();
            } else if let Some(b) = line.strip_prefix("branch ") {
                wt.branch = Some(b.strip_prefix("refs/heads/").unwrap_or(b).to_string());
            } else if line == "bare" {
                bare = true;
            } else if line == "locked" || line.starts_with("locked ") {
                wt.locked = true;
            } else if line == "prunable" || line.starts_with("prunable ") {
                wt.prunable = true;
            }
        }
        if !has_path {
            continue;
        }
        wt.main = index == 0;
        index += 1;
        if !bare {
            out.push(wt);
        }
    }
    out
}

/// Branch name -> folder name: anything outside [A-Za-z0-9._-] becomes '-'.
pub(crate) fn slug(branch: &str) -> String {
    branch
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') {
                c
            } else {
                '-'
            }
        })
        .collect()
}

/// `<parent>/<repo>.worktrees/<name>` for the repo at `main`.
pub(crate) fn worktree_dir(main: &Path, name: &str) -> PathBuf {
    let parent = main.parent().unwrap_or(main);
    let repo = main
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    parent.join(format!("{repo}.worktrees")).join(name)
}

fn list(root: &str) -> Result<Vec<Worktree>, String> {
    let text = git_out(root, &["worktree", "list", "--porcelain"], QUICK)?;
    let mut all = parse_worktrees(&text);
    if let Ok(top) = git_out(root, &["rev-parse", "--show-toplevel"], QUICK) {
        let top = PathBuf::from(top.trim());
        for w in &mut all {
            w.current = same_path(Path::new(&w.path), &top);
        }
    }
    Ok(all)
}

/// Create (or reuse) the worktree for `branch`. A branch that does not exist
/// yet is created from the open folder's HEAD.
fn add(root: &str, branch: &str) -> Result<Worktree, String> {
    let branch = branch.trim();
    let invalid = || "Invalid branch name".to_string();
    if branch.is_empty() || branch.starts_with('-') {
        return Err(invalid());
    }
    // Checked as a full ref so shortcuts like "@{-1}" are not expanded.
    if !git_succeeds(root, &["check-ref-format", &format!("refs/heads/{branch}")]) {
        return Err(invalid());
    }
    let all = list(root)?;
    let main = all
        .iter()
        .find(|w| w.main)
        .ok_or_else(|| "This repository has no main worktree".to_string())?;
    let dir = worktree_dir(Path::new(&main.path), &slug(branch));

    if let Some(w) = all.iter().find(|w| same_path(Path::new(&w.path), &dir)) {
        return if w.branch.as_deref() == Some(branch) {
            Ok(w.clone())
        } else {
            Err(format!(
                "{} is already a worktree for {}",
                dir.display(),
                w.branch.as_deref().unwrap_or("a detached HEAD")
            ))
        };
    }
    if dir.exists() {
        return Err(format!(
            "{} already exists and is not a worktree",
            dir.display()
        ));
    }
    if let Some(parent) = dir.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let dir_str = dir.to_string_lossy().into_owned();
    let exists = git_succeeds(
        root,
        &[
            "show-ref",
            "--verify",
            "--quiet",
            &format!("refs/heads/{branch}"),
        ],
    );
    let args: Vec<&str> = if exists {
        vec!["worktree", "add", &dir_str, branch]
    } else {
        vec!["worktree", "add", "-b", branch, &dir_str, "HEAD"]
    };
    git_out(root, &args, CHECKOUT)?;
    list(root)?
        .into_iter()
        .find(|w| same_path(Path::new(&w.path), &dir))
        .ok_or_else(|| "The worktree was created but git does not list it".to_string())
}

/// Remove a worktree. Never forced: git refuses when it holds changes that
/// are not committed, and that message is passed on as it is. The branch is
/// kept.
fn remove(root: &str, path: &str) -> Result<(), String> {
    let all = list(root)?;
    let w = all
        .iter()
        .find(|w| same_path(Path::new(&w.path), Path::new(path)))
        .ok_or_else(|| "That folder is not a worktree of this repository".to_string())?;
    if w.main || w.current {
        return Err("The main worktree and the one that is open can't be removed".to_string());
    }
    git_out(root, &["worktree", "remove", &w.path], CHECKOUT).map(|_| ())
}

#[tauri::command(async)]
pub fn git_worktree_list(root: String) -> Result<Vec<Worktree>, String> {
    list(&root)
}

#[tauri::command(async)]
pub fn git_worktree_add(root: String, branch: String) -> Result<Worktree, String> {
    add(&root, &branch)
}

#[tauri::command(async)]
pub fn git_worktree_remove(root: String, path: String) -> Result<(), String> {
    remove(&root, &path)
}

// ---- GitHub pull requests, through the user's own `gh` ------------------------
// Playdown keeps no GitHub token: everything here is `gh pr ...` run in the
// open folder, so it works exactly as far as the user's `gh` login does.

const GH_LIST: Duration = Duration::from_secs(20);

#[derive(Serialize, Default, Debug, PartialEq)]
pub struct Checks {
    pub pass: u32,
    pub fail: u32,
    pub pending: u32,
}

#[derive(Serialize, Debug)]
pub struct PullRequest {
    pub number: u32,
    pub title: String,
    pub author: String,
    pub branch: String,
    pub draft: bool,
    /// "APPROVED", "CHANGES_REQUESTED", "REVIEW_REQUIRED" or "" (none).
    pub review: String,
    pub url: String,
    pub updated: String,
    pub checks: Checks,
}

/// Count `statusCheckRollup` items. A check run reports `conclusion` (empty
/// until it finishes); a commit status reports `state`. Anything not clearly
/// good or bad counts as pending.
fn count_checks(items: &[serde_json::Value]) -> Checks {
    let mut c = Checks::default();
    for it in items {
        let verdict = it
            .get("state")
            .and_then(|v| v.as_str())
            .or_else(|| it.get("conclusion").and_then(|v| v.as_str()))
            .unwrap_or("");
        match verdict.to_ascii_uppercase().as_str() {
            "SUCCESS" | "NEUTRAL" | "SKIPPED" => c.pass += 1,
            "FAILURE" | "ERROR" | "TIMED_OUT" | "CANCELLED" | "ACTION_REQUIRED"
            | "STARTUP_FAILURE" => c.fail += 1,
            _ => c.pending += 1,
        }
    }
    c
}

/// Parse the JSON of `gh pr list --json ...`. Entries without a number are
/// skipped rather than failing the whole list.
fn parse_prs(json: &str) -> Result<Vec<PullRequest>, String> {
    let v: serde_json::Value =
        serde_json::from_str(json).map_err(|e| format!("Unexpected answer from gh: {e}"))?;
    let items = v
        .as_array()
        .ok_or_else(|| "Unexpected answer from gh".to_string())?;
    let text = |it: &serde_json::Value, key: &str| {
        it.get(key)
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string()
    };
    Ok(items
        .iter()
        .filter_map(|it| {
            let number = u32::try_from(it.get("number")?.as_u64()?).ok()?;
            let rollup = it
                .get("statusCheckRollup")
                .and_then(|r| r.as_array())
                .map(|a| a.as_slice())
                .unwrap_or(&[]);
            Some(PullRequest {
                number,
                title: text(it, "title"),
                author: it
                    .get("author")
                    .and_then(|a| a.get("login"))
                    .and_then(|l| l.as_str())
                    .unwrap_or("")
                    .to_string(),
                branch: text(it, "headRefName"),
                draft: it.get("isDraft").and_then(|d| d.as_bool()).unwrap_or(false),
                review: text(it, "reviewDecision"),
                url: text(it, "url"),
                updated: text(it, "updatedAt"),
                checks: count_checks(rollup),
            })
        })
        .collect())
}

/// Turn gh's failure text into a short code the UI knows ("gh-auth") or pass
/// the text on as it is.
fn classify_gh_error(text: &str) -> String {
    let t = text.to_ascii_lowercase();
    if t.contains("gh auth login")
        || t.contains("not logged in")
        || t.contains("http 401")
        || t.contains("bad credentials")
    {
        "gh-auth".to_string()
    } else {
        text.to_string()
    }
}

fn gh_command(dir: &str, args: &[&str]) -> Result<Command, String> {
    let gh = find_tool("gh").ok_or_else(|| "gh-missing".to_string())?;
    let mut c = Command::new(gh);
    c.current_dir(dir).args(args);
    Ok(c)
}

/// Run gh in `dir`. Ok(stdout) on success, Err(code or message) otherwise.
fn gh_out(dir: &str, args: &[&str], timeout: Duration) -> Result<String, String> {
    let o = run(&mut gh_command(dir, args)?, timeout).map_err(|e| {
        if e == "timed out" {
            "GitHub CLI did not answer in time. Check your connection.".to_string()
        } else {
            e
        }
    })?;
    if o.status.success() {
        Ok(String::from_utf8_lossy(&o.stdout).into_owned())
    } else {
        Err(classify_gh_error(&failure_text(&o)))
    }
}

fn pr_list(root: &str) -> Result<Vec<PullRequest>, String> {
    let out = gh_out(
        root,
        &[
            "pr",
            "list",
            "--limit",
            "30",
            "--json",
            "number,title,author,headRefName,isDraft,reviewDecision,url,updatedAt,statusCheckRollup",
        ],
        GH_LIST,
    )?;
    parse_prs(&out)
}

/// A worktree with pull request `number` checked out, made next to the repo as
/// `<repo>.worktrees/pr-<number>`. Reused when it is already there.
fn pr_worktree(root: &str, number: u32) -> Result<Worktree, String> {
    // Without gh there is nothing to check out: say so before touching git.
    find_tool("gh").ok_or_else(|| "gh-missing".to_string())?;
    let all = list(root)?;
    let main = all
        .iter()
        .find(|w| w.main)
        .ok_or_else(|| "This repository has no main worktree".to_string())?;
    let dir = worktree_dir(Path::new(&main.path), &format!("pr-{number}"));
    if let Some(w) = all.iter().find(|w| same_path(Path::new(&w.path), &dir)) {
        return Ok(w.clone());
    }
    if dir.exists() {
        return Err(format!(
            "{} already exists and is not a worktree",
            dir.display()
        ));
    }
    if let Some(parent) = dir.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let dir_str = dir.to_string_lossy().into_owned();
    git_out(
        root,
        &["worktree", "add", "--detach", &dir_str, "HEAD"],
        CHECKOUT,
    )?;
    if let Err(e) = gh_out(&dir_str, &["pr", "checkout", &number.to_string()], CHECKOUT) {
        // The folder was created a moment ago by this call and holds nothing
        // of the user's, so a forced remove is safe here (and only here).
        let _ = git_out(root, &["worktree", "remove", "--force", &dir_str], CHECKOUT);
        return Err(e);
    }
    list(root)?
        .into_iter()
        .find(|w| same_path(Path::new(&w.path), &dir))
        .ok_or_else(|| "The worktree was created but git does not list it".to_string())
}

#[tauri::command(async)]
pub fn gh_pr_list(root: String) -> Result<Vec<PullRequest>, String> {
    pr_list(&root)
}

#[tauri::command(async)]
pub fn gh_pr_worktree(root: String, number: u32) -> Result<Worktree, String> {
    pr_worktree(&root, number)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_normal_detached_locked_prunable_and_bare() {
        let text = "worktree /r/app\nHEAD aaa111\nbranch refs/heads/main\n\n\
                    worktree /r/app.worktrees/fix-login\nHEAD bbb222\nbranch refs/heads/fix/login\n\n\
                    worktree /r/app.worktrees/old\nHEAD ccc333\ndetached\nlocked testing\n\n\
                    worktree /r/gone\nHEAD ddd444\nbranch refs/heads/gone\nprunable gitdir file points to non-existent location\n";
        let w = parse_worktrees(text);
        assert_eq!(w.len(), 4);
        assert!(w[0].main && w[0].branch.as_deref() == Some("main") && w[0].head == "aaa111");
        assert!(!w[1].main && w[1].branch.as_deref() == Some("fix/login"));
        assert!(w[2].branch.is_none() && w[2].locked && !w[2].prunable);
        assert!(w[3].prunable && !w[3].locked);

        // A bare repo's own entry is skipped, and nothing else is "main".
        let bare = parse_worktrees(
            "worktree /r/app.git\nbare\n\nworktree /r/wt\nHEAD eee555\nbranch refs/heads/x\n",
        );
        assert_eq!(bare.len(), 1);
        assert!(!bare[0].main);
        assert!(parse_worktrees("").is_empty());
    }

    #[test]
    fn slug_keeps_safe_characters_only() {
        assert_eq!(slug("fix/login"), "fix-login");
        assert_eq!(slug("feat/a b:c"), "feat-a-b-c");
        assert_eq!(slug("v1.2_rc-3"), "v1.2_rc-3");
    }

    #[test]
    fn worktree_dir_is_a_sibling_of_the_repo() {
        assert_eq!(
            worktree_dir(Path::new("/work/app"), "fix-login"),
            PathBuf::from("/work/app.worktrees/fix-login")
        );
    }

    // ---- real git ------------------------------------------------------------

    struct Tmp(PathBuf);
    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// A repo with one commit in a fresh temp folder; None when git is missing.
    fn repo() -> Option<(Tmp, String)> {
        find_tool("git")?;
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let base = std::env::temp_dir().join(format!("pdwt-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(base.join("repo")).unwrap();
        let base = base.canonicalize().unwrap();
        let tmp = Tmp(base.clone());
        let repo = base.join("repo");
        std::fs::write(repo.join("a.txt"), "hello\n").unwrap();
        let g = |args: &[&str]| {
            let o = Command::new(find_tool("git").unwrap())
                .current_dir(&repo)
                .args(args)
                .env("GIT_AUTHOR_NAME", "t")
                .env("GIT_AUTHOR_EMAIL", "t@example.com")
                .env("GIT_COMMITTER_NAME", "t")
                .env("GIT_COMMITTER_EMAIL", "t@example.com")
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .env("GIT_CONFIG_GLOBAL", "/dev/null")
                .output()
                .unwrap();
            assert!(
                o.status.success(),
                "git {args:?}: {}",
                String::from_utf8_lossy(&o.stderr)
            );
        };
        g(&["init", "-q", "-b", "main"]);
        g(&["add", "."]);
        g(&["commit", "-q", "-m", "init"]);
        Some((tmp, repo.to_string_lossy().into_owned()))
    }

    #[test]
    fn create_reuse_switch_and_remove() {
        let Some((tmp, repo)) = repo() else { return };

        let all = list(&repo).unwrap();
        assert_eq!(all.len(), 1);
        assert!(all[0].main && all[0].current);

        let wt = add(&repo, "fix/login").unwrap();
        assert_eq!(Path::new(&wt.path), tmp.0.join("repo.worktrees/fix-login"));
        assert_eq!(wt.branch.as_deref(), Some("fix/login"));
        assert!(Path::new(&wt.path).join("a.txt").exists());

        // Asking again hands back the same worktree.
        let again = add(&repo, "fix/login").unwrap();
        assert_eq!(again.path, wt.path);
        assert_eq!(list(&repo).unwrap().len(), 2);

        // From inside the new worktree, that one is "current", the repo is "main".
        let from_wt = list(&wt.path).unwrap();
        assert_eq!(from_wt.len(), 2);
        assert!(from_wt.iter().any(|w| w.main && !w.current));
        assert!(from_wt
            .iter()
            .any(|w| w.current && !w.main && w.path == wt.path));

        // The open worktree and the main one are protected.
        assert!(remove(&wt.path, &wt.path).is_err());
        assert!(remove(&repo, &all[0].path).is_err());

        remove(&repo, &wt.path).unwrap();
        assert!(!Path::new(&wt.path).exists());
        assert_eq!(list(&repo).unwrap().len(), 1);
        // The branch is kept.
        assert!(git_succeeds(
            &repo,
            &["show-ref", "--verify", "--quiet", "refs/heads/fix/login"]
        ));
    }

    #[test]
    fn an_existing_branch_is_checked_out_not_recreated() {
        let Some((_tmp, repo)) = repo() else { return };
        assert!(git_succeeds(&repo, &["branch", "feature"]));
        let wt = add(&repo, "feature").unwrap();
        assert_eq!(wt.branch.as_deref(), Some("feature"));
    }

    #[test]
    fn refusals() {
        let Some((tmp, repo)) = repo() else { return };

        for bad in [
            "",
            "  ",
            "-x",
            "bad..name",
            "has space",
            "end.lock",
            "@{-1}",
        ] {
            assert_eq!(
                add(&repo, bad).unwrap_err(),
                "Invalid branch name",
                "{bad:?}"
            );
        }

        // A folder that is not a worktree is never reused.
        std::fs::create_dir_all(tmp.0.join("repo.worktrees/other")).unwrap();
        assert!(add(&repo, "other").unwrap_err().contains("not a worktree"));

        // Two branches that map to one folder name do not share it.
        add(&repo, "a/b").unwrap();
        assert!(add(&repo, "a-b")
            .unwrap_err()
            .contains("already a worktree for a/b"));

        // A branch that is checked out elsewhere: git's own message comes through.
        assert!(add(&repo, "main").unwrap_err().contains("already"));

        // Not a worktree of this repo.
        assert!(remove(&repo, tmp.0.to_str().unwrap()).is_err());
    }

    #[test]
    fn remove_refuses_a_worktree_with_uncommitted_changes() {
        let Some((_tmp, repo)) = repo() else { return };
        let wt = add(&repo, "dirty").unwrap();
        std::fs::write(Path::new(&wt.path).join("a.txt"), "changed\n").unwrap();
        let err = remove(&repo, &wt.path).unwrap_err();
        assert!(!err.is_empty());
        assert!(Path::new(&wt.path).exists(), "must not be force-removed");
    }
}

#[cfg(test)]
mod pr_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn counts_check_runs_and_status_contexts() {
        let items = vec![
            json!({"__typename":"CheckRun","status":"COMPLETED","conclusion":"SUCCESS"}),
            json!({"__typename":"CheckRun","status":"COMPLETED","conclusion":"SKIPPED"}),
            json!({"__typename":"CheckRun","status":"COMPLETED","conclusion":"NEUTRAL"}),
            json!({"__typename":"CheckRun","status":"COMPLETED","conclusion":"FAILURE"}),
            json!({"__typename":"CheckRun","status":"COMPLETED","conclusion":"TIMED_OUT"}),
            json!({"__typename":"CheckRun","status":"IN_PROGRESS","conclusion":""}),
            json!({"__typename":"CheckRun","status":"QUEUED","conclusion":null}),
            json!({"__typename":"StatusContext","state":"SUCCESS"}),
            json!({"__typename":"StatusContext","state":"ERROR"}),
            json!({"__typename":"StatusContext","state":"PENDING"}),
            json!({}),
        ];
        assert_eq!(
            count_checks(&items),
            Checks {
                pass: 4,
                fail: 3,
                pending: 4
            }
        );
    }

    #[test]
    fn no_checks_is_all_zero() {
        assert_eq!(count_checks(&[]), Checks::default());
    }

    #[test]
    fn parses_the_shape_gh_prints() {
        // Shape observed from `gh pr list --json ...` (gh 2.95); names are made up.
        // The StatusContext item is written from GitHub's documented shape.
        let json = r#"[
          {"author":{"id":"X","is_bot":false,"login":"ana","name":"Ana"},
           "headRefName":"fix/login","isDraft":false,"number":42,
           "reviewDecision":"REVIEW_REQUIRED",
           "statusCheckRollup":[
             {"__typename":"CheckRun","completedAt":"2026-01-01T00:00:00Z","conclusion":"SUCCESS",
              "detailsUrl":"https://example.test/1","name":"build","startedAt":"2026-01-01T00:00:00Z",
              "status":"COMPLETED","workflowName":"CI"},
             {"__typename":"StatusContext","context":"ci/x","state":"FAILURE","targetUrl":"https://example.test/2"}],
           "title":"Fix login redirect","updatedAt":"2026-01-02T10:00:00Z",
           "url":"https://github.com/o/r/pull/42"},
          {"author":{"login":"bot"},"headRefName":"b","isDraft":true,"number":43,
           "reviewDecision":"","statusCheckRollup":[],"title":"Draft","updatedAt":"","url":"u"},
          {"title":"no number, skipped"},
          {"number":44,"title":"sparse"}
        ]"#;
        let prs = parse_prs(json).unwrap();
        assert_eq!(prs.len(), 3);
        assert_eq!(prs[0].number, 42);
        assert_eq!(prs[0].author, "ana");
        assert_eq!(prs[0].branch, "fix/login");
        assert_eq!(prs[0].review, "REVIEW_REQUIRED");
        assert_eq!(
            prs[0].checks,
            Checks {
                pass: 1,
                fail: 1,
                pending: 0
            }
        );
        assert!(prs[1].draft && prs[1].review.is_empty());
        assert_eq!(prs[2].number, 44);
        assert_eq!(prs[2].author, "");
        assert_eq!(prs[2].checks, Checks::default());
        assert!(parse_prs("{}").is_err());
        assert!(parse_prs("not json").is_err());
        assert_eq!(parse_prs("[]").unwrap().len(), 0);
    }

    #[test]
    fn auth_problems_become_a_code() {
        let unauth = "To get started with GitHub CLI, please run:  gh auth login";
        assert_eq!(classify_gh_error(unauth), "gh-auth");
        assert_eq!(classify_gh_error("HTTP 401: Bad credentials"), "gh-auth");
        let other = "no git remotes found";
        assert_eq!(classify_gh_error(other), other);
    }

    /// Live: PLAYDOWN_LIVE_REPO=<clone with a GitHub origin> PLAYDOWN_LIVE_PR=<n>
    /// cargo test --lib live_pr -- --ignored --nocapture
    #[test]
    #[ignore]
    fn live_pr() {
        let root = std::env::var("PLAYDOWN_LIVE_REPO").expect("PLAYDOWN_LIVE_REPO");
        let n: u32 = std::env::var("PLAYDOWN_LIVE_PR")
            .expect("PLAYDOWN_LIVE_PR")
            .parse()
            .unwrap();
        let prs = pr_list(&root).unwrap();
        println!(
            "LIST {} open PRs: {:?}",
            prs.len(),
            prs.iter().map(|p| p.number).collect::<Vec<_>>()
        );
        let w = pr_worktree(&root, n).unwrap();
        println!("WORKTREE {:?}", w);
        let again = pr_worktree(&root, n).unwrap();
        assert_eq!(w.path, again.path, "second call must reuse the worktree");
    }
}
