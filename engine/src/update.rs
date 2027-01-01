//! A newer Playdown (CONTRACT.md, K6.6 `update`). GitHub is asked only when the
//! person wants to know: nothing here looks by itself.
//!
//! On a Mac the engine is inside Playdown.app, so all of that is replaced, and
//! this engine with it. The new one is fetched, checked and put beside the old
//! one, and then they change places in one step. Whoever runs goes on with the
//! files of the old one until the restart; the next engine clears them away.
//!
//! On Linux the engine is one program, with releases of its own. `playdown-engine
//! update` puts a newer one in its place.

use crate::desk::off_the_loop;
use crate::download::{self, Published};
use crate::home::Home;
use crate::tool::{self, Job, Output, Turn};
use crate::version::{is_newer, VERSION};
use serde_json::{json, Value};
use std::ffi::OsStr;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tokio::process::Command;

/// For the tests, in development builds only: where releases are, and what to
/// run instead of `open`.
pub const FROM_ENV: &str = "PLAYDOWN_ENGINE_UPDATES";
pub const OPEN_ENV: &str = "PLAYDOWN_ENGINE_OPEN";

const RELEASES: &str = "https://api.github.com/repos/z-alamsyah/playdown/releases";
const APP: &str = "Playdown.app";
const ENGINE: &str = "playdown-engine";
/// The engine is a program of its own here, and not in an app.
const ALONE: bool = cfg!(target_os = "linux");

/// What a release has for one kind of computer.
struct Kind {
    /// How the name of the file begins, and how it ends.
    name: (&'static str, &'static str),
    /// What is before the version in the tag.
    tag: &'static str,
    /// Where to look, one after the other.
    pages: &'static [&'static str],
}

const IN_APP: Kind = Kind {
    name: if cfg!(target_arch = "aarch64") {
        ("Playdown", "_aarch64.app.tar.gz")
    } else {
        ("Playdown", "_x64.app.tar.gz")
    },
    tag: "v",
    pages: &["/latest", "?per_page=30"],
};
/// Its releases stand between those of Playdown itself, and are never the latest.
const BY_ITSELF: Kind = Kind {
    name: if cfg!(target_arch = "aarch64") {
        ("playdown-engine-v", "-linux-arm64.tar.gz")
    } else {
        ("playdown-engine-v", "-linux-x64.tar.gz")
    },
    tag: "engine-v",
    pages: &["?per_page=100"],
};
const KIND: &Kind = if ALONE { &BY_ITSELF } else { &IN_APP };

/// An answer of GitHub, with 100 releases in it.
const MOST_ANSWER: usize = 8 << 20;
/// An app that is larger is none of ours.
const MOST_APP: u64 = 300 << 20;
const TOOL: Duration = Duration::from_secs(60);
const UNPACKS: Duration = Duration::from_secs(300);

const BY_HAND: &str = "this copy of Playdown cannot replace itself: get the new one from \
                       github.com/z-alamsyah/playdown/releases";
const WITH_COMMAND: &str = "on that computer: playdown-engine update";

pub struct Updates {
    from: String,
    /// The app that this engine is in.
    here: Option<PathBuf>,
    /// The same, when it can be replaced.
    app: Option<PathBuf>,
    installs: Job,
}

struct Release {
    version: String,
    file: Published,
}

impl Updates {
    /// For the engine: it also clears away what an update left.
    pub fn new() -> Updates {
        let updates = Updates::found();
        if let Some(app) = updates.app.clone() {
            tokio::spawn(off_the_loop(move || clear(&beside(&app))));
        }
        updates
    }

    fn found() -> Updates {
        let here = app_here();
        let app = here.clone().filter(|app| is_replaceable(app));
        let of_a_test = std::env::var(FROM_ENV);
        let of_a_test = of_a_test.ok().filter(|_| cfg!(feature = "demo"));
        Updates {
            from: of_a_test.unwrap_or(RELEASES.into()),
            here,
            app,
            installs: Job::default(),
        }
    }

    pub fn knows(cmd: &str) -> bool {
        matches!(cmd, "app_update_check" | "app_update_install")
    }

