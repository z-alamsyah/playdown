//! Skills from a git repository: fetch a copy, show what is in it, and put
//! the chosen skills in place.
//!
//! `git` is the only program that this starts, and its only use of the network:
//! once for each time the person asks, for the address they gave. It ends with the
//! engine. The copy goes when it is installed or not wanted, after half an hour,
//! and when the engine starts or ends.
//!
//! A skill is instructions and scripts that an agent follows with the user's
//! permissions. Nothing here judges them: clients show the files so the person
//! can read them first.

use super::ops::{self, Env};
use super::skill_ops::valid_new_name;
use super::skills;
use super::{show, tilde, Layout};
use crate::chat::skills::entries;
use crate::desk::off_the_loop;
use crate::env::{self, Vars};
use crate::files::git;
use crate::tool::{self, Job, Turn, STOPPED};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::path::{Component, Path, PathBuf};
use std::pin::pin;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::process::Command;

pub(super) const BUSY: &str = "Another fetch or install is still running.";
/// What git gets of the environment of a terminal, besides PATH: the way to the
/// network and to the person's keys.
const PASSED_ON: [&str; 13] = [
    "SSH_AUTH_SOCK",
    "GIT_SSH",
    "GIT_SSH_COMMAND",
    "GIT_SSL_CAINFO",
    "SSL_CERT_FILE",
    "HTTPS_PROXY",
    "https_proxy",
    "HTTP_PROXY",
    "http_proxy",
    "ALL_PROXY",
    "all_proxy",
    "NO_PROXY",
    "no_proxy",
];
/// The most that git says: a line for each file.
const MOST_TEXT: usize = 16 << 20;
/// How long a copy waits for someone to choose from it.
const KEPT: Duration = Duration::from_secs(30 * 60);
const CLONE_TIMEOUT: Duration = Duration::from_secs(120);
const GIT_TIMEOUT: Duration = Duration::from_secs(20);
/// More than this on disk and the fetch is stopped. A repository can unpack
/// to far more than it downloads.
const MAX_CLONE: u64 = 1024 * 1024 * 1024;
const MAX_FOUND: usize = 200;
const MAX_FILES: usize = 2000;
const MAX_BYTES: u64 = 20 * 1024 * 1024;
/// Files of one skill that are sent; the rest is only counted.
const SHOWN_FILES: usize = 300;
/// How deep to look for SKILL.md when none is in a usual place.
const SEARCH_DEPTH: u32 = 4;
const SCRIPT_ENDINGS: [&str; 8] = [".sh", ".py", ".js", ".ts", ".rb", ".pl", ".ps1", ".bat"];
const STALE: &str = "That list is not there any more. Fetch again.";

// ---- the address -----------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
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

/// What a fetch leaves besides the copy, for the install.
pub(super) struct Session {
    pub id: String,
    /// The project the list was made for; None = the user's own folders.
    root: Option<String>,
    /// The address as it was typed.
    source: String,
    url: String,
    rev: Option<String>,
    subpath: Option<String>,
    commit: String,
    /// Files that are links in the repository. They are shown and not copied.
    links: HashSet<String>,
}

fn work_dir(l: &Layout) -> PathBuf {
    l.playdown.join("tmp/agentcfg")
}

/// Remove every fetched copy.
pub(super) fn clear(l: &Layout) {
    let _ = std::fs::remove_dir_all(work_dir(l));
}

sent! {
pub(super) struct Listing {
    session: String,
    url: String,
    commit: String,
    skills: Vec<RepoSkill>,
}
}

sent! {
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
}

sent! {
struct RepoFile {
    path: String,
    size: u64,
    /// Something an agent may run.
    script: bool,
    /// A link in the repository: not copied.
    link: bool,
}
}

sent! {
struct Changes {
    /// The installed folder.
    dir: String,
    changed: Vec<String>,
    added: Vec<String>,
    removed: Vec<String>,
}
}

/// Fetching and installing take turns, whoever asks: a copy is never removed under
/// an install that reads from it. There is one copy at a time.
#[derive(Default)]
pub(super) struct Repo {
    pub job: Job,
    fetched: Mutex<Option<Arc<Session>>>,
}

