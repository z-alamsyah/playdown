//! How the engine is started, and "start at login".
//!
//! On a Mac `launchd` starts it, not whoever asked for it. macOS counts what a
//! program starts as a part of that program: an engine started by Playdown
//! Desktop would use Desktop's permission for the person's folders, and lose it
//! when Desktop is closed. With `launchd` the engine is on its own from the
//! first moment, so it can go into Engine mode without a new start, which would
//! end every terminal.
//!
//! Elsewhere, and where `launchd` has no place for it (nobody is logged in at
//! the screen), it is a process with a session of its own.

use crate::home::{self, Home};
#[cfg(target_os = "macos")]
use crate::{life, port};
use std::io::{BufRead, BufReader};
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

/// An engine that was started, and has not yet said that it is ready.
pub enum Begun {
    Process(Child, Receiver<String>),
    #[cfg(target_os = "macos")]
    Job(mac::Job),
}

/// Start `program` with `args` for the engine in `home`. `demo`: a process of
/// ours, with our environment, which the demo takes its settings from.
pub fn start(home: &Home, program: &Path, args: &[&str], demo: bool) -> Result<Begun, String> {
    #[cfg(target_os = "macos")]
    if !demo {
        match mac::Job::start(home, program, args) {
            Ok(job) => return Ok(Begun::Job(job)),
            Err(why) => crate::log::note(home, &format!("[start] not with launchd: {why}")),
        }
    }
    let _ = demo;
    process(home, program, args).map_err(|e| format!("cannot start the engine: {e}"))
}

fn process(home: &Home, program: &Path, args: &[&str]) -> std::io::Result<Begun> {
    let mut command = Command::new(program);
    command
        .args(args)
        // The folder as it was found, whatever this process was started in.
        .env(home::ENV, home.dir())
        .current_dir(home.dir())
        .stdin(Stdio::null())
        // One line comes back on it: ready, or why not.
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    // A session of its own: closing the terminal, or Ctrl+C in it, is not
    // about the engine.
    // SAFETY: setsid is safe to call between fork and exec.
    unsafe {
        command.pre_exec(|| {
            if libc::setsid() == -1 {
                Err(std::io::Error::last_os_error())
            } else {
                Ok(())
            }
        });
    }
    let mut child = command.spawn()?;
    let stdout = child.stdout.take().expect("stdout is piped");
    let (tell, told) = mpsc::channel();
    std::thread::spawn(move || {
        let mut line = String::new();
        let _ = BufReader::new(stdout).read_line(&mut line);
        let _ = tell.send(line);
    });
    Ok(Begun::Process(child, told))
}

impl Begun {
    /// Its first line: that it is ready, or why it is not. Empty: it ended
    /// without a word. `None`: nothing came in time, and it was ended.
    pub fn answer(self, within: Duration) -> Option<String> {
        match self {
            Begun::Process(mut child, told) => {
                let line = told.recv_timeout(within).ok();
                if line.is_none() {
                    let _ = child.kill();
                }
                if line.as_deref().map(str::trim) != Some(crate::engine::READY) {
                    let _ = child.wait();
                }
                line.map(|line| line.trim().to_string())
            }
            #[cfg(target_os = "macos")]
            Begun::Job(job) => job.answer(within),
        }
    }
}

/// The engine's last act, while nobody else can start one yet: `launchd` is not
/// to keep a job for it.
pub fn leave(home: &Home) {
    #[cfg(target_os = "macos")]
    if let Ok(job) = mac::Job::of(home) {
        if job.pid() == Some(std::process::id()) {
            job.remove();
        }
    }
    let _ = home;
}

/// No engine runs in `home`: nothing of an earlier one is to stay with `launchd`.
pub fn forget(home: &Home) {
    #[cfg(target_os = "macos")]
    if let Ok(job) = mac::Job::of(home) {
        if job.is_known() {
            job.remove();
        }
    }
    let _ = home;
}

/// Whether the engine starts by itself after the person logged in to the
/// computer. `None`: it cannot, on this system.
pub fn at_login(home: &Home) -> Option<bool> {
    #[cfg(target_os = "macos")]
    return mac::Job::of(home).ok().map(|job| job.at_login().exists());
    #[cfg(not(target_os = "macos"))]
    {
        let _ = home;
        None
    }
}

/// Switch that on or off. On when it is on already: with the program as it is
/// called now, which an update may have moved.
pub fn set_at_login(home: &Home, on: bool) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    return mac::Job::of(home)?.set_at_login(home, on);
    #[cfg(not(target_os = "macos"))]
    {
        let _ = home;
        if on {
            Err("start at login is not there yet".into())
        } else {
            Ok(())
        }
    }
}