    pub async fn answer(&self, cmd: &str) -> Result<Value, String> {
        match cmd {
            "app_update_check" => {
                let latest = self.newest().await?.version;
                let newer = is_newer(&latest, &self.in_place().await);
                let way = match self.app {
                    _ if ALONE => "command",
                    Some(_) => "install",
                    None => "page",
                };
                Ok(json!({ "latest": latest, "newer": newer, "way": way }))
            }
            _ => self.install().await.map(Value::from),
        }
    }

    pub async fn end(&self) {
        self.installs.close().await;
    }

    /// The version on disk. After an update it is not the one that runs.
    async fn in_place(&self) -> String {
        match &self.here {
            Some(app) => version_of(app).await.unwrap_or(VERSION.into()),
            None => VERSION.into(),
        }
    }

    /// The newest release for this computer. Not every one has files for every
    /// system: then an earlier one is meant.
    async fn newest(&self) -> Result<Release, String> {
        let client = download::client(&self.from)?;
        for which in KIND.pages {
            let ask = client.get(format!("{}{which}", self.from));
            let answer = read(ask.header("Accept", "application/vnd.github+json")).await?;
            if let Some(found) = newest_in(&answer, &self.from, KIND)? {
                return Ok(found);
            }
        }
        Err("no recent release has a Playdown for this computer".into())
    }

    /// Put the newest engine in the place of `program`, which is this one.
    async fn replace_engine(&self, program: &Path, newest: &Release) -> Result<(), String> {
        let (turn, folder) = (self.installs.begin()?, beside_engine(program));
        let no = |e: io::Error| match e.kind() {
            io::ErrorKind::PermissionDenied => format!(
                "you may not replace {}: update it as whoever installed it",
                program.display()
            ),
            _ => format!("cannot write beside {}: {e}", program.display()),
        };
        crate::home::private_dir(&folder).map_err(no)?;
        let done = tokio::select! {
            done = unpack_engine(&folder, newest, &turn) => done,
            _ = tokio::signal::ctrl_c() => Err(tool::STOPPED.into()),
        };
        // In one step: an engine that runs keeps its own file.
        let done = done.and_then(|new| fs::rename(new, program).map_err(no));
        let _ = fs::remove_dir_all(folder);
        done
    }

    async fn install(&self) -> Result<String, String> {
        let turn = self.installs.begin()?;
        let by_hand = if ALONE { WITH_COMMAND } else { BY_HAND };
        let app = self.app.as_deref().ok_or(by_hand)?;
        let newest = turn.or_stopped(self.newest()).await?;
        let there = self.in_place().await;
        // It is there already, and waits for a restart.
        if !is_newer(&newest.version, &there) {
            return Ok(there);
        }
        let folder = beside(app);
        let made = folder.clone();
        off_the_loop(move || {
            clear(&made)?;
            crate::home::private_dir(&made)
        })
        .await?
        .map_err(|e| format!("cannot write in {}: {e}", folder.display()))?;
        let done = replace(app, &folder, &newest, &turn).await;
        match &done {
            Ok(()) => crate::log::line(&format!("[update] {there} to {}", newest.version)),
            Err(_) => {
                let _ = off_the_loop(move || fs::remove_dir_all(folder)).await;
            }
        }
        done.map(|()| newest.version)
    }
}

/// The newest engine, as a program in `folder` that runs on this computer.
async fn unpack_engine(
    folder: &Path,
    newest: &Release,
    turn: &Turn<'_>,
) -> Result<PathBuf, String> {
    let (packed, new) = (folder.join("engine.tar.gz"), folder.join(ENGINE));
    newest.file.save(&packed, turn, &Arc::default()).await?;
    let mut unpack = Command::new("tar");
    unpack.arg("-xzf").arg(&packed).arg("-C").arg(folder);
    let done = turn.run(unpack.arg(ENGINE), UNPACKS, 4096).await?;
    good(done, "cannot unpack it")?;
    let mut asks = Command::new(&new);
    let asked = turn.run(asks.arg("--version"), TOOL, 4096).await?;
    let said = String::from_utf8_lossy(&asked.out).trim().to_string();
    good(asked, "it does not run on this computer")?;
    match said.split(' ').nth(1) == Some(&newest.version) {
        true => Ok(new),
        false => Err(format!("it is {said}, not {}", newest.version)),
    }
}

