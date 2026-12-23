//! Skills from a git repository: fetch a copy, show what is in it, and put
//! the chosen skills in place.
//!
//! `git` is the only program this feature starts and its only use of the
//! network: once per click on Fetch, to the address the user typed. It runs
//! as a stoppable job, is ended when the app quits, and the fetched copy is
//! removed after the install, on Cancel, on quit and at the next start.
//!
//! A skill is instructions and scripts that an agent follows with the user's
//! permissions. Nothing here judges them: the tab shows the files so the user
//! can read them first.

use super::ops::{self, Env};
use super::skill_ops::valid_new_name;
use super::skills;
use super::{show, tilde, Layout};
use crate::proc::{self, Job};
use crate::skills::sorted_entries;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, TryLockError};
use std::time::{Duration, Instant};

static REPO: Job = Job::new();
/// One fetch or install at a time, whichever window asks.
static BUSY: Mutex<()> = Mutex::new(());
/// A fetch is somewhere between its first step and its last.
static FETCHING: AtomicBool = AtomicBool::new(false);
/// Counts the requests to stop. A fetch gives up when it sees a new one.
static STOPS: AtomicU64 = AtomicU64::new(0);
/// What a stopped fetch answers. The tab knows it is not a failure.
const STOPPED: &str = "stopped";
const CLONE_TIMEOUT: Duration = Duration::from_secs(120);
const GIT_TIMEOUT: Duration = Duration::from_secs(20);
/// More than this on disk and the fetch is stopped. A repository can unpack
/// to far more than it downloads.
const MAX_CLONE: u64 = 1024 * 1024 * 1024;
const MAX_FOUND: usize = 200;
const MAX_FILES: usize = 2000;
const MAX_BYTES: u64 = 20 * 1024 * 1024;
/// Files of one skill sent to the tab; the rest is only counted.
const SHOWN_FILES: usize = 300;
/// How deep to look for SKILL.md when none is in a usual place.
const SEARCH_DEPTH: u32 = 4;
const SCRIPT_ENDINGS: [&str; 8] = [".sh", ".py", ".js", ".ts", ".rb", ".pl", ".ps1", ".bat"];
const STALE: &str = "That list is not there any more. Fetch again.";

// ---- the address -----------------------------------------------------------

#[derive(Debug, PartialEq)]
pub(super) struct Spec {
    url: String,
    /// A branch or tag. None = the repository's default branch.
    rev: Option<String>,
    /// Only look below this folder.
    subpath: Option<String>,
}

/// Accepted: `owner/repo` (GitHub), a GitHub or GitLab page of a repository
/// or of a folder in it, and any other `https://`, `ssh://` or `user@host:`
/// address. A branch is given as `#branch`, or by the `/tree/<branch>` of a
/// page link. Everything else is refused, and so is an address that carries
/// a password.
pub(super) fn parse(source: &str) -> Result<Spec, String> {
    let s = source.trim();
    if s.is_empty() {
        return Err("Enter a repository: owner/repo, or a git address.".into());
    }
    let odd = |c: char| c.is_whitespace() || c.is_control();
    if s.starts_with('-') || s.chars().any(odd) {
        return Err("That is not a repository address.".into());
    }
    let (body, hash) = match s.rsplit_once('#') {
        Some((body, rev)) => (body, Some(rev.to_string())),
        None => (s, None),
    };
    // In a link copied from a browser, what follows "#" is a place on the
    // page ("#readme"). Only an address that ends in ".git" is certainly not
    // such a link.
    let mut anchor = false;
    let mut spec = if let Some(rest) = body.strip_prefix("https://") {
        let spec = https(rest)?;
        anchor = spec.rev.is_some() || !spec.url.ends_with(".git");
        spec
    } else if let Some(rest) = body.strip_prefix("ssh://") {
        let at = rest.split('/').next().unwrap_or("");
        let (user, host) = match at.rsplit_once('@') {
            Some((user, host)) => (Some(user), host),
            None => (None, at),
        };
        if user.is_some_and(|u| u.contains(':')) {
            return Err(PASSWORD.into());
        }
        if !user.is_none_or(user_ok) || !host_ok(host) {
            return Err(ONLY.into());
        }
        plain(body)
    } else if let Some((who, path)) = body.split_once(':') {
        // `git@host:group/repo.git`
        let ok = who
            .split_once('@')
            .is_some_and(|(user, host)| user_ok(user) && host_ok(host))
            && !path.is_empty()
            && !path.starts_with('/')
            && !path.contains(':');
        if !ok {
            return Err(ONLY.into());
        }
        plain(body)
    } else {
        let word = |w: &str| {
            !w.is_empty()
                && !w.starts_with('.')
                && w.chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
        };
        match body.split('/').collect::<Vec<_>>()[..] {
            [owner, repo] if word(owner) && word(repo) => {
                plain(&format!("https://github.com/{owner}/{repo}"))
            }
            _ => return Err(ONLY.into()),
        }
    };
    if hash.is_some() && !anchor {
        spec.rev = hash;
    }
    if let Some(rev) = &spec.rev {
        let ok = !rev.is_empty()
            && !rev.starts_with('-')
            && !rev.contains("..")
            && rev
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '/'));
        if !ok {
            return Err("That branch or tag name cannot be used.".into());
        }
    }
    if let Some(sub) = &spec.subpath {
        let plain = Path::new(sub)
            .components()
            .all(|c| matches!(c, Component::Normal(_)));
        if !plain {
            return Err("That folder path cannot be used.".into());
        }
    }
    Ok(spec)
}

const ONLY: &str = "Use owner/repo, or an https or ssh address of a git repository.";
const PASSWORD: &str = "Leave the user name and password out of the address.";
const BAD_LINK: &str = "That link has a part that cannot be read.";

/// A host name, with or without a port. The address ends up in front of ssh
/// or curl, so nothing but the plain characters of a name gets through.
fn host_ok(host: &str) -> bool {
    let (name, port) = match host.rsplit_once(':') {
        Some((name, port)) => (name, Some(port)),
        None => (host, None),
    };
    port.is_none_or(|p| !p.is_empty() && p.len() <= 5 && p.bytes().all(|b| b.is_ascii_digit()))
        && name.starts_with(|c: char| c.is_ascii_alphanumeric())
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-'))
}