#[cfg(target_os = "macos")]
mod mac {
    use super::*;
    use crate::remote::devices::write_private;
    use std::path::PathBuf;
    use std::time::Instant;

    /// The engine of one folder, as `launchd` knows it.
    pub struct Job {
        label: String,
        /// Where the engine's first line goes.
        said: PathBuf,
        /// The person's home folder.
        person: PathBuf,
    }

    impl Job {
        pub fn of(home: &Home) -> Result<Job, String> {
            let dir = home.dir().as_os_str().as_encoded_bytes();
            let hash = ring::digest::digest(&ring::digest::SHA256, dir);
            let id: String = hash.as_ref()[..4]
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect();
            Ok(Job {
                // One for each folder: an engine that is tried out in another
                // one is not in the way of the person's own.
                label: format!("id.alamsyah.playdown.engine.{id}"),
                said: home.dir().join("start.out"),
                person: std::env::var_os("HOME")
                    .map(PathBuf::from)
                    .filter(|dir| dir.is_absolute())
                    .ok_or("HOME is not set")?,
            })
        }

        pub fn start(home: &Home, program: &Path, args: &[&str]) -> Result<Job, String> {
            let job = Job::of(home)?;
            let _ = std::fs::remove_file(&job.said);
            let file = home.dir().join("launchd.plist");
            write_private(&file, &job.plist(home, program, args, Some(&job.said))?)
                .map_err(|e| format!("cannot write {}: {e}", file.display()))?;
            // SAFETY: only reads this process's user.
            let screen = format!("gui/{}", unsafe { libc::getuid() });
            let file = file.display().to_string();
            let begin = || launchctl(&["bootstrap", &screen, &file]);
            if begin().is_ok() {
                return Ok(job);
            }
            // One that crashed is still known there, and so in the way.
            if !job.is_known() {
                return begin().map(|_| job);
            }
            job.remove();
            let end = Instant::now() + Duration::from_secs(5);
            loop {
                match begin() {
                    Ok(_) => return Ok(job),
                    Err(why) if Instant::now() > end => return Err(why),
                    Err(_) => std::thread::sleep(Duration::from_millis(100)),
                }
            }
        }

        pub fn answer(&self, within: Duration) -> Option<String> {
            let line = || {
                let text = std::fs::read_to_string(&self.said).unwrap_or_default();
                text.split_once('\n').map(|(line, _)| line.to_string())
            };
            let (begun, mut looked) = (Instant::now(), Instant::now());
            let answer = loop {
                if let Some(line) = line() {
                    break Some(line);
                }
                if begun.elapsed() > within {
                    self.remove();
                    break None;
                }
                // Asked now and then only: each time is a program that runs.
                if looked.elapsed() > Duration::from_secs(1) {
                    if self.pid().is_none() {
                        break Some(line().unwrap_or_default());
                    }
                    looked = Instant::now();
                }
                std::thread::sleep(Duration::from_millis(10));
            };
            let _ = std::fs::remove_file(&self.said);
            answer
        }

        pub fn is_known(&self) -> bool {
            launchctl(&["list", &self.label]).is_ok()
        }

        /// The process of the job, if it runs.
        pub fn pid(&self) -> Option<u32> {
            let said = launchctl(&["list", &self.label]).ok()?;
            let line = said
                .lines()
                .find_map(|l| l.trim().strip_prefix("\"PID\" = "))?;
            line.trim_end_matches(';').parse().ok()
        }

        /// Out of `launchd`; a process it still has is told to end.
        pub fn remove(&self) {
            let _ = launchctl(&["remove", &self.label]);
        }

        /// What `launchd` reads when the person logs in.
        pub fn at_login(&self) -> PathBuf {
            let name = format!("{}.plist", self.label);
            self.person.join("Library/LaunchAgents").join(name)
        }

        pub fn set_at_login(&self, home: &Home, on: bool) -> Result<(), String> {
            let file = self.at_login();
            let no = |e: std::io::Error| format!("cannot write {}: {e}", file.display());
            if !on {
                return match std::fs::remove_file(&file) {
                    Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(no(e)),
                    _ => Ok(()),
                };
            }
            let program = std::env::current_exe().map_err(no)?;
            let text = self.plist(home, &program, &["run"], None)?;
            if std::fs::read_to_string(&file).is_ok_and(|now| now == text) {
                return Ok(());
            }
            if let Some(dir) = file.parent() {
                std::fs::create_dir_all(dir).map_err(no)?;
            }
            write_private(&file, &text).map_err(no)
        }