/// `playdown-engine update`. `check`: only say whether there is a newer one.
pub fn from_a_terminal(home: &Home, check: bool) -> Result<(), String> {
    use crate::{is_on, lock, say};
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| format!("cannot start: {e}"))?;
    let updates = Updates::found();
    let (newest, here) = runtime.block_on(async {
        let newest = updates.newest().await?;
        Ok::<_, String>((newest, updates.in_place().await))
    })?;
    let (name, new) = (if ALONE { ENGINE } else { "Playdown" }, &newest.version);
    if !is_newer(new, &here) {
        say(&format!("{name} {here} is the newest one"));
        return Ok(());
    }
    let there = format!("{name} {new} is there, and this is {here}.");
    if !ALONE {
        let how = "On a Mac the engine comes with Playdown, which updates both: Settings, Updates";
        let all = format!("{there}\n{how}");
        if check {
            say(&all);
            return Ok(());
        }
        return Err(all);
    }
    if check {
        say(&format!("{there}\nTo get it: playdown-engine update"));
        return Ok(());
    }
    let program = crate::launch::program().map_err(|e| format!("cannot find my own file: {e}"))?;
    say(&format!("Downloading {name} {new}"));
    runtime.block_on(updates.replace_engine(&program, &newest))?;
    say(&format!("{name} {new} is in the place of {here}"));
    if !is_on(home) {
        return Ok(());
    }
    // It makes the one that runs go, unless someone uses that.
    let started = std::process::Command::new(&program).arg("start").status();
    let old = |on: &lock::Running| !is_newer(new, &on.version);
    match (started, lock::look(&home.lock())) {
        (Ok(done), lock::Seen::On(on)) if done.success() && old(&on) => Ok(()),
        (Ok(done), lock::Seen::On(_)) if done.success() => {
            say("The one that runs goes on, with its sessions. To change over, which ends them:\n  playdown-engine stop && playdown-engine start");
            Ok(())
        }
        _ => Err("the new one does not start: playdown-engine logs shows more".into()),
    }
}

/// Everything goes on in `folder`, until the last step.
async fn replace(
    app: &Path,
    folder: &Path,
    newest: &Release,
    turn: &Turn<'_>,
) -> Result<(), String> {
    let (packed, new) = (folder.join("app.tar.gz"), folder.join(APP));
    newest.file.save(&packed, turn, &Arc::default()).await?;
    let mut unpack = Command::new("/usr/bin/tar");
    unpack.arg("-xf").arg(&packed).arg("-C").arg(folder);
    let done = turn.run(&mut unpack, UNPACKS, 4096).await?;
    good(done, "cannot unpack it")?;
    let _ = off_the_loop(move || fs::remove_file(packed)).await;

    // What came is what GitHub has. This is about who made it: when the app in
    // use is signed by a developer whom Apple knows, only the same one replaces it.
    let mut check = Command::new("/usr/bin/codesign");
    check.args(["--verify", "--deep", "--strict"]);
    if let Some(team) = team_of(app).await? {
        let of_team = "anchor apple generic and certificate leaf[subject.OU]";
        check.args(["-R", &format!("={of_team} = \"{team}\"")]);
    }
    let done = turn.run(check.arg(&new), TOOL, 4096).await?;
    good(done, "it is not signed as this Playdown is")?;
    let version = version_of(&new).await.ok_or("there is no Playdown in it")?;
    if version != newest.version {
        return Err(format!("it is Playdown {version}, not {}", newest.version));
    }
    // Made for a later macOS, or for another processor?
    let mut runs = Command::new(new.join("Contents/MacOS/playdown-engine"));
    let done = turn.run(runs.arg("--version"), TOOL, 4096).await?;
    good(done, "it does not run on this computer")?;

    let app = app.to_path_buf();
    let swapped = off_the_loop(move || swap(&new, &app)).await?;
    swapped.map_err(|e| format!("cannot put it in place: {e}"))
}

fn good(done: Output, what: &str) -> Result<(), String> {
    match done.ok {
        true => Ok(()),
        false => Err(format!("{what}: {}", done.end_of_why(3))),
    }
}

