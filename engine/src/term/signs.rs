//! What the output of a terminal says about it: its title, whether the program
//! in it is at work, asks for something or is done, and how the last command
//! ended.
//!
//! The rules are those of Playdown's window before 2.0 (`terminal.svelte.ts`),
//! so a status means what it always did. `tests/status/` has terminals that were
//! played to that window, with what it made of them.

/// Agent-at-a-glance: a rush of output is work, a bell asks for a person, and
/// silence after work is done.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Status {
    #[default]
    Idle,
    Working,
    Blocked,
    Done,
}

impl Status {
    pub fn name(self) -> &'static str {
        match self {
            Status::Idle => "idle",
            Status::Working => "working",
            Status::Blocked => "blocked",
            Status::Done => "done",
        }
    }
}

/// Output this soon after a key is its echo, not work.
const ECHO: u64 = 400;
/// More than this in a second is work. A program that waits repaints a few
/// hundred bytes at most.
const RUSH: usize = 2000;
/// This keeps "working" alive: an agent that thinks says little.
const TRICKLE: usize = 128;
/// So many seconds with less than that, and the work is over.
const QUIET: u32 = 4;
/// This much, and what an agent waited for has come.
const RESUMED: usize = 512;
/// Characters in which "Waiting for 2 agents" is looked for.
const TAIL: usize = 240;

/// All times are milliseconds since the epoch.
#[derive(Default)]
pub struct Signs {
    text: Text,
    pub title: Option<String>,
    pub status: Status,
    /// How the last command ended; `None` while the next one runs.
    pub exit: Option<i32>,
    typed_at: u64,
    /// Output since the last `second`.
    burst: usize,
    quiet: u32,
    /// The agent said that it waits for others: that is work, however silent.
    waits: bool,
    tail: String,
}

impl Signs {
    /// `seen`: someone has the terminal on screen.
    pub fn output(&mut self, data: &[u8], now: u64, seen: bool) {
        if now.saturating_sub(self.typed_at) >= ECHO {
            self.burst += data.len();
        }
        let mut found = Vec::new();
        self.text.read(data, &mut found);
        self.tail += &String::from_utf8_lossy(&self.text.plain);
        self.text.plain.clear();
        if let Some((at, _)) = self.tail.char_indices().rev().nth(TAIL - 1) {
            self.tail.drain(..at);
        }
        if says_it_waits(&self.tail) {
            self.tail.clear();
            self.waits = true;
            self.status = Status::Working;
            self.quiet = 0;
        }
        for sign in found {
            match sign {
                Sign::Title(title) => {
                    let title = title.trim();
                    self.title = (!title.is_empty()).then(|| title.to_string());
                }
                // While it waits for others the bell says that its turn ended.
                Sign::Bell if self.waits => {}
                Sign::Bell => self.status = Status::Blocked,
                Sign::Started => self.exit = None,
                Sign::Ended(code) => {
                    self.exit = Some(code);
                    (self.waits, self.quiet, self.burst) = (false, 0, 0);
                    if matches!(self.status, Status::Working | Status::Blocked) {
                        self.status = over(seen);
                    }
                }
            }
        }
    }

    /// A person typed. What the terminal itself reports (the mouse, a cursor
    /// position that a program asked for) is not that.
    pub fn typed(&mut self, data: &[u8], now: u64) {
        if !is_a_person(data) {
            return;
        }
        self.typed_at = now;
        self.waits = false;
        if matches!(self.status, Status::Blocked | Status::Done) {
            self.status = Status::Idle;
        }
    }

    /// Once a second.
    pub fn second(&mut self, seen: bool) {
        let burst = std::mem::take(&mut self.burst);
        if self.waits {
            if burst < RESUMED {
                self.status = Status::Working;
                self.quiet = 0;
                return;
            }
            self.waits = false;
        }
        if self.status != Status::Blocked && burst > RUSH {
            self.status = Status::Working;
            self.quiet = 0;
        } else if self.status == Status::Working {
            self.quiet = if burst < TRICKLE { self.quiet + 1 } else { 0 };
            if self.quiet >= QUIET {
                self.status = over(seen);
                self.quiet = 0;
            }
        }
    }
}