fn user_ok(user: &str) -> bool {
    user.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_')
        && user
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

/// One part of a web link with its `%20` and the like read. None = it is not
/// text that can be part of a path.
fn decode(part: &str) -> Option<String> {
    let bytes = part.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = bytes.get(i + 1..i + 3)?;
            if !hex.iter().all(u8::is_ascii_hexdigit) {
                return None;
            }
            out.push(u8::from_str_radix(std::str::from_utf8(hex).ok()?, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    let text = String::from_utf8(out).ok()?;
    (!text.is_empty() && !text.chars().any(char::is_control)).then_some(text)
}

fn plain(url: &str) -> Spec {
    Spec {
        url: url.to_string(),
        rev: None,
        subpath: None,
    }
}

/// `rest` is what follows `https://`.
fn https(rest: &str) -> Result<Spec, String> {
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    if host.contains('@') {
        return Err(PASSWORD.into());
    }
    if !host_ok(host) {
        return Err(ONLY.into());
    }
    let parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
    // The branch and the folder of a page link, as the browser wrote them.
    let read = |part: &str| decode(part).ok_or(BAD_LINK);
    let folder = |parts: &[&str]| -> Result<Option<String>, &str> {
        let read: Vec<String> = parts.iter().map(|p| read(p)).collect::<Result<_, _>>()?;
        Ok((!read.is_empty()).then(|| read.join("/")))
    };
    if host.eq_ignore_ascii_case("github.com") {
        return match parts[..] {
            [owner, repo] => Ok(plain(&format!("https://github.com/{owner}/{repo}"))),
            [owner, repo, "tree", rev, ..] => Ok(Spec {
                url: format!("https://github.com/{owner}/{repo}"),
                rev: Some(read(rev)?),
                subpath: folder(&parts[4..])?,
            }),
            _ => Err(
                "Paste the link of the repository, or of a folder in it (a link with /tree/)."
                    .into(),
            ),
        };
    }
    // GitLab, here or self-hosted: `<group>/<repo>/-/tree/<branch>/<folder>`.
    if let Some(dash) = parts.iter().position(|p| *p == "-") {
        return match parts[dash + 1..] {
            ["tree", rev, ..] if dash >= 2 => Ok(Spec {
                url: format!("https://{host}/{}", parts[..dash].join("/")),
                rev: Some(read(rev)?),
                subpath: folder(&parts[dash + 3..])?,
            }),
            _ => Err(
                "Paste the link of the repository, or of a folder in it (a link with /-/tree/)."
                    .into(),
            ),
        };
    }
    Ok(plain(&format!("https://{rest}")))
}

/// The last part of the address, for a repository that is one skill.
fn repo_name(url: &str) -> String {
    let end = url
        .trim_end_matches('/')
        .rsplit(['/', ':'])
        .next()
        .unwrap_or("");
    end.strip_suffix(".git").unwrap_or(end).to_string()
}

// ---- the fetched copy ------------------------------------------------------

/// What Fetch leaves next to the copy, for Install to pick up.
#[derive(Serialize, Deserialize)]
struct Session {
    /// The project the list was made for; None = the user's own folders.
    root: Option<String>,
    /// The address as it was typed.
    source: String,
    url: String,
    rev: Option<String>,
    subpath: Option<String>,
    commit: String,
    /// Files that are links in the repository. They are shown and not copied.
    links: Vec<String>,
}

fn work_dir(l: &Layout) -> PathBuf {
    l.playdown.join("tmp/agentcfg")
}

/// Remove every fetched copy.
pub(super) fn clear(l: &Layout) {
    let _ = std::fs::remove_dir_all(work_dir(l));
}

/// Fetching and installing take turns: a copy is never removed under an
/// install that reads from it.
fn busy() -> Result<MutexGuard<'static, ()>, String> {
    match BUSY.try_lock() {
        Ok(turn) => Ok(turn),
        Err(TryLockError::Poisoned(broken)) => Ok(broken.into_inner()),
        Err(TryLockError::WouldBlock) => {
            Err("Another fetch or install is still running.".to_string())
        }
    }
}

/// A session id becomes part of a path.
fn id_ok(session: &str) -> bool {
    !session.is_empty() && session.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-')
}

/// Stop the fetch that is running. It removes its own copy on the way out.
pub(super) fn stop_fetch() {
    STOPS.fetch_add(1, Ordering::AcqRel);
    // Asked again and again until the fetch is over: one request could land
    // in the moment before git starts and be lost.
    let give_up = Instant::now() + Duration::from_secs(3);
    while FETCHING.load(Ordering::Acquire) && Instant::now() < give_up {
        REPO.stop();
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Remove one fetched copy: its list was closed without an install.
pub(super) fn discard(l: &Layout, session: &str) {
    if !id_ok(session) {
        return;
    }
    if let Ok(_turn) = busy() {
        let _ = std::fs::remove_dir_all(work_dir(l).join(session));
    }
}

/// When the app quits: git is stopped, an install that is copying gets a
/// moment to finish, and no fetched copy stays behind.
pub(super) fn shutdown(l: Option<&Layout>) {
    stop_fetch();
    let give_up = Instant::now() + Duration::from_secs(3);
    loop {
        match busy() {
            Ok(_turn) => {
                if let Some(l) = l {
                    clear(l);
                }
                return;
            }
            Err(_) if Instant::now() >= give_up => return,
            Err(_) => std::thread::sleep(Duration::from_millis(20)),
        }
    }
}

#[derive(Serialize)]
pub struct Listing {
    session: String,
    url: String,
    commit: String,
    skills: Vec<RepoSkill>,
}

#[derive(Serialize)]
struct RepoSkill {
    name: String,
    description: String,
    /// Its folder in the fetched copy, for reading before installing.
    dir: String,
    files: Vec<RepoFile>,
    /// Files left out of `files`, to keep the answer small.
    more: usize,
    /// Why it cannot be installed from here.
    blocked: Option<String>,
    /// A skill of this name is installed: what the fetched one would change.
    installed: Option<Changes>,
}

#[derive(Serialize)]
struct RepoFile {
    path: String,
    size: u64,
    /// Something an agent may run.
    script: bool,
    /// A link in the repository: not copied.
    link: bool,
}

#[derive(Serialize)]
struct Changes {
    /// The installed folder.
    dir: String,
    changed: Vec<String>,
    added: Vec<String>,
    removed: Vec<String>,
}

pub(super) fn fetch(l: &Layout, source: &str) -> Result<Listing, String> {
    fetch_spec(l, &parse(source)?, source.trim(), false)
}

/// Sets `FETCHING` back however the fetch ends.
struct Fetching;

impl Drop for Fetching {
    fn drop(&mut self) {
        FETCHING.store(false, Ordering::Release);
    }
}

/// `allow_file`: tests fetch from a repository in a temporary folder.
fn fetch_spec(l: &Layout, spec: &Spec, source: &str, allow_file: bool) -> Result<Listing, String> {
    let git = proc::find_tool("git").ok_or("git was not found on this computer.")?;
    let _turn = busy()?;
    let asked = STOPS.load(Ordering::Acquire);
    FETCHING.store(true, Ordering::Release);
    let _fetching = Fetching;
    fetch_steps(l, spec, source, allow_file, &git, &|| {
        STOPS.load(Ordering::Acquire) != asked
    })
}

/// `stopped` is asked before git is started and after every step: a stop can
/// come while no git runs that could be ended.
fn fetch_steps(
    l: &Layout,
    spec: &Spec,
    source: &str,
    allow_file: bool,
    git: &Path,
    stopped: &dyn Fn() -> bool,
) -> Result<Listing, String> {
    let go_on = || match stopped() {
        true => Err(STOPPED.to_string()),
        false => Ok(()),
    };
    // One fetched copy at a time.
    clear(l);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let id = format!("{nanos:x}-{:x}", std::process::id());
    let dir = work_dir(l).join(&id);
    let made = (|| {
        private_dir(&dir)?;
        let repo = dir.join("repo");
        go_on()?;
        clone(git, spec, &repo, allow_file)?;
        go_on()?;
        let commit = git_out(git, &repo, &["rev-parse", "HEAD"])?;
        // Mode 120000 is a link. With `core.symlinks=false` git wrote those
        // as small text files, so the mode is the only place that says so.
        let links: Vec<String> = git_out(git, &repo, &["ls-files", "-s", "-z"])?
            .split('\0')
            .filter_map(|line| line.split_once('\t'))
            .filter(|(mode, _)| mode.starts_with("120000"))
            .map(|(_, path)| path.to_string())
            .collect();
        go_on()?;
        let _ = std::fs::remove_dir_all(repo.join(".git"));
        let session = Session {
            root: l.root.as_deref().map(show),
            source: source.to_string(),
            url: spec.url.clone(),
            rev: spec.rev.clone(),
            subpath: spec.subpath.clone(),
            commit: commit.trim().to_string(),
            links,
        };
        let json = serde_json::to_vec(&session).map_err(|e| e.to_string())?;
        std::fs::write(dir.join("session.json"), json).map_err(|e| e.to_string())?;
        let links: HashSet<String> = session.links.iter().cloned().collect();
        let skills: Vec<RepoSkill> = find_skills(&repo, &session)?
            .into_iter()
            .map(|(name, at)| describe(l, &links, &repo, name, &at).for_the_tab())
            .collect();
        if skills.is_empty() {
            return Err("No skill was found there: no folder with a SKILL.md.".to_string());
        }
        go_on()?;
        Ok(Listing {
            session: id.clone(),
            url: session.url,
            commit: session.commit,
            skills,
        })
    })();
    if made.is_err() {
        let _ = std::fs::remove_dir_all(&dir);
    }
    made
}

fn private_dir(dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let only_me = std::fs::Permissions::from_mode(0o700);
        std::fs::set_permissions(dir, only_me).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// A shallow copy of one branch. Only https and ssh are let through; hooks
/// are off; links are written as plain files, so nothing in the copy can
/// point outside it; large-file downloads and submodules are not fetched.
fn clone(git: &Path, spec: &Spec, dest: &Path, allow_file: bool) -> Result<(), String> {
    let mut cmd = Command::new(git);
    for setting in [
        "protocol.allow=never",
        "protocol.https.allow=always",
        "protocol.ssh.allow=always",
        "core.hooksPath=/dev/null",
        "core.symlinks=false",
        "core.fsmonitor=false",
    ] {
        cmd.args(["-c", setting]);
    }
    // Said outright: a setting of the user's for one protocol would win over
    // the general "never" above.
    let file = if allow_file { "always" } else { "never" };
    cmd.args(["-c", &format!("protocol.file.allow={file}")]);
    cmd.args(["-c", "protocol.ext.allow=never"]);
    cmd.args(["clone", "--depth", "1", "--single-branch", "--no-tags"]);
    if let Some(rev) = &spec.rev {
        cmd.arg("--branch").arg(rev);
    }
    cmd.arg("--")
        .arg(&spec.url)
        .arg(dest)
        .env("GIT_LFS_SKIP_SMUDGE", "1");
    // While git writes, the size of what it wrote is watched.
    let (over, done) = (AtomicBool::new(false), AtomicBool::new(false));
    let out = std::thread::scope(|scope| {
        scope.spawn(|| {
            // A look once a second, and short naps so the end of git is
            // noticed at once.
            let mut look = Instant::now() + Duration::from_secs(1);
            while !done.load(Ordering::Acquire) {
                std::thread::sleep(Duration::from_millis(100));
                if Instant::now() < look {
                    continue;
                }
                look = Instant::now() + Duration::from_secs(1);
                if larger_than(dest, MAX_CLONE) {
                    over.store(true, Ordering::Release);
                    REPO.stop();
                    return;
                }
            }
        });
        let out = REPO.run(&mut cmd, CLONE_TIMEOUT);
        done.store(true, Ordering::Release);
        out
    });
    let out = out.map_err(|e| match e.as_str() {
        STOPPED if over.load(Ordering::Acquire) => {
            "The repository takes more than 1 GB on disk, so the fetch was stopped.".to_string()
        }
        "timed out" => "git took more than two minutes and was stopped.".to_string(),
        _ => e,
    })?;
    if !out.status.success() {
        return Err(proc::last_lines(&proc::failure_text(&out), 3));
    }
    Ok(())
}

/// Whether the files under `dir` add up to more than `cap` bytes. Stops
/// counting as soon as they do.
fn larger_than(dir: &Path, cap: u64) -> bool {
    let mut total = 0u64;
    let mut todo = vec![dir.to_path_buf()];
    while let Some(dir) = todo.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            // Not followed: a link counts as itself.
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            if meta.is_dir() {
                todo.push(entry.path());
            } else {
                total += meta.len();
                if total > cap {
                    return true;
                }
            }
        }
    }
    false
}

/// A short git command in the fetched copy. It can be stopped like the fetch.
fn git_out(git: &Path, repo: &Path, args: &[&str]) -> Result<String, String> {
    let mut cmd = Command::new(git);
    cmd.args(["-c", "core.fsmonitor=false"])
        .arg("-C")
        .arg(repo)
        .args(args);
    let out = REPO.run(&mut cmd, GIT_TIMEOUT)?;
    if !out.status.success() {
        return Err(proc::last_lines(&proc::failure_text(&out), 3));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// A real folder with a visible name. Links are not followed.
fn plain_dir(path: &Path) -> bool {
    !file_name(path).starts_with('.') && std::fs::symlink_metadata(path).is_ok_and(|m| m.is_dir())
}

/// The skills in a fetched copy, as `(name, folder)`. The usual places come
/// first; only when they hold nothing is the rest searched. Repositories
/// often keep skills of their own tooling in hidden folders, and those are
/// not for installing.
fn find_skills(repo: &Path, session: &Session) -> Result<Vec<(String, PathBuf)>, String> {
    let base = match &session.subpath {
        Some(sub) => repo.join(sub),
        None => repo.to_path_buf(),
    };
    if !std::fs::symlink_metadata(&base).is_ok_and(|m| m.is_dir()) {
        let sub = session.subpath.as_deref().unwrap_or("");
        return Err(format!("There is no folder {sub} in that repository."));
    }
    let is_skill = |dir: &Path| dir.join("SKILL.md").is_file();
    let mut dirs: Vec<PathBuf> = Vec::new();
    if is_skill(&base) {
        dirs.push(base.clone());
    }
    for place in ["skills", ".agents/skills", ".claude/skills"] {
        let inside = sorted_entries(&base.join(place));
        dirs.extend(inside.into_iter().filter(|d| plain_dir(d) && is_skill(d)));
    }
    if dirs.is_empty() {
        search(&base, SEARCH_DEPTH, &mut dirs);
    }
    dirs.truncate(MAX_FOUND);
    let mut out: Vec<(String, PathBuf)> = Vec::new();
    for dir in dirs {
        // A repository (or the linked folder) that is itself the skill.
        let name = match dir == *repo {
            true => repo_name(&session.url),
            false => file_name(&dir),
        };
        if !out.iter().any(|(n, _)| *n == name) {
            out.push((name, dir));
        }
    }
    Ok(out)
}

fn search(dir: &Path, depth: u32, out: &mut Vec<PathBuf>) {
    for sub in sorted_entries(dir) {
        if out.len() >= MAX_FOUND {
            return;
        }
        if !plain_dir(&sub) || file_name(&sub) == "node_modules" {
            continue;
        }
        if sub.join("SKILL.md").is_file() {
            out.push(sub);
        } else if depth > 1 {
            search(&sub, depth - 1, out);
        }
    }
}

fn is_link(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink())
}

/// `links`: the paths that are links in the repository.
fn describe(
    l: &Layout,
    links: &HashSet<String>,
    repo: &Path,
    name: String,
    dir: &Path,
) -> RepoSkill {
    let within = dir.strip_prefix(repo).unwrap_or(Path::new(""));
    let listed = skills::listing(dir);
    let mut files: Vec<RepoFile> = Vec::new();
    for (path, size) in listed.iter().flatten() {
        // `listing` writes a real link as "name -> target". Git was told to
        // write links as plain files, so none is expected; one that is there
        // anyway is shown as a link. A plain file may well have " -> " in
        // its name, and keeps it.
        let there = std::fs::symlink_metadata(dir.join(path)).is_ok();
        let (path, real_link) = match path.split_once(" -> ") {
            Some((head, _)) if !there => (head, true),
            _ => (path.as_str(), false),
        };
        let in_repo = within.join(path).to_string_lossy().into_owned();
        let link = real_link || links.contains(&in_repo);
        files.push(RepoFile {
            script: !link && is_script(&dir.join(path), path),
            path: path.to_string(),
            size: *size,
            link,
        });
    }
    let blocked = if !valid_new_name(&name) {
        Some("Its folder name cannot be used here.")
    } else if listed.is_none() || files.len() > MAX_FILES {
        Some("It has more than 2,000 files.")
    } else if files.iter().map(|f| f.size).sum::<u64>() > MAX_BYTES {
        Some("It is larger than 20 MB.")
    } else {
        None
    };
    RepoSkill {
        description: skills::description(dir),
        installed: changes(l, &name, dir, &files),
        dir: show(dir),
        blocked: blocked.map(str::to_string),
        name,
        files,
        more: 0,
    }
}

impl RepoSkill {
    /// As sent to the tab: a long file list is cut, and a skill that cannot
    /// be installed is not listed file by file.
    fn for_the_tab(mut self) -> Self {
        if self.blocked.is_some() {
            self.files.clear();
            self.installed = None;
        }
        self.more = self.files.len().saturating_sub(SHOWN_FILES);
        self.files.truncate(SHOWN_FILES);
        self
    }
}

fn is_script(file: &Path, rel: &str) -> bool {
    #[cfg(unix)]
    let runnable = {
        use std::os::unix::fs::PermissionsExt;
        std::fs::metadata(file).is_ok_and(|m| m.permissions().mode() & 0o111 != 0)
    };
    #[cfg(not(unix))]
    let runnable = {
        let _ = file;
        false
    };
    runnable
        || rel.split('/').rev().skip(1).any(|part| part == "scripts")
        || SCRIPT_ENDINGS.iter().any(|end| rel.ends_with(end))
}

/// What installing `new` would change in the installed skill of that name.
fn changes(l: &Layout, name: &str, new: &Path, files: &[RepoFile]) -> Option<Changes> {
    let dirs = skills::dirs(l);
    // The shared folder's copy if there is one, else the next in the map.
    let old = skills::copies(&dirs, name)
        .into_iter()
        .find_map(|c| c.real)?;
    let had = skills::listing(&old).unwrap_or_default();
    let mut out = Changes {
        dir: show(&old),
        changed: Vec::new(),
        added: Vec::new(),
        removed: Vec::new(),
    };
    for f in files.iter().filter(|f| !f.link) {
        match had.iter().find(|(path, _)| *path == f.path) {
            None => out.added.push(f.path.clone()),
            Some((_, size)) => {
                let same = *size == f.size
                    && matches!(
                        (std::fs::read(old.join(&f.path)), std::fs::read(new.join(&f.path))),
                        (Ok(a), Ok(b)) if a == b
                    );
                if !same {
                    out.changed.push(f.path.clone());
                }
            }
        }
    }
    for (path, _) in &had {
        if !files.iter().any(|f| !f.link && f.path == *path) {
            out.removed.push(path.clone());
        }
    }
    Some(out)
}

// ---- installing ------------------------------------------------------------

/// Put the chosen skills in place: in the shared folder with a link for
/// Claude Code, so all five agents read them. A skill that is already
/// installed is replaced where it is, and only with `replace`; the old
/// folder goes to the Trash.
pub(super) fn install(
    l: &Layout,
    session: &str,
    picks: &[String],
    replace: bool,
    env: &Env,
) -> Result<String, String> {
    if !id_ok(session) {
        return Err(STALE.into());
    }
    let _turn = busy()?;
    let dir = work_dir(l).join(session);
    let meta: Session = std::fs::read(dir.join("session.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .ok_or(STALE)?;
    if meta.root != l.root.as_deref().map(show) {
        return Err("That list was fetched for another folder. Fetch again.".into());
    }
    if picks.is_empty() {
        return Err("Nothing was chosen.".into());
    }
    let repo = dir.join("repo");
    let found = find_skills(&repo, &meta)?;
    let links: HashSet<String> = meta.links.iter().cloned().collect();
    let mut done: Vec<&str> = Vec::new();
    // What went half right: the skill is in place, something around it is not.
    let mut notes: Vec<String> = Vec::new();
    let mut failed = None;
    for pick in picks {
        match install_one(l, &links, &repo, &found, pick, replace, env) {
            Ok(note) => {
                done.push(pick);
                notes.extend(note);
            }
            Err(e) => {
                failed = Some(e);
                break;
            }
        }
    }
    // Also after a failure: what did get installed should know its source.
    let recorded = record(l, &meta, &done);
    match failed {
        Some(e) if done.is_empty() => Err(e),
        Some(e) => Err(format!("{e} Installed before that: {}.", done.join(", "))),
        None => {
            recorded?;
            let _ = std::fs::remove_dir_all(&dir);
            notes.insert(0, format!("Installed {}.", done.join(", ")));
            Ok(notes.join(" "))
        }
    }
}

/// Copy the fetched skill to `to`, and let it take that place only when the
/// copy is, file for file, what was shown.
fn put_copy(
    from: &Path,
    to: &Path,
    skip: &dyn Fn(&str) -> bool,
    shown: &[(String, u64)],
    replace: Option<&Env>,
) -> Result<(), String> {
    let staged = ops::stage(from, to, skip)?;
    if skills::listing(staged.path()).as_deref() != Some(shown) {
        return Err("the copy did not come out as the fetched files".into());
    }
    staged.commit(replace)
}

/// Ok(Some) = installed, with something the user should still know.
fn install_one(
    l: &Layout,
    links: &HashSet<String>,
    repo: &Path,
    found: &[(String, PathBuf)],
    pick: &str,
    replace: bool,
    env: &Env,
) -> Result<Option<String>, String> {
    let (_, from) = found
        .iter()
        .find(|(name, _)| name == pick)
        .ok_or_else(|| format!("{pick} is not in the fetched copy."))?;
    let info = describe(l, links, repo, pick.to_string(), from);
    if let Some(why) = info.blocked {
        return Err(format!("{pick}: {why}"));
    }
    // Left out: what the list leaves out, and every link, whether git wrote
    // it as a plain file or it is a real one.
    let skip = |rel: &str| {
        rel.split('/')
            .any(|part| part == ".git" || part == ".DS_Store")
            || info.files.iter().any(|f| f.link && f.path == rel)
            || is_link(&from.join(rel))
    };
    let shown: Vec<(String, u64)> = info
        .files
        .iter()
        .filter(|f| !f.link)
        .map(|f| (f.path.clone(), f.size))
        .collect();
    let fail = |e: String| format!("{pick}: {e}.");
    let dirs = skills::dirs(l);
    let copies = skills::copies(&dirs, pick);
    if copies.is_empty() {
        let shared = dirs[0].path.join(pick);
        let claude = dirs[1].path.join(pick);
        put_copy(from, &shared, &skip, &shown, None).map_err(fail)?;
        // Claude Code's skills folder can itself be a link to the shared
        // one: then the skill is there already.
        let real = |p: &Path| p.canonicalize().ok();
        if real(&claude).is_some() && real(&claude) == real(&shared) {
            return Ok(None);
        }
        return Ok(ops::link(l, &claude, &shared).err().map(|e| {
            format!(
                "{pick} is in {}, but the link for Claude Code could not be made: {e}.",
                tilde(l, &shared)
            )
        }));
    }
    // Each real folder once: two skills folders can be one and the same.
    let mut seen: Vec<&PathBuf> = Vec::new();
    let mut folders: Vec<&Path> = Vec::new();
    for c in copies.iter().filter(|c| !c.link) {
        if let Some(real) = c.real.as_ref().filter(|r| !seen.contains(r)) {
            seen.push(real);
            folders.push(&c.path);
        }
    }
    if folders.is_empty() {
        return Err(format!(
            "{pick} is only a link here, and its folder is somewhere else or gone. Update it where it lives, or delete it first."
        ));
    }
    if !replace {
        return Err(format!(
            "{pick} is already installed. Tick Replace to put the fetched version in its place."
        ));
    }
    for at in folders {
        put_copy(from, at, &skip, &shown, Some(env)).map_err(fail)?;
    }
    Ok(None)
}

// ---- where a skill came from -----------------------------------------------

/// One line of `~/.playdown/skills.json`: a skill installed from here and
/// the repository it came from. Kept by scope and name, not by path, so it
/// survives the moves between the shared folder and Claude Code's.
#[derive(Serialize, Deserialize, Clone)]
pub(super) struct Origin {
    pub root: Option<String>,
    pub name: String,
    /// The address as it was typed: what the install box takes again, with
    /// the branch and the folder it named.
    pub source: String,
    pub url: String,
    pub rev: Option<String>,
    pub commit: String,
    pub installed_at: u64,
}

#[derive(Serialize, Deserialize)]
struct Origins {
    version: u32,
    skills: Vec<Origin>,
}

fn origins_file(l: &Layout) -> PathBuf {
    l.playdown.join("skills.json")
}

/// Err = there is a file, but it cannot be read or this version did not
/// write it.
fn read_origins(l: &Layout) -> Result<Vec<Origin>, ()> {
    let bytes = match std::fs::read(origins_file(l)) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(_) => return Err(()),
    };
    match serde_json::from_slice::<Origins>(&bytes) {
        Ok(o) if o.version == 1 => Ok(o.skills),
        _ => Err(()),
    }
}

pub(super) fn origins(l: &Layout) -> Vec<Origin> {
    read_origins(l).unwrap_or_default()
}

fn record(l: &Layout, s: &Session, names: &[&str]) -> Result<(), String> {
    if names.is_empty() {
        return Ok(());
    }
    let file = origins_file(l);
    let mut all = read_origins(l).unwrap_or_else(|()| {
        // Not ours to overwrite: it stays, under another name.
        let _ = std::fs::rename(&file, file.with_extension("json.unreadable"));
        Vec::new()
    });
    let root = l.root.as_deref().map(show);
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    all.retain(|o| !(o.root == root && names.contains(&o.name.as_str())));
    all.extend(names.iter().map(|name| Origin {
        root: root.clone(),
        name: name.to_string(),
        source: s.source.clone(),
        url: s.url.clone(),
        rev: s.rev.clone(),
        commit: s.commit.clone(),
        installed_at: now,
    }));
    // Forget skills that are gone, and projects that are gone.
    let dirs = skills::dirs(l);
    all.retain(|o| match &o.root {
        r if *r == root => !skills::copies(&dirs, &o.name).is_empty(),
        Some(r) => Path::new(r).is_dir(),
        None => true,
    });
    let json = serde_json::to_vec_pretty(&Origins {
        version: 1,
        skills: all,
    })
    .map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&l.playdown).map_err(|e| e.to_string())?;
    // Written whole or not at all.
    let part = file.with_extension("json.part");
    std::fs::write(&part, json).map_err(|e| e.to_string())?;
    std::fs::rename(&part, &file).map_err(|e| e.to_string())
}

#[cfg(all(test, unix))]
mod tests {
    use super::super::ops::testutil::FakeTrash;
    use super::super::testutil::*;
    use super::*;

    const SKILL: &str = "---\nname: x\ndescription: Does a thing\n---\nBody\n";

    /// Fetching and installing take turns in the whole process, so the tests
    /// that do either take turns as well.
    static SERIAL: Mutex<()> = Mutex::new(());

    fn serial() -> MutexGuard<'static, ()> {
        SERIAL.lock().unwrap_or_else(|broken| broken.into_inner())
    }

    fn spec(url: &str, rev: Option<&str>, subpath: Option<&str>) -> Spec {
        Spec {
            url: url.into(),
            rev: rev.map(str::to_string),
            subpath: subpath.map(str::to_string),
        }
    }

    #[test]
    fn addresses_that_are_accepted() {
        let gh = "https://github.com/vercel-labs/skills";
        for (typed, want) in [
            ("vercel-labs/skills", spec(gh, None, None)),
            ("  vercel-labs/skills\n", spec(gh, None, None)),
            (
                "https://github.com/vercel-labs/skills",
                spec(gh, None, None),
            ),
            (
                "https://github.com/vercel-labs/skills/",
                spec(gh, None, None),
            ),
            (
                "https://GitHub.com/vercel-labs/skills/tree/main",
                spec(gh, Some("main"), None),
            ),
            (
                "https://github.com/vercel-labs/skills/tree/v1.2/skills/find-skills",
                spec(gh, Some("v1.2"), Some("skills/find-skills")),
            ),
            ("vercel-labs/skills#next", spec(gh, Some("next"), None)),
            (
                "https://gitlab.com/gitlab-org/cli/-/tree/main/docs/skills",
                spec(
                    "https://gitlab.com/gitlab-org/cli",
                    Some("main"),
                    Some("docs/skills"),
                ),
            ),
            (
                "https://gitlab.com/group/sub/repo",
                spec("https://gitlab.com/group/sub/repo", None, None),
            ),
            (
                "https://git.example.com/team/repo.git#release/2",
                spec(
                    "https://git.example.com/team/repo.git",
                    Some("release/2"),
                    None,
                ),
            ),
            (
                "ssh://git@example.com/team/repo.git",
                spec("ssh://git@example.com/team/repo.git", None, None),
            ),
            (
                "git@github.com:owner/repo.git",
                spec("git@github.com:owner/repo.git", None, None),
            ),
            (
                "git@github.com:owner/repo.git#v2",
                spec("git@github.com:owner/repo.git", Some("v2"), None),
            ),
            (
                "ssh://git@example.com:2222/team/repo.git#dev",
                spec(
                    "ssh://git@example.com:2222/team/repo.git",
                    Some("dev"),
                    None,
                ),
            ),
            // A link copied from a browser: what follows "#" is a place on
            // the page, not a branch.
            (
                "https://github.com/vercel-labs/skills#readme",
                spec(gh, None, None),
            ),
            (
                "https://github.com/vercel-labs/skills/tree/main/skills#usage",
                spec(gh, Some("main"), Some("skills")),
            ),
            (
                "https://gitlab.com/group/sub/repo#install",
                spec("https://gitlab.com/group/sub/repo", None, None),
            ),
            // The browser's way of writing "/" and a space.
            (
                "https://github.com/o/r/tree/feature%2Fx/my%20skills/one",
                spec(
                    "https://github.com/o/r",
                    Some("feature/x"),
                    Some("my skills/one"),
                ),
            ),
        ] {
            assert_eq!(parse(typed).as_ref(), Ok(&want), "{typed}");
        }
        assert_eq!(repo_name("https://github.com/owner/my-skill"), "my-skill");
        assert_eq!(repo_name("git@github.com:owner/repo.git"), "repo");
        assert_eq!(repo_name("https://example.com/a/b.git/"), "b");
    }

    #[test]
    fn addresses_that_are_refused() {
        for typed in [
            "",
            "   ",
            "-u",
            "--upload-pack=touch /tmp/x",
            "owner/repo --depth",
            "owner/repo\u{7}",
            "http://github.com/owner/repo",
            "file:///etc/passwd",
            "ext::sh",
            "git://example.com/repo.git",
            "/Users/me/repo",
            "./repo",
            "../repo",
            "~/repo",
            "repo",
            "a/b/c",
            ".hidden/repo",
            "https://user:secret@github.com/owner/repo",
            "https://token@example.com/owner/repo",
            "ssh://git:secret@example.com/repo.git",
            "https://github.com/owner",
            "https://github.com/owner/repo/blob/main/skills/x/SKILL.md",
            "https://gitlab.com/group/repo/-/blob/main/x.md",
            "owner/repo#-b",
            "owner/repo#a..b",
            "owner/repo#",
            "https://github.com/owner/repo/tree/main/../../etc",
            "C:\\repo",
            // Nothing that ssh or a shell could read as more than a name.
            "git@-oProxyCommand=x:repo",
            "-oProxyCommand=x@host:repo",
            "ssh://-oProxyCommand=x/repo.git",
            "ssh://git@host;id/repo.git",
            "x`id`@host:repo",
            "git@ho$t:repo",
            "ssh://git@host:port/repo.git",
            "https://-host/owner/repo",
            "https://ho$t/owner/repo",
            // Encoded parts that are not a plain folder name.
            "https://github.com/o/r/tree/main/%2e%2e/x",
            "https://github.com/o/r/tree/main/a%00b",
            "https://github.com/o/r/tree/main/bad%zz",
            "https://github.com/o/r/tree/main/cut%2",
            "https://github.com/o/r/tree/-b",
        ] {
            assert!(parse(typed).is_err(), "{typed:?} was accepted");
        }
    }

    fn session(url: &str, subpath: Option<&str>) -> Session {
        Session {
            root: None,
            source: url.into(),
            url: url.into(),
            rev: None,
            subpath: subpath.map(str::to_string),
            commit: "c1".into(),
            links: Vec::new(),
        }
    }

    fn names(found: &[(String, PathBuf)]) -> Vec<&str> {
        found.iter().map(|(name, _)| name.as_str()).collect()
    }

    #[test]
    fn skills_are_looked_for_in_the_usual_places_first() {
        let tmp = Tmp::new("rp-find");
        let repo = tmp.0.join("repo");
        put(&repo.join("skills/b/SKILL.md"), SKILL);
        put(&repo.join("skills/a/SKILL.md"), SKILL);
        put(&repo.join("skills/not-one/readme.md"), "x");
        put(&repo.join(".claude/skills/c/SKILL.md"), SKILL);
        // Not in a usual place: skipped, because the usual places had some.
        put(&repo.join("examples/deep/d/SKILL.md"), SKILL);
        put(&repo.join(".automations/e/SKILL.md"), SKILL);
        let s = session("https://example.com/o/repo", None);
        assert_eq!(names(&find_skills(&repo, &s).unwrap()), ["a", "b", "c"]);

        // A folder link narrows it down, here to one skill.
        let s = session("https://example.com/o/repo", Some("examples/deep/d"));
        assert_eq!(names(&find_skills(&repo, &s).unwrap()), ["d"]);
        let s = session("https://example.com/o/repo", Some("nope"));
        assert!(find_skills(&repo, &s).is_err());

        // Nothing in the usual places: search, but not in hidden folders,
        // not in node_modules and not below a skill.
        let repo = tmp.0.join("repo2");
        put(&repo.join("packages/x/one/SKILL.md"), SKILL);
        put(&repo.join("packages/x/one/nested/SKILL.md"), SKILL);
        put(&repo.join("two/SKILL.md"), SKILL);
        put(&repo.join(".hidden/three/SKILL.md"), SKILL);
        put(&repo.join("node_modules/four/SKILL.md"), SKILL);
        put(&repo.join("a/b/c/d/five/SKILL.md"), SKILL);
        let s = session("https://example.com/o/repo2", None);
        assert_eq!(names(&find_skills(&repo, &s).unwrap()), ["one", "two"]);

        // The repository itself is the skill: named after the repository.
        let repo = tmp.0.join("repo3");
        put(&repo.join("SKILL.md"), SKILL);
        let s = session("git@example.com:o/my-skill.git", None);
        assert_eq!(names(&find_skills(&repo, &s).unwrap()), ["my-skill"]);
    }

    #[test]
    fn a_skill_is_described_with_its_scripts_links_and_limits() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = Tmp::new("rp-describe");
        let l = tmp.global();
        let repo = tmp.0.join("repo");
        let dir = repo.join("skills/a");
        put(&dir.join("SKILL.md"), SKILL);
        put(&dir.join("notes.md"), "notes");
        put(&dir.join("scripts/setup"), "#!/bin/sh");
        put(&dir.join("tool.py"), "print()");
        put(&dir.join("run"), "#!/bin/sh");
        std::fs::set_permissions(dir.join("run"), std::fs::Permissions::from_mode(0o755)).unwrap();
        put(&dir.join("alias.md"), "SKILL.md");
        // A plain file whose name looks like the way a link is listed.
        put(&dir.join("note -> SKILL.md"), "");
        // A real link is not expected in a fetched copy. It is still one.
        link(Path::new("/etc/hosts"), &dir.join("real"));
        let s: HashSet<String> = ["skills/a/alias.md".to_string()].into();

        let info = describe(&l, &s, &repo, "a".into(), &dir);
        assert_eq!(info.description, "Does a thing");
        assert!(info.blocked.is_none() && info.installed.is_none());
        let flags: Vec<(&str, bool, bool)> = info
            .files
            .iter()
            .map(|f| (f.path.as_str(), f.script, f.link))
            .collect();
        assert_eq!(
            flags,
            [
                ("SKILL.md", false, false),
                ("alias.md", false, true),
                ("note -> SKILL.md", false, false),
                ("notes.md", false, false),
                ("real", false, true),
                ("run", true, false),
                ("scripts/setup", true, false),
                ("tool.py", true, false),
            ]
        );

        let bad = describe(&l, &s, &repo, "has space".into(), &dir);
        assert!(bad.blocked.unwrap().contains("folder name"));
        // Sparse: the size counts, the disk is not filled.
        let big = std::fs::File::create(dir.join("big.bin")).unwrap();
        big.set_len(MAX_BYTES + 1).unwrap();
        let info = describe(&l, &s, &repo, "a".into(), &dir);
        assert!(info.blocked.unwrap().contains("20 MB"));
        std::fs::remove_file(dir.join("big.bin")).unwrap();
        for i in 0..=MAX_FILES {
            put(&dir.join(format!("many/{i}.txt")), "");
        }
        let info = describe(&l, &s, &repo, "a".into(), &dir);
        assert!(info.blocked.as_ref().unwrap().contains("2,000 files"));
        // What cannot be installed is not sent file by file.
        let sent = info.for_the_tab();
        assert!(sent.files.is_empty() && sent.more == 0);
    }

    #[test]
    fn a_long_file_list_is_cut_for_the_tab() {
        let tmp = Tmp::new("rp-cut");
        let dir = tmp.0.join("repo/skills/a");
        put(&dir.join("SKILL.md"), SKILL);
        for i in 0..SHOWN_FILES + 4 {
            put(&dir.join(format!("f/{i}.txt")), "");
        }
        let info = describe(
            &tmp.global(),
            &HashSet::new(),
            &tmp.0.join("repo"),
            "a".into(),
            &dir,
        );
        assert_eq!(info.files.len(), SHOWN_FILES + 5);
        let sent = info.for_the_tab();
        assert_eq!((sent.files.len(), sent.more), (SHOWN_FILES, 5));
    }

    #[test]
    fn the_size_on_disk_is_measured_without_following_links() {
        let tmp = Tmp::new("rp-size");
        let dir = tmp.0.join("d");
        put(&dir.join("a/b/one"), "12345");
        put(&dir.join("two"), "12345");
        link(Path::new("/usr"), &dir.join("away"));
        assert!(larger_than(&dir, 9));
        assert!(!larger_than(&dir, 4096));
        assert!(!larger_than(&tmp.0.join("nope"), 0));
    }

    /// A fetched copy as `fetch` leaves it, made without git.
    fn fetched(l: &Layout, id: &str, skills: &[&str]) {
        let dir = work_dir(l).join(id);
        for name in skills {
            put(&dir.join(format!("repo/skills/{name}/SKILL.md")), SKILL);
            put(
                &dir.join(format!("repo/skills/{name}/.DS_Store/hidden.sh")),
                "x",
            );
        }
        let json = serde_json::to_vec(&session("o/repo", None)).unwrap();
        std::fs::write(dir.join("session.json"), json).unwrap();
    }

    #[test]
    fn claude_codes_folder_may_be_a_link_to_the_shared_one() {
        let _turn = serial();
        let tmp = Tmp::new("rp-linked");
        let home = tmp.home();
        let l = tmp.global();
        let trash = FakeTrash::new(tmp.0.join("trash"));
        let env = Env {
            trash: &|p| trash.take(p),
            copy_moves: false,
        };
        std::fs::create_dir_all(home.join(".agents/skills")).unwrap();
        link(Path::new("../.agents/skills"), &home.join(".claude/skills"));

        fetched(&l, "a1", &["one", "two"]);
        let picks = ["one".to_string(), "two".to_string()];
        let said = install(&l, "a1", &picks, false, &env).unwrap();
        // No link is needed, and its absence is not a problem to report.
        assert_eq!(said, "Installed one, two.");
        let at = home.join(".agents/skills/one");
        assert!(at.join("SKILL.md").is_file());
        assert!(std::fs::symlink_metadata(&at).unwrap().is_dir());
        // What the list left out was not copied.
        assert!(!at.join(".DS_Store").exists());
        assert_eq!(origins(&l).len(), 2);
        assert_eq!(origins(&l)[0].source, "o/repo");
        assert!(!work_dir(&l).join("a1").exists());

        // Replacing sends the one folder to the Trash once, not twice.
        fetched(&l, "a2", &["one"]);
        install(&l, "a2", &picks[..1], true, &env).unwrap();
        assert_eq!(trash.names(), ["one"]);
        assert!(at.join("SKILL.md").is_file());
    }

    #[test]
    fn a_link_to_nothing_is_named_as_what_it_is() {
        let _turn = serial();
        let tmp = Tmp::new("rp-dead");
        let home = tmp.home();
        let l = tmp.global();
        let env = Env {
            trash: &|_| panic!("nothing goes to the Trash"),
            copy_moves: false,
        };
        link(Path::new("nowhere"), &home.join(".claude/skills/one"));
        fetched(&l, "b1", &["one"]);
        for replace in [false, true] {
            let err = install(&l, "b1", &["one".to_string()], replace, &env).unwrap_err();
            assert!(err.contains("only a link"), "{err}");
        }
        // The list is still there for another try, and closing it removes it.
        assert!(work_dir(&l).join("b1").exists());
        discard(&l, "../b1");
        assert!(work_dir(&l).join("b1").exists());
        discard(&l, "b1");
        assert!(!work_dir(&l).join("b1").exists());
    }

    #[test]
    fn a_copy_that_is_not_what_was_shown_is_not_put_in_place() {
        let tmp = Tmp::new("rp-exact");
        let from = tmp.0.join("from");
        put(&from.join("SKILL.md"), SKILL);
        put(&from.join("extra.sh"), "x");
        let to = tmp.0.join("skills/one");
        let shown = vec![("SKILL.md".to_string(), SKILL.len() as u64)];
        let err = put_copy(&from, &to, &|_| false, &shown, None).unwrap_err();
        assert!(err.contains("did not come out"), "{err}");
        assert!(!to.exists() && !tmp.0.join("skills/.one.pd-part").exists());
        put_copy(&from, &to, &|rel| rel == "extra.sh", &shown, None).unwrap();
        assert!(to.join("SKILL.md").is_file() && !to.join("extra.sh").exists());
    }

    #[test]
    fn a_stop_that_comes_before_git_starts_still_stops() {
        let _turn = serial();
        let tmp = Tmp::new("rp-stop");
        let l = tmp.global();
        let from = spec("https://example.invalid/o/r", None, None);
        let git = PathBuf::from("/nonexistent/git");
        let said = fetch_steps(&l, &from, "o/r", false, &git, &|| true);
        assert_eq!(said.err().as_deref(), Some(STOPPED));
        let left = std::fs::read_dir(work_dir(&l)).map_or(0, |d| d.count());
        assert_eq!(left, 0, "a stopped fetch left its folder");
        // With nothing running, a stop returns at once and harms nothing.
        stop_fetch();
        assert!(!FETCHING.load(Ordering::Acquire));
    }

    #[test]
    fn origins_are_kept_per_scope_and_forgotten_with_the_skill() {
        let tmp = Tmp::new("rp-origins");
        let home = tmp.home();
        let l = tmp.global();
        assert!(origins(&l).is_empty());
        put(&home.join(".agents/skills/a/SKILL.md"), SKILL);
        put(&home.join(".claude/skills/b/SKILL.md"), SKILL);
        let mut s = session("https://example.com/o/repo", None);
        s.rev = Some("main".into());
        s.source = "https://example.com/o/repo/tree/main/skills".into();
        record(&l, &s, &["a", "b"]).unwrap();
        let all = origins(&l);
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].source, "https://example.com/o/repo/tree/main/skills");
        assert!(all.iter().all(|o| o.root.is_none() && o.commit == "c1"));

        // A project keeps its own lines, next to the user's.
        let p = tmp.project();
        put(&tmp.0.join("proj/.agents/skills/a/SKILL.md"), SKILL);
        let mut ps = session("https://example.com/o/other", None);
        ps.commit = "c2".into();
        record(&p, &ps, &["a"]).unwrap();
        assert_eq!(origins(&p).len(), 3);

        // `b` is deleted and `a` installed again: one line for `a`, the new
        // one, and none for `b`.
        std::fs::remove_dir_all(home.join(".claude/skills/b")).unwrap();
        s.commit = "c3".into();
        record(&l, &s, &["a"]).unwrap();
        let all = origins(&l);
        let mine: Vec<&Origin> = all.iter().filter(|o| o.root.is_none()).collect();
        assert_eq!(mine.len(), 1);
        assert_eq!(
            (mine[0].name.as_str(), mine[0].commit.as_str()),
            ("a", "c3")
        );
        assert_eq!(all.len(), 2);
        // The project folder is removed: its line goes at the next write.
        std::fs::remove_dir_all(tmp.0.join("proj")).unwrap();
        record(&l, &s, &["a"]).unwrap();
        assert_eq!(origins(&l).len(), 1);

        // The table names the repository.
        let scan = super::super::scan(&l, None, &|_| false);
        let source = find(&scan.skills, "a").source.as_ref().unwrap();
        assert_eq!(
            (source.kind, source.label.as_str()),
            ("repo", "https://example.com/o/repo/tree/main/skills")
        );

        // A file that is not ours reads as empty and is set aside, not
        // overwritten.
        put(&origins_file(&l), "{ not json");
        assert!(origins(&l).is_empty());
        record(&l, &s, &["a"]).unwrap();
        assert_eq!(origins(&l).len(), 1);
        let aside = l.playdown.join("skills.json.unreadable");
        assert_eq!(std::fs::read_to_string(aside).unwrap(), "{ not json");
    }

    /// Runs git in a repository made for the test, with settings of its own.
    fn git(dir: &Path, args: &[&str]) {
        let mut cmd = Command::new(proc::find_tool("git").unwrap());
        cmd.arg("-C")
            .arg(dir)
            .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
            .args([
                "-c",
                "commit.gpgsign=false",
                "-c",
                "core.hooksPath=/dev/null",
            ])
            .args(args)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1");
        let out = proc::run(&mut cmd, Duration::from_secs(30)).unwrap();
        assert!(out.status.success(), "{}", proc::failure_text(&out));
    }

    #[test]
    fn fetch_list_install_and_update_from_a_repository() {
        use std::os::unix::fs::PermissionsExt;
        if proc::find_tool("git").is_none() {
            return;
        }
        let _turn = serial();
        // A stop asked for earlier, with nothing running, does not reach
        // the next fetch.
        stop_fetch();
        let tmp = Tmp::new("rp-e2e");
        let home = tmp.home();
        let l = tmp.global();
        let trash = FakeTrash::new(tmp.0.join("trash"));
        let env = Env {
            trash: &|p| trash.take(p),
            copy_moves: false,
        };
        let origin = tmp.0.join("origin");
        put(&origin.join("skills/alpha/SKILL.md"), SKILL);
        put(&origin.join("skills/alpha/scripts/run.sh"), "echo hi\n");
        let script = origin.join("skills/alpha/scripts/run.sh");
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        link(Path::new("/etc/hosts"), &origin.join("skills/alpha/hosts"));
        // A name that looks like a listed link, and a folder the list
        // leaves out.
        put(&origin.join("skills/alpha/SKILL.md -> x"), "");
        put(&origin.join("skills/alpha/.DS_Store/hidden.sh"), "echo\n");
        put(&origin.join("skills/beta/SKILL.md"), SKILL);
        git(&origin, &["init", "-q"]);
        git(&origin, &["add", "-A"]);
        git(&origin, &["commit", "-q", "-m", "one"]);
        let from = spec(&format!("file://{}", origin.display()), None, None);

        // Without the test switch, a local repository is refused by git.
        assert!(fetch_spec(&l, &from, "typed", false).is_err());
        assert!(!work_dir(&l).exists() || std::fs::read_dir(work_dir(&l)).unwrap().count() == 0);

        let list = fetch_spec(&l, &from, "typed", true).unwrap();
        assert_eq!(list.commit.len(), 40);
        let found: Vec<&str> = list.skills.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(found, ["alpha", "beta"]);
        let alpha = &list.skills[0];
        assert!(alpha.installed.is_none() && alpha.blocked.is_none());
        let hosts = alpha.files.iter().find(|f| f.path == "hosts").unwrap();
        assert!(hosts.link && !hosts.script);
        assert!(alpha
            .files
            .iter()
            .any(|f| f.path == "scripts/run.sh" && f.script));
        // No git data is kept, and the link is a small text file here.
        let copy = PathBuf::from(&alpha.dir);
        assert!(!work_dir(&l).join(&list.session).join("repo/.git").exists());
        assert!(std::fs::symlink_metadata(copy.join("hosts"))
            .unwrap()
            .is_file());

        // A wrong or foreign session id does nothing.
        assert!(install(&l, "../x", &["alpha".into()], false, &env).is_err());
        assert!(install(&l, "abc", &["alpha".into()], false, &env).is_err());
        assert!(install(
            &tmp.project(),
            &list.session,
            &["alpha".into()],
            false,
            &env
        )
        .is_err());
        assert!(install(&l, &list.session, &["nope".into()], false, &env).is_err());

        let said = install(&l, &list.session, &["alpha".into()], false, &env).unwrap();
        assert_eq!(said, "Installed alpha.");
        let at = home.join(".agents/skills/alpha");
        assert!(at.join("SKILL.md").is_file() && !at.join("hosts").exists());
        assert!(at.join("SKILL.md -> x").is_file() && !at.join(".DS_Store").exists());
        let mode = std::fs::metadata(at.join("scripts/run.sh"))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o111, 0o111);
        assert_eq!(
            std::fs::read_link(home.join(".claude/skills/alpha")).unwrap(),
            Path::new("../../.agents/skills/alpha")
        );
        assert!(!home.join(".agents/skills/beta").exists());
        assert!(
            !work_dir(&l).join(&list.session).exists(),
            "the fetched copy was left behind"
        );
        assert_eq!(origins(&l)[0].commit, list.commit);
        assert_eq!(origins(&l)[0].source, "typed");
        let scan = super::super::scan(&l, None, &|_| false);
        assert_eq!(states(find(&scan.skills, "alpha")), ["on"; 5]);

        // The repository moves on: the next fetch says what would change.
        put(
            &origin.join("skills/alpha/SKILL.md"),
            "---\nname: x\n---\nNew\n",
        );
        put(&origin.join("skills/alpha/extra.md"), "more");
        std::fs::remove_file(&script).unwrap();
        git(&origin, &["add", "-A"]);
        git(&origin, &["commit", "-q", "-m", "two"]);
        let list2 = fetch_spec(&l, &from, "typed", true).unwrap();
        assert_ne!(list2.commit, list.commit);
        let changes = list2.skills[0].installed.as_ref().unwrap();
        assert_eq!(changes.changed, ["SKILL.md"]);
        assert_eq!(changes.added, ["extra.md"]);
        assert_eq!(changes.removed, ["scripts/run.sh"]);
        assert!(list2.skills[1].installed.is_none());

        // Not without Replace. With it, the old folder goes to the Trash
        // and the link for Claude Code still leads to the new one.
        let picks = ["alpha".to_string(), "beta".to_string()];
        let err = install(&l, &list2.session, &picks, false, &env).unwrap_err();
        assert!(err.contains("already installed"), "{err}");
        assert!(trash.sent.borrow().is_empty());
        let said = install(&l, &list2.session, &picks, true, &env).unwrap();
        assert_eq!(said, "Installed alpha, beta.");
        assert_eq!(trash.names(), ["alpha"]);
        assert!(at.join("extra.md").is_file() && !at.join("scripts").exists());
        assert!(home.join(".claude/skills/alpha/extra.md").is_file());
        assert!(home.join(".claude/skills/beta/SKILL.md").is_file());
        let all = origins(&l);
        assert_eq!(all.len(), 2);
        assert!(all.iter().all(|o| o.commit == list2.commit));
        assert!(!work_dir(&l).join(&list2.session).exists());
    }
}
