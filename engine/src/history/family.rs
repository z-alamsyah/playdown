//! The processes of one session: the one it began with and all that came from it,
//! whoever their parent is by now. How much they work and take together, and what
//! part of that belongs to the programs that Claude Code runs.
//!
//! Between two looks many can come and go, as when something is built. What they
//! worked is not lost: the system adds it to the process that waited for their end.

use crate::procs::{self, Kin, Proc, Row};
use std::collections::HashMap;
use std::path::Path;
use std::time::Instant;

type Pid = libc::pid_t;

/// Whose a process is, within its session.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Part {
    /// The shell, and what the person runs in it.
    Own,
    Claude,
    /// A program that Claude Code runs, or one of these.
    Tool,
}

#[derive(Debug, Clone, Copy)]
struct One {
    /// Unix seconds. With the number it says which process it is.
    started: u64,
    parent: Pid,
    part: Part,
    /// `None`: someone else's, such as what `sudo` runs. Only that it is there
    /// is known.
    took: Option<Proc>,
}

/// All of them at one moment.
#[derive(Debug, Clone)]
pub struct Look {
    pub at: Instant,
    /// Unix seconds.
    clock: u64,
    all: HashMap<Pid, One>,
}

/// What they took between two looks.
#[derive(Debug, PartialEq)]
pub struct Used {
    /// In cores.
    pub cpu: f64,
    /// In bytes, at the second look.
    pub mem: u64,
    /// What of both belongs to programs that Claude Code runs. `None`: it does
    /// not run here.
    pub tools: Option<(f64, u64)>,
}

#[derive(Debug, Default, Clone)]
pub struct Family {
    pub last: Option<Look>,
    /// Which of them are Claude Code, by what they were called when that was
    /// looked up.
    known: HashMap<Pid, (u64, String, bool)>,
}

impl Family {
    /// Who is there now. `leader`: the process that the session began with, as
    /// long as that runs. `clock` is in Unix seconds.
    pub fn look(&mut self, everyone: &[Kin], leader: Option<Pid>, clock: u64) -> Look {
        let last = self.last.take();
        let before = |kin: &Kin| {
            let one = last.as_ref()?.all.get(&kin.who.0)?;
            (one.started == kin.who.1).then_some(one)
        };
        let mut below: HashMap<Pid, Vec<&Kin>> = HashMap::new();
        let mut waits: Vec<(&Kin, Option<Part>)> = Vec::new();
        for kin in everyone {
            below.entry(kin.parent).or_default().push(kin);
            // The one of a terminal has a session of the system for itself and its
            // programs, the one of a chat has not.
            let own = leader.is_some_and(|pid| [kin.session, kin.who.0].contains(&pid));
            if own || before(kin).is_some() {
                waits.push((kin, None));
            }
        }
        // Who started one says what it is: those come first.
        let first: Vec<Pid> = waits.iter().map(|(kin, _)| kin.who.0).collect();
        waits.retain(|(kin, _)| !first.contains(&kin.parent) || kin.parent == kin.who.0);
        let mut all = HashMap::new();
        while let Some((kin, parent)) = waits.pop() {
            let (pid, started) = kin.who;
            if all.contains_key(&pid) {
                continue;
            }
            let was = before(kin).map(|one| one.part);
            let part = match parent {
                Some(Part::Claude | Part::Tool) => Part::Tool,
                // What Claude Code let go of is still its work.
                None if was == Some(Part::Tool) => Part::Tool,
                _ if self.is_claude(pid, started, clock) => Part::Claude,
                _ => Part::Own,
            };
            let took = procs::one(pid).filter(|(who, _)| *who == kin.who);
            let one = One {
                started,
                parent: kin.parent,
                part,
                took: took.map(|(_, proc)| proc),
            };
            all.insert(pid, one);
            let children = below.get(&pid).into_iter().flatten();
            waits.extend(children.map(|kin| (*kin, Some(part))));
        }
        self.known.retain(|pid, _| all.contains_key(pid));
        self.last = last;
        Look {
            at: Instant::now(),
            clock,
            all,
        }
    }