/// Work that ended where nobody looked is "done", until someone answers it.
fn over(seen: bool) -> Status {
    if seen {
        Status::Idle
    } else {
        Status::Done
    }
}

fn is_a_person(data: &[u8]) -> bool {
    match data {
        [0x1b, b'[' | b'O', b'A'..=b'D' | b'H' | b'F'] => true,
        [0x1b, b'[' | b']' | b'O' | b'P', ..] => data.starts_with(b"\x1b[200~"),
        _ => true,
    }
}

/// "Waiting for 1 dynamic workflow to finish", "Running 3 agents...".
fn says_it_waits(text: &str) -> bool {
    let text = text.to_ascii_lowercase();
    ["waiting for ", "running "].iter().any(|begins| {
        text.match_indices(begins).any(|(at, _)| {
            let rest = &text[at + begins.len()..];
            let rest = rest.split('\n').next().unwrap_or_default();
            ["workflow", "subagent", "agent", "task"].iter().any(|who| {
                rest.find(who)
                    .is_some_and(|at| rest[..at].chars().count() <= 60)
            })
        })
    })
}

#[derive(Debug, PartialEq)]
enum Sign {
    Title(String),
    Bell,
    /// A command began, and how one ended (OSC 133, `shell/zshenv`).
    Started,
    Ended(i32),
}

/// The longest title or mark that is read.
const SAID_MOST: usize = 4096;

/// Tells the text of a terminal from what is said to the terminal.
#[derive(Default)]
struct Text {
    at: At,
    /// What an OSC has said so far.
    said: Vec<u8>,
    /// The text itself, for whoever takes it away.
    plain: Vec<u8>,
}

#[derive(Default, Clone, Copy, PartialEq)]
enum At {
    #[default]
    Text,
    Escape,
    /// `ESC [ ...`: until its last letter.
    Csi,
    /// `ESC ] ...`: until BEL or `ESC \`.
    Osc,
    /// Any other text for the terminal: until `ESC \`.
    Other,
    /// `ESC` inside one of these; `true`: an OSC.
    Closing(bool),
}

impl Text {
    fn read(&mut self, data: &[u8], found: &mut Vec<Sign>) {
        for &b in data {
            self.at = match (self.at, b) {
                (At::Closing(osc), b'\\') => {
                    if osc {
                        self.ends(found);
                    }
                    At::Text
                }
                // Another sequence begins, and that also ends the one before.
                (At::Closing(osc), _) => {
                    if osc {
                        self.ends(found);
                    }
                    self.after_escape(b)
                }
                (At::Osc, 0x07) => {
                    self.ends(found);
                    At::Text
                }
                (At::Osc, 0x1b) => At::Closing(true),
                (At::Other, 0x1b) => At::Closing(false),
                // Cancelled.
                (At::Osc | At::Other | At::Csi | At::Escape, 0x18 | 0x1a) => At::Text,
                // Not a part of what is said.
                (At::Osc, 0x00..=0x1f) => At::Osc,
                (At::Osc, _) => {
                    if self.said.len() <= SAID_MOST {
                        self.said.push(b);
                    }
                    At::Osc
                }
                (At::Other, _) => At::Other,
                (_, 0x1b) => At::Escape,
                (at, 0x07) => {
                    found.push(Sign::Bell);
                    at
                }
                (At::Escape, _) => self.after_escape(b),
                (At::Csi, 0x40..=0x7e) => At::Text,
                (At::Csi, _) => At::Csi,
                (At::Text, _) => {
                    self.plain.push(b);
                    At::Text
                }
            };
        }
    }

    fn after_escape(&mut self, b: u8) -> At {
        match b {
            b'[' => At::Csi,
            b']' => {
                self.said.clear();
                At::Osc
            }
            b'P' | b'X' | b'^' | b'_' => At::Other,
            0x1b => At::Escape,
            // `ESC ( B`: one more follows.
            0x20..=0x2f => At::Escape,
            _ => At::Text,
        }
    }

