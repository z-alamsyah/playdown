//! The engine as a service of `systemd --user`, on a computer that keeps what it
//! runs for this person while they are logged out ("lingering").
//!
//! Without lingering systemd ends everything of a person with their last
//! session: worse for the engine than a process of its own, which `launch.rs`
//! starts then. Starting with the computer needs it, so that switches it on.

use super::*;
use crate::remote::devices::write_private;
use std::time::Instant;

pub const AT_START: &str = "Start with the computer";

/// How the service is run.
const RUN: &[(&str, &str)] = &[
    // The engine ends its sessions itself. What a person let go of in one (tmux,
    // nohup) goes on without it, as it does without the terminal elsewhere.
    ("KillMode", "process"),
    // One program that took too much memory is not the end of all others.
    ("OOMPolicy", "continue"),
    // There may be no Desktop to start it again. An engine that says why it
    // cannot run ends with 1.
    ("Restart", "on-failure"),
    ("RestartSec", "1"),
    ("RestartPreventExitStatus", "1"),
];

/// The engine of one folder, as systemd knows it.
pub struct Job {
    /// The service that starts with the computer.
    unit: String,
    /// The service of an engine that someone started.
    now: String,
    /// Where the engine's first line goes.
    said: PathBuf,
    /// The person's home folder.
    person: PathBuf,
}

impl Job {
    pub fn of(home: &Home) -> Result<Job, String> {
        // One for each folder, as on a Mac.
        let name = format!("playdown-engine-{}", id_of(home));
        Ok(Job {
            unit: format!("{name}.service"),
            now: format!("{name}-now.service"),
            said: home.dir().join("start.out"),
            person: person()?,
        })
    }

    pub fn start(home: &Home, program: &Path, args: &[&str]) -> Result<Job, String> {
        let job = Job::of(home)?;
        if !is_there() {
            return Err("there is no systemd for this person".into());
        }
        if !lingers() {
            return Err("it would end when the person logs out".into());
        }
        let _ = std::fs::remove_file(&job.said);
        let mut run: Vec<String> = ["--user", "--quiet", "--collect"]
            .map(str::to_string)
            .into();
        run.push(format!("--unit={}", job.now));
        run.push("--description=Playdown engine".into());
        run.push(format!(
            "--property=WorkingDirectory={}",
            plain(home.dir())?
        ));
        run.push(format!(
            "--property=StandardOutput=file:{}",
            plain(&job.said)?
        ));
        run.extend(
            RUN.iter()
                .map(|(key, value)| format!("--property={key}={value}")),
        );
        let env = job.env(home)?;
        run.extend(
            env.iter()
                .map(|(key, value)| format!("--setenv={key}={value}")),
        );
        run.extend(["--".into(), plain(program)?.to_string()]);
        run.extend(args.iter().map(|arg| arg.to_string()));
        let begin = || ask("systemd-run", &run);
        if begin().is_ok() {
            return Ok(job);
        }
        // One that crashed, and that systemd was just about to start again.
        job.forget();
        let end = Instant::now() + Duration::from_secs(5);
        loop {
            match begin() {
                Ok(_) => return Ok(job),
                Err(why) if Instant::now() > end => return Err(why),
                Err(_) => std::thread::sleep(Duration::from_millis(100)),
            }
        }
    }

    pub fn said(&self) -> &Path {
        &self.said
    }

    /// The process of the service that was started, if it runs.
    pub fn pid(&self) -> Option<u32> {
        let said = systemctl(&["show", "--property=MainPID", &self.now]).ok()?;
        let pid = said.trim().strip_prefix("MainPID=")?.parse().ok()?;
        (pid != 0).then_some(pid)
    }

    /// Told to end, and not started again.
    pub fn remove(&self) {
        let _ = systemctl(&["stop", "--no-block", &self.now]);
    }

    /// systemd forgets a service that ended by itself.
    pub fn leave(&self) {}

    /// No engine runs any more: systemd is not to start one again, as it does
    /// after a crash.
    pub fn forget(&self) {
        if is_there() {
            let _ = systemctl(&["stop", "--no-block", &self.now, &self.unit]);
        }
    }

    /// `None`: this computer is not run by systemd.
    pub fn is_at_login(&self) -> Option<bool> {
        let link = self.units().join("default.target.wants").join(&self.unit);
        is_booted().then(|| link.exists())
    }

    fn units(&self) -> PathBuf {
        self.person.join(".config/systemd/user")
    }

    pub fn set_at_login(&self, home: &Home, on: bool) -> Result<(), String> {
        let file = self.units().join(&self.unit);
        let no = |e: std::io::Error| format!("cannot write {}: {e}", file.display());
        if !on {
            // Lingering stays: other programs of this person may need it.
            if file.exists() {
                systemctl(&["disable", "--quiet", &self.unit])?;
                std::fs::remove_file(&file).map_err(no)?;
                let _ = systemctl(&["daemon-reload"]);
            }
            return Ok(());
        }
        if !is_booted() {
            return Err("starting with the computer needs systemd, which does not run here".into());
        }
        let text = self.text(home, &program().map_err(no)?)?;
        let same = std::fs::read_to_string(&file).is_ok_and(|now| now == text);
        if same && self.is_at_login() == Some(true) && lingers() {
            return Ok(());
        }
        linger()?;
        std::fs::create_dir_all(self.units()).map_err(no)?;
        write_private(&file, &text).map_err(no)?;
        // It reads the file anew for that.
        systemctl(&["enable", "--quiet", &self.unit]).map(|_| ())
    }