    fn is_claude(&mut self, pid: Pid, started: u64, clock: u64) -> bool {
        let Some(name) = procs::short_name(pid) else {
            return false;
        };
        if let Some((of, before, is)) = self.known.get(&pid) {
            if (*of, before) == (started, &name) {
                return *is;
            }
        }
        let is = procs::args(pid).is_some_and(|args| is_claude(&args));
        // One that has only just begun may be about to turn into another program,
        // and that can have the same name.
        if is || started + 2 < clock {
            self.known.insert(pid, (started, name, is));
        }
        is
    }
}

/// Are these the words that Claude Code is started with? Alone, or by a program
/// that runs its script.
fn is_claude(args: &[String]) -> bool {
    let name = |at: usize| {
        let path = Path::new(args.get(at)?);
        path.file_name()?.to_str()
    };
    match name(0) {
        Some("claude") => true,
        Some("node" | "bun" | "deno") => {
            name(1) == Some("claude")
                || args
                    .get(1)
                    .is_some_and(|path| path.contains("/claude-code/"))
        }
        _ => false,
    }
}

/// Whether a process' own work counts, and that of those it started which ended.
type Counts = fn(Part) -> (bool, bool);

impl Look {
    /// Does Claude Code run in this session?
    pub fn has_claude(&self) -> bool {
        self.all.values().any(|one| one.part == Part::Claude)
    }

    pub fn since(&self, before: &Look) -> Used {
        let took = || self.all.values().filter_map(|one| Some((one, one.took?)));
        let tools = took().filter(|(one, _)| one.part == Part::Tool);
        let tools = tools.map(|(_, proc)| proc.mem).sum();
        Used {
            cpu: self.worked(before, |_| (true, true)),
            mem: took().map(|(_, proc)| proc.mem).sum(),
            tools: self.has_claude().then(|| {
                let counts: Counts = |part| match part {
                    Part::Own => (false, false),
                    Part::Claude => (false, true),
                    Part::Tool => (true, true),
                };
                (self.worked(before, counts), tools)
            }),
        }
    }

    /// Each of them, as a client gets it.
    pub fn rows(&self, before: &Look) -> Vec<Row> {
        let passed = self.at.duration_since(before.at).as_nanos() as f64;
        let row = |(pid, one): (&Pid, &One)| {
            let took = one.took?;
            let then = before.same(*pid, one).and_then(|one| one.took);
            let worked = |then: Proc| took.worked.saturating_sub(then.worked) as f64 / passed;
            Some(Row {
                who: (*pid, one.started),
                cpu: then.filter(|_| passed > 0.0).map(worked),
                mem: took.mem,
            })
        };
        self.all.iter().filter_map(row).collect()
    }

    fn same(&self, pid: Pid, one: &One) -> Option<&One> {
        let there = self.all.get(&pid)?;
        (there.started == one.started).then_some(there)
    }

    /// How many cores they kept busy since `before`.
    fn worked(&self, before: &Look, counts: Counts) -> f64 {
        let passed = self.at.duration_since(before.at).as_nanos() as f64;
        if passed <= 0.0 {
            return 0.0;
        }
        // Of those that have ended, what is known already. It is in the time of
        // whoever waited for their end now, and counts once. `None`: one of them
        // was someone else's, so how much of that time is new is not known.
        let mut known: HashMap<Pid, Option<u64>> = HashMap::new();
        for (pid, one) in &before.all {
            if self.same(*pid, one).is_some() {
                continue;
            }
            let Some(heir) = self.heir(before, one) else {
                continue;
            };
            let sum = known.entry(heir).or_insert(Some(0));
            *sum = sum
                .zip(one.took)
                .map(|(sum, took)| sum + took.worked + took.ended);
        }
        let worked = |(pid, one): (&Pid, &One)| {
            let (own, ended) = counts(one.part);
            let took = one.took?;
            let then = match before.same(*pid, one) {
                Some(then) => then.took?,
                None if one.started + 1 >= before.clock => Proc::default(),
                // It was there and could not be read: when it worked is not known.
                None => return None,
            };
            let mut sum = 0;
            if own {
                sum += took.worked.saturating_sub(then.worked);
            }
            // On a Mac this time begins anew when it turns into another program.
            let then = Some(then.ended).filter(|then| *then <= took.ended);
            let known = known.get(pid).copied().unwrap_or(Some(0));
            if let (true, Some(then), Some(known)) = (ended, then, known) {
                sum += (took.ended - then).saturating_sub(known);
            }
            Some(sum)
        };
        self.all.iter().filter_map(worked).sum::<u64>() as f64 / passed
    }