    fn ends(&mut self, found: &mut Vec<Sign>) {
        let said = std::mem::take(&mut self.said);
        if said.len() > SAID_MOST {
            return;
        }
        let said = String::from_utf8_lossy(&said);
        let (what, rest) = said.split_once(';').unwrap_or((&said, ""));
        match (what, rest.as_bytes()) {
            ("0" | "2", _) => found.push(Sign::Title(rest.to_string())),
            ("133", b"C") => found.push(Sign::Started),
            ("133", [b'D', ..]) => {
                let code = rest.split(';').nth(1).unwrap_or("0");
                found.push(Sign::Ended(code.trim().parse().unwrap_or(0)));
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn signs(chunks: &[&[u8]]) -> (Vec<Sign>, String) {
        let (mut text, mut found) = (Text::default(), Vec::new());
        for chunk in chunks {
            text.read(chunk, &mut found);
        }
        (found, String::from_utf8_lossy(&text.plain).into_owned())
    }

    #[test]
    fn a_bell_is_only_one_outside_of_what_is_said_to_the_terminal() {
        let (found, plain) = signs(&[b"a\x1b]0;one\x07b\x07c\x1b]2;tw", b"o\x1b\\d"]);
        assert_eq!(
            found,
            [
                Sign::Title("one".into()),
                Sign::Bell,
                Sign::Title("two".into())
            ]
        );
        assert_eq!(plain, "abcd");
        // Inside a picture or a tmux message, and in a sequence that is cut in
        // every place.
        assert!(signs(&[b"\x1bPq\x07\x07\x1b\\"]).0.is_empty());
        let whole = b"x\x1b[1;31my\x1b]133;D;2\x07\x1b(Bz\x1b[?25l\x07";
        let one_by_one: Vec<&[u8]> = whole.chunks(1).collect();
        assert_eq!(signs(&one_by_one), signs(&[whole]));
        assert_eq!(
            signs(&[whole]),
            (vec![Sign::Ended(2), Sign::Bell], "xyz".into())
        );
    }

    #[test]
    fn what_never_ends_takes_no_more_room() {
        let long = [b"\x1b]0;".as_slice(), &vec![b'x'; 100_000]].concat();
        let (mut text, mut found) = (Text::default(), Vec::new());
        text.read(&long, &mut found);
        assert!(text.said.len() <= SAID_MOST + 1);
        text.read(b"\x07and on\x07", &mut found);
        assert_eq!(found, [Sign::Bell], "too long a title is none");
        text.read(b"\x1b]0;cancelled\x18\x07", &mut found);
        assert_eq!(found, [Sign::Bell, Sign::Bell]);
    }

    #[test]
    fn work_begins_with_a_rush_and_ends_in_silence() {
        for (seen, end) in [(true, Status::Idle), (false, Status::Done)] {
            let mut s = Signs::default();
            s.output(&[b'x'; 500], 10_000, seen);
            s.second(seen);
            assert_eq!(s.status, Status::Idle, "a repaint");
            s.output(&[b'x'; 2001], 11_000, seen);
            s.second(seen);
            assert_eq!(s.status, Status::Working);
            for _ in 0..3 {
                s.second(seen);
            }
            s.output(&[b'x'; 128], 15_000, seen);
            for _ in 0..4 {
                assert_eq!(s.status, Status::Working);
                s.second(seen);
            }
            assert_eq!(s.status, Status::Working);
            s.second(seen);
            assert_eq!(s.status, end);
        }
    }

    #[test]
    fn a_person_answers_and_a_report_does_not() {
        let mut s = Signs::default();
        for report in [
            b"\x1b[<0;10;10M".as_slice(),
            b"\x1b[I",
            b"\x1b[12;40R",
            b"\x1b]11;rgb:0/0/0\x1b\\",
            b"\x1bP1+r\x1b\\",
        ] {
            s.output(b"\x07", 1_000, true);
            s.typed(report, 2_000);
            assert_eq!(s.status, Status::Blocked, "{report:?}");
        }
        for key in [
            b"y".as_slice(),
            b"\r",
            b"\x03",
            b"\x1b",
            b"\x1b[A",
            b"\x1bOB",
            b"\x1bb",
            b"\x1b[200~pasted\x1b[201~",
        ] {
            s.output(b"\x07", 3_000, true);
            s.typed(key, 4_000);
            assert_eq!(s.status, Status::Idle, "{key:?}");
        }
        // What the shell writes back is no work.
        s.output(&[b'x'; 3000], 4_399, true);
        s.second(true);
        assert_eq!(s.status, Status::Idle);
    }

    #[test]
    fn an_agent_that_waits_for_others_is_at_work() {
        for said in [
            "Waiting for 1 dynamic workflow to finish",
            "Running 3 agents...",
            "running background tasks",
        ] {
            let mut s = Signs::default();
            let (a, b) = said.as_bytes().split_at(9);
            s.output(a, 1_000, false);
            s.output(b, 1_001, false);
            s.output(b"\x07", 1_002, false);
            for _ in 0..20 {
                s.second(false);
                assert_eq!(s.status, Status::Working, "{said}");
            }
            s.output(&[b'.'; 600], 30_000, false);
            for _ in 0..5 {
                s.second(false);
            }
            assert_eq!(s.status, Status::Done);
        }
        for other in [
            "waiting for the\nagent",
            "running",
            "Waiting for a very long time, so long that it is about nothing at all any more: agents",
        ] {
            assert!(!says_it_waits(other), "{other}");
        }
    }

    /// `"${x*3000}"` is 3000 times x.
    fn long(text: &str) -> String {
        let mut parts = text.split("${");
        let mut out = parts.next().unwrap().to_string();
        for part in parts {
            let (x, rest) = part.split_once('*').unwrap();
            let (times, rest) = rest.split_once('}').unwrap();
            out += &x.repeat(times.parse().unwrap());
            out += rest;
        }
        out
    }

    #[test]
    fn it_says_what_the_window_said() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/status");
        let mut played = 0;
        for file in std::fs::read_dir(dir).unwrap() {
            let file = file.unwrap().path();
            let (mut s, mut now, mut seen) = (Signs::default(), 1_000_000, true);
            let mut is = String::new();
            let all = std::fs::read_to_string(&file).unwrap();
            let mut lines = all.lines().enumerate().peekable();
            while let Some((at, line)) = lines.next() {
                let (what, arg) = line.split_once(' ').unwrap_or((line, ""));
                let text = || long(&serde_json::from_str::<String>(arg).unwrap());
                match what {
                    "after" => {
                        let end = now + arg.parse::<u64>().unwrap();
                        while now / 1000 < end / 1000 {
                            now = (now / 1000 + 1) * 1000;
                            s.second(seen);
                        }
                        now = end;
                    }
                    "output" => s.output(text().as_bytes(), now, seen),
                    "bytes" => {
                        let byte = |at| u8::from_str_radix(&arg[at..at + 2], 16).unwrap();
                        let bytes: Vec<u8> = (0..arg.len()).step_by(2).map(byte).collect();
                        s.output(&bytes, now, seen);
                    }
                    "typed" => s.typed(text().as_bytes(), now),
                    "shown" | "hidden" => seen = what == "shown",
                    "is" => is = arg.to_string(),
                    _ => continue,
                }
                // What changed is written below the line that changed it.
                if lines
                    .peek()
                    .is_some_and(|(_, next)| next.starts_with("is "))
                {
                    continue;
                }
                let mut now_is = serde_json::json!({ "status": s.status.name() });
                if let Some(title) = &s.title {
                    now_is["title"] = title.as_str().into();
                }
                if let Some(exit) = s.exit {
                    now_is["exit"] = exit.into();
                }
                let expected: serde_json::Value = serde_json::from_str(&is).unwrap();
                assert_eq!(now_is, expected, "{}:{}", file.display(), at + 1);
                played += 1;
            }
        }
        assert!(played > 700, "only {played}");
    }

    #[test]
    fn a_command_ends_with_its_code() {
        let mut s = Signs::default();
        s.output(b"\x1b]133;C\x07", 1_000, false);
        s.output(&[b'x'; 3000], 2_000, false);
        s.second(false);
        assert_eq!((s.status, s.exit), (Status::Working, None));
        s.output(b"\x1b]133;D;130\x07", 3_000, false);
        assert_eq!((s.status, s.exit), (Status::Done, Some(130)));
        s.output(b"\x1b]133;C\x07", 4_000, false);
        assert_eq!(s.exit, None);
        s.output(b"\x1b]133;D\x07", 4_000, false);
        assert_eq!(s.exit, Some(0));
    }
}
