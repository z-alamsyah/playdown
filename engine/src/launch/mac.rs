//! The engine as a job of `launchd`.

use super::*;
use crate::remote::devices::write_private;
use std::time::Instant;

pub const AT_START: &str = "Start at login";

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
        Ok(Job {
            // One for each folder: an engine that is tried out in another
            // one is not in the way of the person's own.
            label: format!("id.alamsyah.playdown.engine.{}", id_of(home)),
            said: home.dir().join("start.out"),
            person: person()?,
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

    pub fn said(&self) -> &Path {
        &self.said
    }

    fn is_known(&self) -> bool {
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

    /// The engine's last act: `launchd` is not to keep a job for it.
    pub fn leave(&self) {
        if self.pid() == Some(std::process::id()) {
            self.remove();
        }
    }

    /// No engine runs any more: nothing of one is to stay.
    pub fn forget(&self) {
        if self.is_known() {
            self.remove();
        }
    }

    pub fn is_at_login(&self) -> Option<bool> {
        Some(self.at_login().exists())
    }

    /// What `launchd` reads when the person logs in.
    fn at_login(&self) -> PathBuf {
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
        let program = program().map_err(no)?;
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
        // `launchd` gives a job the person's real home folder and shell, and
        // hardly anything else.
        let mut env = vec![
            ("HOME", text(&self.person)?),
            (home::ENV, text(home.dir())?),
        ];
        env.extend(of_a_test().map(|(name, value)| (name, xml(&value))));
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