async fn read(ask: reqwest::RequestBuilder) -> Result<Value, String> {
    let no = |e| format!("GitHub cannot be reached: {}", download::why(&e));
    let mut answer = ask.send().await.map_err(no)?;
    if !answer.status().is_success() {
        return Err(format!("GitHub answered {}", answer.status()));
    }
    let mut text = Vec::new();
    while let Some(part) = answer.chunk().await.map_err(no)? {
        if text.len() + part.len() > MOST_ANSWER {
            return Err("GitHub answered too much".into());
        }
        text.extend_from_slice(&part);
    }
    serde_json::from_slice(&text).map_err(|e| format!("GitHub answered something else: {e}"))
}

/// The first release with a file for this computer: the answer is one release, or
/// a list with the newest first.
fn newest_in(answer: &Value, from: &str, kind: &Kind) -> Result<Option<Release>, String> {
    let one = std::slice::from_ref(answer);
    let all = answer.as_array().map_or(one, |all| all.as_slice());
    let (begins, ends) = kind.name;
    let is_it = |name: &str| name.starts_with(begins) && name.ends_with(ends);
    let file_of = |release: &'_ Value| {
        let is_it = |file: &&Value| file["name"].as_str().is_some_and(is_it);
        release["assets"].as_array()?.iter().find(is_it).cloned()
    };
    let found = all
        .iter()
        .filter(|release| release["prerelease"] != true)
        .find_map(|release| Some((release["tag_name"].as_str()?, file_of(release)?)));
    let Some((tag, file)) = found else {
        return Ok(None);
    };
    let scheme = from.split("//").next().unwrap_or_default();
    let address = file["browser_download_url"].as_str();
    let address = address.filter(|address| address.starts_with(scheme));
    let sum = file["digest"]
        .as_str()
        .and_then(|d| d.strip_prefix("sha256:"));
    let (Some(address), Some(sum), Some(bytes @ 1..=MOST_APP)) =
        (address, sum, file["size"].as_u64())
    else {
        return Err(format!("the release {tag} is not complete"));
    };
    Ok(Some(Release {
        version: tag.strip_prefix(kind.tag).unwrap_or(tag).into(),
        file: Published {
            what: "the update",
            from: address.into(),
            bytes,
            sha256: sum.into(),
        },
    }))
}

/// The app that this program is in.
fn app_here() -> Option<PathBuf> {
    app_of(&std::env::current_exe().ok()?.canonicalize().ok()?)
}

fn app_of(program: &Path) -> Option<PathBuf> {
    let inside = program.parent()?;
    let app = inside.parent()?.parent()?;
    let is_app = inside.ends_with("Contents/MacOS") && app.extension() == Some(OsStr::new("app"));
    is_app.then(|| app.to_path_buf())
}

/// macOS runs an app from a made-up folder when it was opened where it was
/// downloaded to. And not everyone may write in /Applications.
fn is_replaceable(app: &Path) -> bool {
    let is_ours = |path: &Path| {
        use std::os::unix::ffi::OsStrExt;
        let path = std::ffi::CString::new(path.as_os_str().as_bytes());
        // SAFETY: a path that ends where it should; it is only looked at.
        path.is_ok_and(|path| unsafe { libc::access(path.as_ptr(), libc::W_OK) } == 0)
    };
    let moved = app.iter().any(|part| part == "AppTranslocation");
    !moved && is_ours(app) && app.parent().is_some_and(is_ours)
}

/// Where the new app is made ready, and the old one is after that. In the same
/// folder: only there can they change places in one step.
fn beside(app: &Path) -> PathBuf {
    let name = app.file_name().unwrap_or_default().to_string_lossy();
    app.with_file_name(format!(".{name}.update"))
}

/// Where a new engine is made ready: each time another folder, so that two of them
/// are not in each other's way.
fn beside_engine(program: &Path) -> PathBuf {
    program.with_file_name(format!(".{ENGINE}.{}", std::process::id()))
}

/// Remove it, unless someone still runs from it: an app that lost its files
/// cannot go on.
fn clear(folder: &Path) -> io::Result<()> {
    if fs::symlink_metadata(folder).is_err() {
        return Ok(());
    }
    let runs = crate::proc::all().into_iter().any(|pid| {
        let program = crate::procs::program(pid);
        program.is_some_and(|program| Path::new(&program).starts_with(folder))
    });
    if runs {
        return Err(io::Error::other("the Playdown of before still runs"));
    }
    fs::remove_dir_all(folder)
}