impl Repo {
    pub async fn fetch(
        self: &Arc<Self>,
        l: Arc<Layout>,
        source: &str,
        vars: Option<Vars>,
    ) -> Result<Listing, String> {
        let spec = parse(source)?;
        let git = git::program().ok_or("git was not found on this computer.")?;
        let git = Git { git, vars };
        let list = self
            .fetch_from(&l, &git, spec, source.trim(), false)
            .await?;
        let (repo, id) = (Arc::downgrade(self), list.session.clone());
        tokio::spawn(async move {
            tokio::time::sleep(KEPT).await;
            if let Some(repo) = repo.upgrade() {
                repo.discard(&l, &id).await;
            }
        });
        Ok(list)
    }

    /// `allow_file`: tests fetch from a repository in a temporary folder.
    async fn fetch_from(
        &self,
        l: &Arc<Layout>,
        git: &Git,
        spec: Spec,
        source: &str,
        allow_file: bool,
    ) -> Result<Listing, String> {
        let turn = self.job.begin().map_err(|_| BUSY)?;
        *self.fetched.lock().unwrap() = None;
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let id = format!("{nanos:x}-{:x}", std::process::id());
        let dir = work_dir(l).join(&id);
        let (at, to) = (l.clone(), dir.clone());
        off_the_loop(move || {
            clear(&at);
            ops::private_dir(&to)
        })
        .await??;
        let session = Session {
            id,
            root: l.root.as_deref().map(show),
            source: source.into(),
            url: spec.url,
            rev: spec.rev,
            subpath: spec.subpath,
            commit: String::new(),
            links: HashSet::new(),
        };
        let made = self.copy(&turn, l, git, session, &dir, allow_file).await;
        match made {
            Ok((session, list)) => {
                *self.fetched.lock().unwrap() = Some(session);
                Ok(list)
            }
            Err(why) => {
                let _ = off_the_loop(move || std::fs::remove_dir_all(dir)).await;
                Err(why)
            }
        }
    }

    async fn copy(
        &self,
        turn: &Turn<'_>,
        l: &Arc<Layout>,
        git: &Git,
        mut session: Session,
        dir: &Path,
        allow_file: bool,
    ) -> Result<(Arc<Session>, Listing), String> {
        let repo = dir.join("repo");
        self.clone(turn, git, &session, &repo, allow_file).await?;
        let commit = git.says(turn, &repo, &["rev-parse", "HEAD"]).await?;
        session.commit = String::from_utf8_lossy(&commit).trim().into();
        // Mode 120000 is a link. With `core.symlinks=false` git wrote those
        // as small text files, so the mode is the only place that says so.
        let files = git.says(turn, &repo, &["ls-files", "-s", "-z"]).await?;
        session.links = String::from_utf8_lossy(&files)
            .split('\0')
            .filter_map(|line| line.split_once('\t'))
            .filter(|(mode, _)| mode.starts_with("120000"))
            .map(|(_, path)| path.to_string())
            .collect();
        drop(files);
        let l = l.clone();
        let made = off_the_loop(move || {
            let _ = std::fs::remove_dir_all(repo.join(".git"));
            let skills: Vec<RepoSkill> = find_skills(&repo, &session)?
                .into_iter()
                .map(|(name, at)| describe(&l, &session.links, &repo, name, &at).for_clients())
                .collect();
            if skills.is_empty() {
                return Err("No skill was found there: no folder with a SKILL.md.".to_string());
            }
            let list = Listing {
                session: session.id.clone(),
                url: session.url.clone(),
                commit: session.commit.clone(),
                skills,
            };
            Ok((Arc::new(session), list))
        });
        let made = made.await??;
        match turn.is_stopped() {
            true => Err(STOPPED.into()),
            false => Ok(made),
        }
    }