    fn env(&self, home: &Home) -> Result<Vec<(&'static str, String)>, String> {
        let mut env = vec![
            ("HOME", plain(&self.person)?.to_string()),
            (home::ENV, plain(home.dir())?.to_string()),
        ];
        env.extend(of_a_test());
        Ok(env)
    }

    fn text(&self, home: &Home, program: &Path) -> Result<String, String> {
        let env = self.env(home)?;
        let env = env
            .iter()
            .map(|(key, value)| format!("Environment=\"{key}={value}\"\n"));
        let run = RUN.iter().map(|(key, value)| format!("{key}={value}\n"));
        Ok(format!(
            "[Unit]\nDescription=Playdown engine\n\n\
             [Service]\nExecStart=\"{}\" run\nWorkingDirectory={}\n{}{}\n\
             [Install]\nWantedBy=default.target\n",
            plain(program)?,
            plain(home.dir())?,
            env.collect::<String>(),
            run.collect::<String>(),
        ))
    }
}

/// A path that means the same to systemd in every place it is written in.
fn plain(path: &Path) -> Result<&str, String> {
    let odd = |c: char| c.is_control() || "\"'\\%$".contains(c);
    path.to_str()
        .filter(|path| !path.contains(odd))
        .ok_or(format!("systemd cannot be given {}", path.display()))
}

fn user() -> String {
    // SAFETY: only reads this process's user.
    unsafe { libc::getuid() }.to_string()
}

fn is_booted() -> bool {
    Path::new("/run/systemd/system").is_dir()
}

/// Where the part of systemd that is this person's own is spoken to. A shell
/// that did not begin with a login does not know it.
fn runtime() -> PathBuf {
    let known = std::env::var_os("XDG_RUNTIME_DIR").filter(|dir| !dir.is_empty());
    known.map_or_else(|| Path::new("/run/user").join(user()), PathBuf::from)
}

fn is_there() -> bool {
    is_booted() && runtime().join("systemd/private").exists()
}

fn lingers() -> bool {
    ask("loginctl", &["show-user", &user(), "--property=Linger"])
        .is_ok_and(|said| said.trim() == "Linger=yes")
}

/// From now on this person's programs may run without a login, from the start
/// of the computer. In most systems they may decide that themselves.
fn linger() -> Result<(), String> {
    let user = user();
    if !lingers() {
        ask("loginctl", &["--no-ask-password", "enable-linger", &user]).map_err(|why| {
            format!("this computer ends what you run when you log out ({why}). As an administrator: sudo loginctl enable-linger {user}")
        })?;
    }
    let end = Instant::now() + Duration::from_secs(10);
    while !is_there() {
        if Instant::now() > end {
            return Err("systemd does not start anything for this person".into());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    Ok(())
}

fn systemctl(args: &[&str]) -> Result<String, String> {
    let mut all = vec!["--user"];
    all.extend(args);
    ask("systemctl", &all)
}

fn ask(program: &str, args: &[impl AsRef<std::ffi::OsStr>]) -> Result<String, String> {
    let done = Command::new(program)
        .args(args)
        .env("XDG_RUNTIME_DIR", runtime())
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("{program}: {e}"))?;
    if done.status.success() {
        return Ok(String::from_utf8_lossy(&done.stdout).into_owned());
    }
    let why = String::from_utf8_lossy(&done.stderr);
    let why = why.lines().next().unwrap_or("failed");
    Err(format!("{program}: {why}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn systemd_gets_paths_as_they_are() {
        let home = |dir: &str| Home::choose(Some(dir.into()), None, false).unwrap();
        let mut job = Job::of(&home("/srv/my engine")).unwrap();
        job.person = "/home/me".into();
        let program = Path::new("/opt/play down/playdown-engine");
        let text = job.text(&home("/srv/my engine"), program).unwrap();
        for line in [
            "ExecStart=\"/opt/play down/playdown-engine\" run",
            "WorkingDirectory=/srv/my engine",
            "Environment=\"HOME=/home/me\"",
            "Environment=\"PLAYDOWN_ENGINE_HOME=/srv/my engine\"",
            "Restart=on-failure",
            "WantedBy=default.target",
        ] {
            assert!(text.lines().any(|l| l == line), "{line}\n{text}");
        }
        for odd in ["/a%h", "/a\"b", "/a$HOME", "/a\nExecStart=/bin/false"] {
            assert!(job.text(&home("/srv/e"), Path::new(odd)).is_err(), "{odd}");
        }
        let other = Job::of(&home("/srv/other")).unwrap();
        assert_ne!((other.unit, other.now), (job.unit, job.now));
    }
}