async fn version_of(app: &Path) -> Option<String> {
    let mut ask = Command::new("/usr/bin/plutil");
    ask.args(["-extract", "CFBundleShortVersionString", "raw", "-o", "-"])
        .arg(app.join("Contents/Info.plist"));
    let said = tool::run(&mut ask, TOOL, 256).await.ok()?;
    let version = String::from_utf8(said.out).ok()?.trim().to_string();
    (said.ok && !version.is_empty()).then_some(version)
}

/// Who signed it, for Apple. `None`: nobody whom Apple knows.
async fn team_of(app: &Path) -> Result<Option<String>, String> {
    let mut ask = Command::new("/usr/bin/codesign");
    let said = tool::run(ask.arg("-dv").arg(app), TOOL, 4096).await?;
    let team = said
        .why
        .lines()
        .find_map(|line| line.strip_prefix("TeamIdentifier="));
    let is_team = |team: &&str| !team.is_empty() && team.bytes().all(|b| b.is_ascii_alphanumeric());
    Ok(team.filter(is_team).map(str::to_string))
}

/// The two change places.
#[cfg(target_os = "macos")]
fn swap(new: &Path, old: &Path) -> io::Result<()> {
    use std::os::unix::ffi::OsStrExt;
    let path = |path: &Path| std::ffi::CString::new(path.as_os_str().as_bytes());
    let (from, to) = (path(new)?, path(old)?);
    // SAFETY: two paths that end where they should.
    if unsafe { libc::renamex_np(from.as_ptr(), to.as_ptr(), libc::RENAME_SWAP) } == 0 {
        return Ok(());
    }
    let why = io::Error::last_os_error();
    if why.raw_os_error() != Some(libc::ENOTSUP) {
        return Err(why);
    }
    // A disk that cannot do that: in two steps.
    let aside = new.with_extension("old");
    fs::rename(old, &aside)?;
    fs::rename(new, old).inspect_err(|_| {
        let _ = fs::rename(&aside, old);
    })
}

#[cfg(not(target_os = "macos"))]
fn swap(_: &Path, _: &Path) -> io::Result<()> {
    Err(io::ErrorKind::Unsupported.into())
}