    /// A shallow copy of one branch. Only https and ssh are let through; hooks
    /// are off; links are written as plain files, so nothing in the copy can
    /// point outside it; large-file downloads and submodules are not fetched.
    async fn clone(
        &self,
        turn: &Turn<'_>,
        git: &Git,
        from: &Session,
        to: &Path,
        allow_file: bool,
    ) -> Result<(), String> {
        let mut command = git.command();
        for setting in [
            "protocol.allow=never",
            "protocol.https.allow=always",
            "protocol.ssh.allow=always",
            "core.hooksPath=/dev/null",
            "core.symlinks=false",
        ] {
            command.args(["-c", setting]);
        }
        // Said outright: a setting of the user's for one protocol would win over
        // the general "never" above.
        let file = if allow_file { "always" } else { "never" };
        command.args(["-c", &format!("protocol.file.allow={file}")]);
        command.args(["-c", "protocol.ext.allow=never"]);
        command.args(["clone", "--depth", "1", "--single-branch", "--no-tags"]);
        if let Some(rev) = &from.rev {
            command.arg("--branch").arg(rev);
        }
        command.arg("--").arg(&from.url).arg(to);
        let mut over = false;
        let out = {
            let mut runs = pin!(turn.run_shell(&mut command, CLONE_TIMEOUT, MOST_TEXT));
            loop {
                tokio::select! {
                    out = &mut runs => break out,
                    // While git writes, the size of what it wrote is watched.
                    _ = tokio::time::sleep(Duration::from_secs(1)) => {
                        let to = to.to_path_buf();
                        over = over || off_the_loop(move || larger_than(&to, MAX_CLONE)).await?;
                        if over {
                            self.job.stop();
                        }
                    }
                }
            }
        };
        let out = out.map_err(|why| match why {
            _ if over => {
                "The repository takes more than 1 GB on disk, so the fetch was stopped.".into()
            }
            why if why == tool::too_long(CLONE_TIMEOUT) => {
                "git took more than two minutes and was stopped.".into()
            }
            why => why,
        })?;
        match out.ok {
            true => Ok(()),
            false => Err(out.end_of_why(3)),
        }
    }

    pub fn session(&self, id: &str) -> Result<Arc<Session>, String> {
        let fetched = self.fetched.lock().unwrap().clone();
        fetched.filter(|s| s.id == id).ok_or(STALE.into())
    }

    /// Remove a fetched copy that nobody wants anymore. One that is being installed
    /// goes by itself.
    pub async fn discard(&self, l: &Arc<Layout>, id: &str) {
        let Ok(_turn) = self.job.begin() else {
            return;
        };
        if self.session(id).is_ok() {
            self.forget(id);
            let l = l.clone();
            let _ = off_the_loop(move || clear(&l)).await;
        }
    }

    /// Its copy is gone.
    pub fn forget(&self, id: &str) {
        self.fetched.lock().unwrap().take_if(|s| s.id == id);
    }
}

struct Git {
    git: PathBuf,
    vars: Option<Vars>,
}

impl Git {
    /// It runs without a terminal, in which it or ssh could ask something.
    fn command(&self) -> Command {
        let mut command = git::command(&self.git);
        command.env("GIT_LFS_SKIP_SMUDGE", "1");
        let vars = self.vars.as_ref();
        if let Some(path) = env::path_with(self.git.parent(), vars) {
            command.env("PATH", path);
        }
        for name in PASSED_ON {
            if let Some(value) = vars.and_then(|vars| env::get(vars, name)) {
                command.env(name, value);
            }
        }
        command
    }

    /// A short git command in the fetched copy.
    async fn says(&self, turn: &Turn<'_>, repo: &Path, what: &[&str]) -> Result<Vec<u8>, String> {
        let mut command = self.command();
        command.arg("-C").arg(repo).args(what);
        let out = turn.run_shell(&mut command, GIT_TIMEOUT, MOST_TEXT).await?;
        match out.ok && !out.cut {
            true => Ok(out.out),
            false if out.cut => Err("The repository has too many files.".into()),
            false => Err(out.end_of_why(3)),
        }
    }
}