    /// Who waited for the end of `one`, which was there `before`: the one that
    /// started it, or, when that has ended too, the one that started that.
    fn heir(&self, before: &Look, one: &One) -> Option<Pid> {
        let mut at = one.parent;
        // As many steps as there can be.
        for _ in 0..before.all.len() {
            let parent = before.all.get(&at)?;
            if self.same(at, parent).is_some() {
                return Some(at);
            }
            at = parent.parent;
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::{Child, Command, Stdio};
    use std::time::Duration;

    const SECOND: u64 = 1_000_000_000;

    /// `(pid, parent, part, worked, ended)`, both in seconds. Worked `None`: someone else's.
    type Said = (Pid, Pid, Part, Option<u64>, u64);

    fn look(at: Instant, second: u64, all: &[Said]) -> Look {
        let one = |(pid, parent, part, worked, ended): &Said| {
            let took = worked.map(|worked| Proc {
                worked: worked * SECOND,
                ended: ended * SECOND,
                mem: 1000 + *pid as u64,
            });
            let one = One {
                started: if *pid < 100 { 5 } else { 1000 + *pid as u64 },
                parent: *parent,
                part: *part,
                took,
            };
            (*pid, one)
        };
        Look {
            at: at + Duration::from_secs(second),
            clock: 1000 + second,
            all: all.iter().map(one).collect(),
        }
    }

    #[test]
    fn what_came_and_went_in_between_counts_and_counts_once() {
        use Part::*;
        let at = Instant::now();
        let before = look(
            at,
            0,
            &[
                (1, 0, Own, Some(3), 40),
                (2, 1, Claude, Some(100), 50),
                (3, 2, Tool, Some(7), 0),
                (4, 3, Tool, Some(20), 5),
            ],
        );
        // 3 and what it ran ended after another second each. A new one is at
        // work, and one that nobody ever saw took 4 seconds.
        let now = look(
            at,
            10,
            &[
                (1, 0, Own, Some(3), 40),
                (2, 1, Claude, Some(102), 50 + 8 + 26 + 4),
                (105, 2, Tool, Some(6), 0),
            ],
        );
        let used = now.since(&before);
        assert_eq!(used.cpu, (2 + 2 + 4 + 6) as f64 / 10.0);
        assert_eq!(used.tools, Some((1.2, 1105)));
        assert_eq!(used.mem, 1001 + 1002 + 1105);
        // Nothing happened after that.
        let later = look(
            at,
            20,
            &[
                (1, 0, Own, Some(3), 40),
                (2, 1, Claude, Some(102), 88),
                (105, 2, Tool, Some(6), 0),
            ],
        );
        assert_eq!(later.since(&now).cpu, 0.0);
        assert_eq!(now.since(&now).cpu, 0.0, "no time has passed");
    }

    #[test]
    fn what_is_not_known_is_not_made_up() {
        use Part::*;
        let at = Instant::now();
        // With `sudo` ten minutes of work come to the shell at once.
        let before = look(at, 0, &[(1, 0, Own, Some(3), 0), (6, 1, Own, None, 0)]);
        let now = look(at, 5, &[(1, 0, Own, Some(4), 600)]);
        assert_eq!(now.since(&before).cpu, 0.2);
        // It could not be read before, and is not new.
        let before = look(at, 0, &[(1, 0, Own, Some(3), 0)]);
        let now = look(at, 5, &[(1, 0, Own, Some(3), 0), (7, 1, Own, Some(900), 0)]);
        assert_eq!(now.since(&before).cpu, 0.0);
        // It turned into another program, and what it had waited for is gone.
        let before = look(at, 0, &[(1, 0, Own, Some(3), 40)]);
        let now = look(at, 5, &[(1, 0, Own, Some(4), 2)]);
        assert_eq!(now.since(&before).cpu, 0.2);
        // Its parent never waited for it.
        let before = look(at, 0, &[(1, 0, Own, Some(3), 0), (8, 1, Own, Some(50), 0)]);
        let now = look(at, 5, &[(1, 0, Own, Some(4), 0)]);
        assert_eq!(now.since(&before).cpu, 0.2);
        assert_eq!(now.since(&before).tools, None);
    }

    #[test]
    fn claude_is_known_by_how_it_is_started() {
        let is = |args: &str| is_claude(&args.split(' ').map(String::from).collect::<Vec<_>>());
        for yes in [
            "claude",
            "/Users/me/.local/bin/claude --resume x",
            "node /opt/homebrew/bin/claude",
            "/usr/bin/node /usr/lib/node_modules/@anthropic-ai/claude-code/cli.js -p",
        ] {
            assert!(is(yes), "{yes}");
        }
        for no in [
            "",
            "vim claude",
            "zsh",
            "node server.js claude",
            "rg claude /claude-code/",
            "/opt/claude/bin/helper",
        ] {
            assert!(!is(no), "{no}");
        }
    }

    struct Ends(Child);

    impl Drop for Ends {
        fn drop(&mut self) {
            // SAFETY: a signal to the group that the test made.
            unsafe { libc::killpg(self.0.id() as Pid, libc::SIGKILL) };
            let _ = self.0.wait();
        }
    }

    fn shell(script: &str) -> Ends {
        use std::os::unix::process::CommandExt;
        let mut command = Command::new("/bin/sh");
        command.args(["-c", script]).stdin(Stdio::null());
        crate::proc::before_fork();
        // SAFETY: only this one call between the two.
        unsafe {
            command.pre_exec(|| match libc::setsid() {
                -1 => Err(std::io::Error::last_os_error()),
                _ => Ok(()),
            })
        };
        Ends(command.spawn().unwrap())
    }

    /// Until `is` says yes to who is there, for at most ten seconds.
    fn until(family: &mut Family, leader: Option<Pid>, is: impl Fn(&Look) -> bool) -> Look {
        for _ in 0..500 {
            let clock = crate::remote::devices::now();
            let look = family.look(&procs::kin(), leader, clock);
            if is(&look) {
                return look;
            }
            family.last = Some(look);
            std::thread::sleep(Duration::from_millis(20));
        }
        panic!("not in time: {:?}", family.last);
    }

    #[test]
    fn everything_a_session_began_is_in_it_and_stays_in_it() {
        // One in the background, whose parent ends, and one that ends at once
        // after half a second of work.
        let work = "i=0; while [ $i -lt 400000 ]; do i=$((i+1)); done";
        let child = shell(&format!("(sleep 60 &); sh -c '{work}'; sleep 61; true"));
        let leader = child.0.id() as Pid;
        let mut family = Family::default();
        let named = |look: &Look, word: &str| {
            let is =
                |pid: &&Pid| procs::args(**pid).is_some_and(|args| args.contains(&word.into()));
            look.all.keys().find(is).copied()
        };
        let first = until(&mut family, Some(leader), |look| {
            look.all.contains_key(&leader)
        });
        family.last = Some(first.clone());
        let done = until(&mut family, Some(leader), |look| {
            named(look, "60").is_some() && named(look, "61").is_some()
        });
        assert_eq!(done.all.len(), 3, "{done:?}");
        let used = done.since(&first);
        assert!(used.cpu > 0.05, "what has ended counts: {used:?}");
        assert!(used.mem > 100_000 && used.tools.is_none(), "{used:?}");
        // The shell ends. What it left behind has another parent.
        family.last = Some(done);
        // SAFETY: a signal to a child of the test.
        unsafe { libc::kill(leader, libc::SIGKILL) };
        let left = until(&mut family, None, |look| !look.all.contains_key(&leader));
        assert_eq!(left.all.len(), 2, "{left:?}");
        assert!(named(&left, "60").is_some());
    }

    #[test]
    fn what_claude_runs_is_told_apart() {
        let dir = std::env::temp_dir().join(format!("pde-family-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let claude = dir.join("claude");
        let _ = std::fs::remove_file(&claude);
        std::os::unix::fs::symlink("/bin/sh", &claude).unwrap();
        // `exec -a` is not in every shell: the link gives it its name.
        let tool = "sleep 62 & sleep 63 & wait";
        let child = shell(&format!(
            "{} -c '{tool}' & sleep 64 & wait",
            claude.display()
        ));
        let mut family = Family::default();
        let look = until(&mut family, Some(child.0.id() as Pid), |look| {
            look.has_claude() && look.all.len() == 5
        });
        let of = |part| look.all.values().filter(|one| one.part == part).count();
        assert_eq!((of(Part::Own), of(Part::Claude), of(Part::Tool)), (2, 1, 2));
        let (_, mem) = look.since(&look).tools.unwrap();
        assert!(mem > 0 && mem < look.since(&look).mem);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