/// Open the app again once this engine and `asker`, the Playdown Desktop that
/// asked for it, have ended. That takes a program that outlives both: it waits
/// for half a minute at most.
pub fn reopen(asker: libc::pid_t) {
    const WAIT: &str = "n=0; while kill -0 $1 2>/dev/null || kill -0 $2 2>/dev/null; do \
                        n=$((n+1)); [ $n -gt 150 ] && exit; /bin/sleep 0.2; done; exec \"$3\" -n \"$4\"";
    use std::os::unix::process::CommandExt;
    let Some(app) = app_here() else {
        return;
    };
    let of_a_test = std::env::var_os(OPEN_ENV).filter(|_| cfg!(feature = "demo"));
    let mut waits = std::process::Command::new("/bin/sh");
    waits
        .args(["-c", WAIT, "playdown"])
        .args([asker.to_string(), std::process::id().to_string()])
        .arg(of_a_test.unwrap_or("/usr/bin/open".into()))
        .arg(app)
        // `open` would pass it on to the app.
        .env_clear()
        .current_dir("/")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    crate::proc::before_fork();
    // `launchd` ends what is left of the engine's own group.
    // SAFETY: setsid is safe to call between fork and exec.
    unsafe {
        waits.pre_exec(|| match libc::setsid() {
            -1 => Err(io::Error::last_os_error()),
            _ => Ok(()),
        });
    }
    if let Err(e) = waits.spawn() {
        crate::log::line(&format!("[update] cannot open Playdown again: {e}"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(tag: &str, files: &[&str]) -> Value {
        let files = files.iter().map(|name| {
            json!({ "name": name, "size": 5, "digest": "sha256:ab",
                "browser_download_url": format!("https://github.com/{tag}/{name}") })
        });
        json!({ "tag_name": tag, "assets": files.collect::<Vec<_>>() })
    }

    fn app() -> String {
        format!("{}{}", IN_APP.name.0, IN_APP.name.1)
    }

    #[test]
    fn an_engine_by_itself_has_releases_of_its_own() {
        let (begins, ends) = BY_ITSELF.name;
        let file = |version: &str| format!("{begins}{version}{ends}");
        let sum = format!("{}.sha256", file("2.1.0"));
        let server = format!("playdown-server-v0.41.1{ends}");
        let all = json!([
            release("v2.2.0", &[&app()]),
            release("v0.41.1", &[&server]),
            release("engine-v2.1.0", &[&sum, &file("2.1.0")]),
            release("engine-v2.0.0", &[&file("2.0.0")]),
        ]);
        let found = newest_in(&all, RELEASES, &BY_ITSELF).unwrap().unwrap();
        assert_eq!(found.version, "2.1.0");
        assert!(found.file.from.ends_with(&file("2.1.0")));
        let found = newest_in(&all, RELEASES, &IN_APP).unwrap().unwrap();
        assert_eq!(found.version, "2.2.0");
    }

    #[test]
    fn a_release_without_an_app_for_this_computer_is_passed_over() {
        let find = |answer: &Value| {
            let found = newest_in(answer, RELEASES, &IN_APP).unwrap()?;
            Some((found.version, found.file.from))
        };
        let app = app();
        let (new, old) = (
            release("v2.1.0", &["x.deb"]),
            release("v2.0.0", &["y", &app]),
        );
        assert_eq!(find(&new), None);
        let there = ("2.0.0".into(), format!("https://github.com/v2.0.0/{app}"));
        assert_eq!(find(&json!([new, old])), Some(there));
        let mut early = release("v3.0.0", &[&app]);
        early["prerelease"] = true.into();
        assert_eq!(find(&json!([early, old])).unwrap().0, "2.0.0");
        assert_eq!(find(&json!({ "message": "Not Found" })), None);
    }

    #[test]
    fn what_cannot_be_checked_is_not_fetched() {
        let app = app();
        for (what, value) in [
            ("digest", Value::Null),
            ("digest", json!("md5:ab")),
            ("size", json!(MOST_APP + 1)),
            ("browser_download_url", json!("http://github.com/x")),
        ] {
            let mut answer = release("v2.0.0", &[&app]);
            answer["assets"][0][what] = value;
            let no = newest_in(&answer, RELEASES, &IN_APP).err().unwrap();
            assert_eq!(no, "the release v2.0.0 is not complete", "{what}");
        }
    }

    #[test]
    fn the_app_is_where_the_program_is() {
        let of = |path: &str| app_of(Path::new(path));
        let app = PathBuf::from("/Applications/Playdown.app");
        assert_eq!(
            of("/Applications/Playdown.app/Contents/MacOS/playdown-engine"),
            Some(app.clone())
        );
        assert_eq!(of("/x/target/debug/playdown-engine"), None);
        assert_eq!(of("/playdown-engine"), None);
        assert_eq!(
            beside(&app),
            Path::new("/Applications/.Playdown.app.update")
        );
        assert!(!is_replaceable(Path::new("/nowhere/Playdown.app")));
    }

    #[test]
    fn an_app_that_still_runs_keeps_its_files() {
        let folder = crate::home::of_a_test("clear").canonicalize().unwrap();
        clear(&folder.join("none")).unwrap();
        let used = folder.join("used");
        fs::create_dir(&used).unwrap();
        fs::copy("/bin/sleep", used.join("sleep")).unwrap();
        let mut runs = std::process::Command::new(used.join("sleep"));
        let mut runs = runs.arg("20").spawn().unwrap();
        // It has its own name only once it is that program.
        while crate::procs::program(runs.id() as libc::pid_t)
            .is_none_or(|program| !Path::new(&program).starts_with(&used))
        {
            std::thread::sleep(Duration::from_millis(5));
        }
        clear(&used).unwrap_err();
        assert!(used.exists());
        runs.kill().unwrap();
        runs.wait().unwrap();
        clear(&used).unwrap();
        assert!(!used.exists());
        fs::remove_dir_all(folder).unwrap();
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn two_folders_change_places() {
        let folder = crate::home::of_a_test("swap");
        let (new, old) = (folder.join("in/new"), folder.join("old"));
        for (at, text) in [(&new, "new"), (&old, "old")] {
            fs::create_dir_all(at).unwrap();
            fs::write(at.join("a"), text).unwrap();
        }
        swap(&new, &old).unwrap();
        assert_eq!(fs::read(old.join("a")).unwrap(), b"new");
        assert_eq!(fs::read(new.join("a")).unwrap(), b"old");
        fs::remove_dir_all(folder).unwrap();
    }
}