        fn plist(
            &self,
            home: &Home,
            program: &Path,
            args: &[&str],
            said: Option<&Path>,
        ) -> Result<String, String> {
            let text = |path: &Path| {
                path.to_str()
                    .map(xml)
                    .ok_or(format!("{} is not UTF-8", path.display()))
            };
            let mut words = vec![text(program)?];
            words.extend(args.iter().map(|arg| xml(arg)));
            let words: String = words
                .iter()
                .map(|word| format!("    <string>{word}</string>\n"))
                .collect();
            // `launchd` gives a job the person's real home folder and shell,
            // and hardly anything else. A test has its own of these.
            let of_a_test = |name: &str| {
                let value = std::env::var(name).ok();
                value.filter(|_| cfg!(feature = "demo")).map(|v| xml(&v))
            };
            let mut env = vec![
                ("HOME", text(&self.person)?),
                (home::ENV, text(home.dir())?),
            ];
            let tests = ["SHELL", life::ALONE_ENV, port::PORT_ENV, port::TAILNET_ENV];
            env.extend(
                tests
                    .iter()
                    .filter_map(|name| Some((*name, of_a_test(name)?))),
            );
            let env: String = env
                .iter()
                .map(|(key, value)| format!("    <key>{key}</key><string>{value}</string>\n"))
                .collect();
            let said = match said {
                Some(path) => format!(
                    "  <key>StandardOutPath</key><string>{}</string>\n",
                    text(path)?
                ),
                None => String::new(),
            };
            // Interactive: without it the system slows a job down, and with it
            // every program in the engine's terminals.
            Ok(format!(
                r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key><string>{}</string>
  <key>ProgramArguments</key>
  <array>
{words}  </array>
  <key>EnvironmentVariables</key>
  <dict>
{env}  </dict>
  <key>WorkingDirectory</key><string>{}</string>
{said}  <key>RunAtLoad</key><true/>
  <key>ProcessType</key><string>Interactive</string>
</dict>
</plist>
"#,
                self.label,
                text(home.dir())?
            ))
        }
    }

    fn xml(text: &str) -> String {
        text.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
    }

    fn launchctl(args: &[&str]) -> Result<String, String> {
        let done = Command::new("/bin/launchctl")
            .args(args)
            .stdin(Stdio::null())
            .output()
            .map_err(|e| format!("launchctl: {e}"))?;
        if done.status.success() {
            return Ok(String::from_utf8_lossy(&done.stdout).into_owned());
        }
        let why = String::from_utf8_lossy(&done.stderr);
        Err(why.lines().next().unwrap_or("launchctl failed").to_string())
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn home(dir: &Path) -> Home {
            Home::choose(Some(dir.to_path_buf()), None, false).unwrap()
        }

        /// `plutil` reads what `launchd` will.
        #[test]
        fn launchd_gets_paths_as_they_are() {
            let dir = std::env::temp_dir().join(format!("pde & <launch> {}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir(&dir).unwrap();
            let home = home(&dir.join("engine"));
            let mut job = Job::of(&home).unwrap();
            job.person = dir.join("person");
            assert!(!job.at_login().exists());
            job.set_at_login(&home, true).unwrap();
            let file = job.at_login();
            assert!(file.starts_with(dir.join("person/Library/LaunchAgents")));
            let read = |key: &str| {
                let done = Command::new("/usr/bin/plutil")
                    .args(["-extract", key, "raw", "-o", "-"])
                    .arg(&file)
                    .output()
                    .unwrap();
                assert!(done.status.success(), "{key}: {done:?}");
                String::from_utf8(done.stdout).unwrap().trim().to_string()
            };
            assert_eq!(read("Label"), job.label);
            assert_eq!(read("RunAtLoad"), "true");
            assert_eq!(read("ProgramArguments"), "2");
            assert_eq!(read("ProgramArguments.1"), "run");
            assert_eq!(
                read("EnvironmentVariables.PLAYDOWN_ENGINE_HOME"),
                home.dir().to_str().unwrap()
            );
            job.set_at_login(&home, false).unwrap();
            job.set_at_login(&home, false).unwrap();
            assert!(!file.exists());
            std::fs::remove_dir_all(&dir).unwrap();
        }

        #[test]
        fn every_folder_has_a_job_of_its_own() {
            let label = |dir: &str| Job::of(&home(Path::new(dir))).unwrap().label;
            assert_eq!(label("/tmp/one"), label("/tmp/one"));
            assert_ne!(label("/tmp/one"), label("/tmp/two"));
        }
    }
}