/// Whether the files under `dir` add up to more than `cap` bytes. Stops
/// counting as soon as they do.
fn larger_than(dir: &Path, cap: u64) -> bool {
    let mut total = 0u64;
    let mut todo = vec![dir.to_path_buf()];
    while let Some(dir) = todo.pop() {
        for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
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
        let inside = entries(&base.join(place));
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
    for sub in entries(dir) {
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
    /// As it is sent: a long file list is cut, and a skill that cannot be
    /// installed is not listed file by file.
    fn for_clients(mut self) -> Self {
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
    use std::os::unix::fs::PermissionsExt;
    let mode = |m: std::fs::Metadata| m.permissions().mode();
    std::fs::metadata(file).is_ok_and(|m| mode(m) & 0o111 != 0)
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
                let same =
                    *size == f.size && skills::same_bytes(&old.join(&f.path), &new.join(&f.path));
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
    meta: &Session,
    picks: &[String],
    replace: bool,
    env: &Env,
) -> Result<String, String> {
    if meta.root != l.root.as_deref().map(show) {
        return Err("That list was fetched for another folder. Fetch again.".into());
    }
    if picks.is_empty() {
        return Err("Nothing was chosen.".into());
    }
    let repo = work_dir(l).join(&meta.id).join("repo");
    let found = find_skills(&repo, meta)?;
    let mut done: Vec<&str> = Vec::new();
    // What went half right: the skill is in place, something around it is not.
    let mut notes: Vec<String> = Vec::new();
    let mut failed = None;
    for pick in picks {
        match install_one(l, &meta.links, &repo, &found, pick, replace, env) {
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
    let recorded = record(l, meta, &done);
    match failed {
        Some(e) if done.is_empty() => Err(e),
        Some(e) => Err(format!("{e} Installed before that: {}.", done.join(", "))),
        None => {
            recorded?;
            clear(l);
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

/// One line of `skills.json` in the engine's folder: a skill installed from here
/// and the repository it came from. Kept by scope and name, not by path, so it
/// survives the moves between the shared folder and Claude Code's.
#[derive(Clone)]
pub(super) struct Origin {
    pub root: Option<String>,
    pub name: String,
    /// The address as it was typed: what a fetch takes again, with the branch
    /// and the folder it named.
    pub source: String,
    /// All that is known, as it is in the file.
    all: Value,
}

impl Origin {
    fn of(all: Value) -> Option<Origin> {
        let text = |key: &str| Some(all[key].as_str()?.to_string());
        Some(Origin {
            root: text("root"),
            name: text("name")?,
            source: text("source")?,
            all,
        })
    }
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
    let said: Value = serde_json::from_slice(&bytes).map_err(|_| ())?;
    let all = said["skills"].as_array().filter(|_| said["version"] == 1);
    let all = all.ok_or(())?.iter().cloned();
    all.map(|one| Origin::of(one).ok_or(())).collect()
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
    all.extend(names.iter().filter_map(|name| {
        Origin::of(json!({
            "root": root,
            "name": name,
            "source": s.source,
            "url": s.url,
            "rev": s.rev,
            "commit": s.commit,
            "installed_at": now,
        }))
    }));
    // Forget skills that are gone, and projects that are gone.
    let dirs = skills::dirs(l);
    all.retain(|o| match &o.root {
        r if *r == root => !skills::copies(&dirs, &o.name).is_empty(),
        Some(r) => Path::new(r).is_dir(),
        None => true,
    });
    let all: Vec<Value> = all.into_iter().map(|one| one.all).collect();
    let json = json!({ "version": 1, "skills": all }).to_string();
    std::fs::create_dir_all(&l.playdown).map_err(|e| e.to_string())?;
    // Written whole or not at all.
    let part = file.with_extension("json.part");
    std::fs::write(&part, json).map_err(|e| e.to_string())?;
    std::fs::rename(&part, &file).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::super::ops::testutil::FakeTrash;
    use super::super::testutil::*;
    use super::*;

    const SKILL: &str = "---\nname: x\ndescription: Does a thing\n---\nBody\n";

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
            id: "a1".into(),
            root: None,
            source: url.into(),
            url: url.into(),
            rev: None,
            subpath: subpath.map(str::to_string),
            commit: "c1".into(),
            links: HashSet::new(),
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
        let sent = info.for_clients();
        assert!(sent.files.is_empty() && sent.more == 0);
    }

    #[test]
    fn a_long_file_list_is_cut() {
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
        let sent = info.for_clients();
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
    fn fetched(l: &Layout, skills: &[&str]) -> Session {
        let s = session("o/repo", None);
        let dir = work_dir(l).join(&s.id).join("repo/skills");
        for name in skills {
            put(&dir.join(name).join("SKILL.md"), SKILL);
            put(&dir.join(name).join(".DS_Store/hidden.sh"), "x");
        }
        s
    }

    #[test]
    fn claude_codes_folder_may_be_a_link_to_the_shared_one() {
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

        let s = fetched(&l, &["one", "two"]);
        let picks = ["one".to_string(), "two".to_string()];
        let said = install(&l, &s, &picks, false, &env).unwrap();
        // No link is needed, and its absence is not a problem to report.
        assert_eq!(said, "Installed one, two.");
        let at = home.join(".agents/skills/one");
        assert!(at.join("SKILL.md").is_file());
        assert!(std::fs::symlink_metadata(&at).unwrap().is_dir());
        // What the list left out was not copied.
        assert!(!at.join(".DS_Store").exists());
        assert_eq!(origins(&l).len(), 2);
        assert_eq!(origins(&l)[0].source, "o/repo");
        assert!(!work_dir(&l).exists());

        // Replacing sends the one folder to the Trash once, not twice.
        let s = fetched(&l, &["one"]);
        install(&l, &s, &picks[..1], true, &env).unwrap();
        assert_eq!(trash.names(), ["one"]);
        assert!(at.join("SKILL.md").is_file());
    }

    #[test]
    fn a_link_to_nothing_is_named_as_what_it_is() {
        let tmp = Tmp::new("rp-dead");
        let home = tmp.home();
        let l = tmp.global();
        let env = Env {
            trash: &|_| panic!("nothing goes to the Trash"),
            copy_moves: false,
        };
        link(Path::new("nowhere"), &home.join(".claude/skills/one"));
        let s = fetched(&l, &["one"]);
        for replace in [false, true] {
            let err = install(&l, &s, &["one".to_string()], replace, &env).unwrap_err();
            assert!(err.contains("only a link"), "{err}");
        }
        // The copy is still there for another try.
        assert!(work_dir(&l).join(&s.id).exists());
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

    #[tokio::test]
    async fn a_fetch_is_stopped_with_all_that_it_started() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = Tmp::new("rp-stop");
        let l = Arc::new(tmp.global());
        let (slow, pid) = (tmp.0.join("git"), tmp.0.join("pid"));
        let said = format!(
            "#!/bin/sh\nsleep 60 & echo $! > '{}'; wait\n",
            pid.display()
        );
        put(&slow, &said);
        std::fs::set_permissions(&slow, std::fs::Permissions::from_mode(0o755)).unwrap();
        let git = Git {
            git: slow,
            vars: None,
        };
        let repo = Repo::default();
        let from = spec("https://example.invalid/o/r", None, None);
        let stop = async {
            while !std::fs::read_to_string(&pid).is_ok_and(|pid| pid.ends_with('\n')) {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
            // Only one at a time.
            let second = repo.fetch_from(&l, &git, from.clone(), "o/r", false);
            assert_eq!(second.await.err().unwrap(), BUSY);
            repo.job.stop();
        };
        let fetch = repo.fetch_from(&l, &git, from.clone(), "o/r", false);
        let (said, ()) = tokio::join!(fetch, stop);
        assert_eq!(said.err().unwrap(), STOPPED);
        let left = std::fs::read_dir(work_dir(&l)).unwrap().count();
        assert_eq!(left, 0, "a stopped fetch left its folder");
        let pid = std::fs::read_to_string(&pid).unwrap();
        let pid = pid.trim().parse().unwrap();
        // It gets a moment to end.
        for _ in 0..200 {
            if crate::proc::has_ended(pid) {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("what git started still runs");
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
        assert!(all
            .iter()
            .all(|o| o.root.is_none() && o.all["commit"] == "c1"));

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
            (&mine[0].name[..], &mine[0].all["commit"]),
            ("a", &json!("c3"))
        );
        assert_eq!(all.len(), 2);
        // The project folder is removed: its line goes at the next write.
        std::fs::remove_dir_all(tmp.0.join("proj")).unwrap();
        record(&l, &s, &["a"]).unwrap();
        assert_eq!(origins(&l).len(), 1);

        // The table names the repository.
        let scan = super::super::scan(&l, &|_| false);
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
        let mut command = std::process::Command::new(git::program().unwrap());
        command.arg("-C").arg(dir).args(args);
        for setting in [
            "user.name=t",
            "user.email=t@example.com",
            "commit.gpgsign=false",
            "core.hooksPath=/dev/null",
        ] {
            let (key, value) = setting.split_once('=').unwrap();
            let n = command.get_envs().count() / 2;
            command.env(format!("GIT_CONFIG_KEY_{n}"), key);
            command.env(format!("GIT_CONFIG_VALUE_{n}"), value);
        }
        command
            .env("GIT_CONFIG_COUNT", "4")
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1");
        let out = command.output().unwrap();
        assert!(out.status.success(), "{out:?}");
    }

    #[tokio::test]
    async fn fetch_list_install_and_update_from_a_repository() {
        use std::os::unix::fs::PermissionsExt;
        let Some(program) = git::program() else {
            return;
        };
        let with = Git {
            git: program,
            vars: None,
        };
        let repo = Arc::new(Repo::default());
        // A stop asked for earlier, with nothing running, does not reach
        // the next fetch.
        repo.job.stop();
        let tmp = Tmp::new("rp-e2e");
        let home = tmp.home();
        let l = Arc::new(tmp.global());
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
        let fetch = |allow| repo.fetch_from(&l, &with, from.clone(), "typed", allow);
        assert!(fetch(false).await.is_err());
        assert!(!work_dir(&l).exists() || std::fs::read_dir(work_dir(&l)).unwrap().count() == 0);

        let list = fetch(true).await.unwrap();
        let session = repo.session(&list.session).unwrap();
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
        assert_eq!(repo.session("../x").err().unwrap(), STALE);
        assert!(install(&tmp.project(), &session, &["alpha".into()], false, &env).is_err());
        assert!(install(&l, &session, &["nope".into()], false, &env).is_err());

        let said = install(&l, &session, &["alpha".into()], false, &env).unwrap();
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
        assert_eq!(origins(&l)[0].all["commit"], list.commit[..]);
        assert_eq!(origins(&l)[0].source, "typed");
        let scan = super::super::scan(&l, &|_| false);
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
        let list2 = fetch(true).await.unwrap();
        assert!(repo.session(&list.session).is_err());
        let session = repo.session(&list2.session).unwrap();
        assert_ne!(list2.commit, list.commit);
        let changes = list2.skills[0].installed.as_ref().unwrap();
        assert_eq!(changes.changed, ["SKILL.md"]);
        assert_eq!(changes.added, ["extra.md"]);
        assert_eq!(changes.removed, ["scripts/run.sh"]);
        assert!(list2.skills[1].installed.is_none());

        // Not without Replace. With it, the old folder goes to the Trash
        // and the link for Claude Code still leads to the new one.
        let picks = ["alpha".to_string(), "beta".to_string()];
        let err = install(&l, &session, &picks, false, &env).unwrap_err();
        assert!(err.contains("already installed"), "{err}");
        assert!(trash.sent.borrow().is_empty());
        let said = install(&l, &session, &picks, true, &env).unwrap();
        assert_eq!(said, "Installed alpha, beta.");
        assert_eq!(trash.names(), ["alpha"]);
        assert!(at.join("extra.md").is_file() && !at.join("scripts").exists());
        assert!(home.join(".claude/skills/alpha/extra.md").is_file());
        assert!(home.join(".claude/skills/beta/SKILL.md").is_file());
        let all = origins(&l);
        assert_eq!(all.len(), 2);
        assert!(all.iter().all(|o| o.all["commit"] == list2.commit[..]));
        assert!(!work_dir(&l).exists());

        // One that nobody wants goes, and only that one.
        let list = fetch(true).await.unwrap();
        repo.discard(&l, "../x").await;
        assert!(work_dir(&l).join(&list.session).exists());
        repo.discard(&l, &list.session).await;
        assert!(!work_dir(&l).exists() && repo.session(&list.session).is_err());
    }
}
