//! What calls of tools are shown with in a chat: a title, and what an edit changed.

use super::text::Limits;
use serde_json::Value;
use std::ops::Range;

/// The longest title that any client gets.
pub const TITLE: usize = 300;

/// `text || ""` of JavaScript.
pub fn text(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}

/// As JavaScript makes a text of anything. Lists and objects never get here in
/// what an agent says, so those are as JSON.
pub fn any_text(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

/// The path from the folder of the session on, when it is in there.
pub fn relative<'a>(path: &'a str, cwd: &str) -> &'a str {
    let cwd = cwd.strip_suffix('/').unwrap_or(cwd);
    let inside = |path: &'a str| path.strip_prefix(cwd)?.strip_prefix('/');
    // macOS says /private/tmp for /tmp.
    inside(path)
        .or_else(|| inside(path.strip_prefix("/private")?))
        .unwrap_or(path)
}

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Title {
    pub verb: String,
    pub detail: String,
}

pub fn line_of(text: &str) -> &str {
    text.split('\n').next().unwrap_or_default()
}

/// Unix milliseconds of a time like `2026-01-05T09:00:00.000Z`.
pub fn at(value: &Value) -> Option<u64> {
    let text = value.as_str()?.strip_suffix('Z')?;
    let (day, time) = text.split_once('T')?;
    let numbers =
        |text: &str, by| -> Option<Vec<i64>> { text.split(by).map(|n| n.parse().ok()).collect() };
    let (time, part) = time.split_once('.').unwrap_or((time, "0"));
    let [year, month, day] = numbers(day, '-')?.try_into().ok()?;
    let [hour, minute, second] = numbers(time, ':')?.try_into().ok()?;
    let ms: i64 = format!("{part:0<3}").get(..3)?.parse().ok()?;
    // The days since 1970, in years that begin in March.
    let (y, m) = if month > 2 {
        (year, month - 3)
    } else {
        (year - 1, month + 9)
    };
    let days = y * 365 + y / 4 - y / 100 + y / 400 + (m * 153 + 2) / 5 + day - 1 - 719_468;
    let seconds = ((days * 24 + hour) * 60 + minute) * 60 + second;
    u64::try_from(seconds * 1000 + ms).ok()
}

/// What an edit changed, as one text: a line begins with `+`, `-`, a space, or
/// `@` for the place of what follows.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Diff {
    text: String,
    lines: usize,
    /// Of the whole, or of a line.
    more: bool,
}

impl Diff {
    pub fn push(&mut self, sign: char, line: &str, limits: &Limits) {
        if self.lines == limits.diff_lines {
            self.more = true;
            return;
        }
        if self.lines > 0 {
            self.text.push('\n');
        }
        let kept = super::text::head(line, limits.diff_line);
        self.text.push(sign);
        self.text.push_str(kept);
        if kept.len() < line.len() {
            self.text.push('…');
            self.more = true;
        }
        self.lines += 1;
    }

    pub fn change(&mut self, old: &str, new: &str, limits: &Limits) {
        for (sign, text) in [('-', old), ('+', new)] {
            if !text.is_empty() {
                text.split('\n')
                    .for_each(|line| self.push(sign, line, limits));
            }
        }
    }

    /// A new file.
    pub fn of_new(text: &str, limits: &Limits) -> Diff {
        let mut diff = Diff::default();
        diff.change("", text.strip_suffix('\n').unwrap_or(text), limits);
        diff
    }

    /// For an agent that only says how a file was, and how it is.
    pub fn between(old: &str, new: &str, limits: &Limits) -> Diff {
        let lines = |text: &'_ str| -> Vec<_> { text.lines().map(String::from).collect() };
        let (a, b) = (lines(old), lines(new));
        let mut diff = Diff::default();
        let all = changes(&a, &b);
        let mut rest = &all[..];
        while let Some(first) = rest.first() {
            let near = |two: &[Lines; 2]| two[1].0.start - two[0].0.end <= 2 * AROUND;
            let many = 1 + rest.array_windows().take_while(|two| near(two)).count();
            let (these, others) = rest.split_at(many);
            rest = others;
            let last = &these[many - 1];
            let from = first.0.start.saturating_sub(AROUND);
            let until = (last.0.end + AROUND).min(a.len());
            let new_from = first.1.start - (first.0.start - from);
            let new_until = last.1.end + (until - last.0.end);
            let place = |from: usize, until: usize| {
                let many = until - from;
                format!("{},{many}", from + usize::from(many > 0))
            };
            let (was, is) = (place(from, until), place(new_from, new_until));
            diff.push('@', &format!("@@ -{was} +{is} @@"), limits);
            let mut push = |sign: char, lines: &[String]| {
                lines.iter().for_each(|line| diff.push(sign, line, limits));
            };
            let mut next = from;
            for (gone, come) in these {
                push(' ', &a[next..gone.start]);
                push('-', &a[gone.clone()]);
                push('+', &b[come.clone()]);
                next = gone.end;
            }
            push(' ', &a[next..until]);
        }
        diff
    }

    /// Each line with its sign.
    pub fn lines(&self) -> impl Iterator<Item = (&str, &str)> {
        let lines = (self.lines > 0).then(|| self.text.split('\n'));
        lines.into_iter().flatten().map(|line| line.split_at(1))
    }

    pub fn as_str(&self) -> &str {
        &self.text
    }

    pub fn is_empty(&self) -> bool {
        self.lines == 0
    }

    pub fn goes_on(&self) -> bool {
        self.more
    }

    pub fn bytes(&self) -> usize {
        self.text.capacity()
    }
}

/// Lines that are shown with a change, before and after it.
const AROUND: usize = 3;
/// So many changed lines are told from those that stayed. With more of them all
/// between the first and the last counts as changed.
const APART: usize = 500;
/// How much is compared for that, at most.
const LOOKS: usize = 20_000_000;

/// Lines of the old text, and what is there instead of them.
type Lines = (Range<usize>, Range<usize>);

fn changes(a: &[String], b: &[String]) -> Vec<Lines> {
    let same = |(a, b): &(&String, &String)| a == b;
    let head = a.iter().zip(b).take_while(same).count();
    let ends = a[head..].iter().rev().zip(b[head..].iter().rev());
    let tail = ends.take_while(same).count();
    let (a, b) = (&a[head..a.len() - tail], &b[head..b.len() - tail]);
    let stayed = stayed(a, b).unwrap_or_default();
    let mut all = Vec::new();
    let (mut i, mut j) = (0, 0);
    for (p, q) in stayed.into_iter().chain([(a.len(), b.len())]) {
        if i < p || j < q {
            all.push((head + i..head + p, head + j..head + q));
        }
        (i, j) = (p + 1, q + 1);
    }
    all
}

/// The lines that are in both, by their numbers: the way from one text to the other
/// with the fewest changes (E. Myers, "An O(ND) Difference Algorithm", 1986).
/// `None`: there are too many.
fn stayed(a: &[String], b: &[String]) -> Option<Vec<(usize, usize)>> {
    let most = APART.min(LOOKS / (a.len() + b.len() + 1)) as isize;
    let (n, m) = (a.len() as isize, b.len() as isize);
    let at = |k: isize| (k + most + 1) as usize;
    let down = |far: &dyn Fn(isize) -> isize, k: isize, d: isize| {
        k == -d || k != d && far(k - 1) < far(k + 1)
    };
    // How far it gets on each diagonal, and how that was before each change.
    let mut far = vec![0; at(most) + 2];
    let mut ways: Vec<Vec<isize>> = Vec::new();
    for d in 0..=most {
        ways.push(far[at(-d)..=at(d)].to_vec());
        for k in (-d..=d).step_by(2) {
            let mut x = match down(&|k| far[at(k)], k, d) {
                true => far[at(k + 1)],
                false => far[at(k - 1)] + 1,
            };
            while x < n && x - k < m && a[x as usize] == b[(x - k) as usize] {
                x += 1;
            }
            far[at(k)] = x;
            if k == n - m && x >= n {
                return Some(way_back(&ways, (n, m), &down));
            }
        }
    }
    None
}

/// Whether a way came down, from the diagonals beside it.
type Down<'a> = &'a dyn Fn(&dyn Fn(isize) -> isize, isize, isize) -> bool;

fn way_back(ways: &[Vec<isize>], end: (isize, isize), down: Down) -> Vec<(usize, usize)> {
    let (mut x, mut y) = end;
    let mut stayed = Vec::new();
    for (d, way) in ways.iter().enumerate().rev() {
        let d = d as isize;
        let far = |k: isize| way[(k + d) as usize];
        let k = x - y;
        let (from, before) = match d {
            0 => (0, 0),
            _ if down(&far, k, d) => (far(k + 1), k + 1),
            _ => (far(k - 1), k - 1),
        };
        while x > from && y > from - before {
            (x, y) = (x - 1, y - 1);
            stayed.push((x as usize, y as usize));
        }
        (x, y) = (from, from - before);
    }
    stayed.reverse();
    stayed
}

pub fn capital(word: &str) -> String {
    let mut letters = word.chars();
    let first = letters.next().map(|c| c.to_uppercase().to_string());
    first.unwrap_or_default() + letters.as_str()
}

/// The files that a message names in its last line ("Attached file: /a/b.pdf"),
/// and the message without it. Those are paths of this computer.
pub fn split_attached(message: &str) -> (&str, Vec<&str>) {
    let last = message.rfind('\n').map_or(0, |at| at + 1);
    let line = &message[last..];
    let found = line.match_indices("Attached file").find_map(|(at, word)| {
        let rest = &line[at + word.len()..];
        let rest = rest.strip_prefix('s').unwrap_or(rest).strip_prefix(": ")?;
        let good = rest.chars().next().is_some_and(|c| !c.is_whitespace());
        good.then_some((at, rest))
    });
    let Some((at, paths)) = found else {
        return (message, Vec::new());
    };
    let mut paths: Vec<&str> = paths.split(", ").collect();
    let whole = |path: &&str| {
        let drive = path.as_bytes();
        path.starts_with('/')
            || matches!(drive, [d, b':', b'/' | b'\\', ..] if d.is_ascii_alphabetic())
    };
    // From a phone, before 2.0: they are in a folder of that name.
    if !paths.iter().all(whole) {
        paths.retain(|path| path.contains("/playdown-uploads/"));
    }
    if paths.is_empty() {
        return (message, paths);
    }
    let body = &message[..last + at];
    let body = if at == 0 {
        body.trim_end_matches('\n')
    } else {
        body
    };
    (body, paths)
}

pub fn file_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn between(old: &str, new: &str) -> String {
        let diff = Diff::between(old, new, &super::super::text::LONG);
        diff.as_str().into()
    }

    #[test]
    fn only_what_has_changed_is_shown() {
        assert_eq!(between("a\nb\n", "a\nb\n"), "");
        assert_eq!(
            between("one\ntwo\nthree\n", "one\nTWO\nthree\n"),
            "@@@ -1,3 +1,3 @@\n one\n-two\n+TWO\n three"
        );
        assert_eq!(between("", "a\n"), "@@@ -0,0 +1,1 @@\n+a");
        assert_eq!(between("a", ""), "@@@ -1,1 +0,0 @@\n-a");
        let lines = |range: Range<u32>| -> Vec<String> { range.map(|n| n.to_string()).collect() };
        let old = lines(1..41);
        let mut new = old.clone();
        new[19] = "x".into();
        new.insert(22, "y".into());
        new.remove(2);
        assert_eq!(
            between(&old.join("\n"), &new.join("\n")),
            "@@@ -1,6 +1,5 @@\n 1\n 2\n-3\n 4\n 5\n 6\n\
             @@@ -17,9 +16,10 @@\n 17\n 18\n 19\n-20\n+x\n 21\n 22\n+y\n 23\n 24\n 25"
        );
    }

    #[test]
    fn what_is_shown_leads_from_one_text_to_the_other() {
        let mut seed = 7u32;
        let mut next = |most: u32| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (seed >> 16) % most
        };
        for _ in 0..500 {
            let mut text = |many: u32| -> Vec<String> {
                let many = next(many);
                (0..many).map(|_| next(5).to_string()).collect()
            };
            let (a, b) = (text(20), text(20));
            let (mut made, mut next) = (Vec::new(), 0);
            let all = changes(&a, &b);
            for (gone, come) in &all {
                made.extend_from_slice(&a[next..gone.start]);
                assert_eq!(made.len(), come.start, "{a:?} {b:?} {all:?}");
                made.extend_from_slice(&b[come.clone()]);
                next = gone.end;
            }
            made.extend_from_slice(&a[next..]);
            assert_eq!(made, b, "{a:?} {all:?}");
        }
    }

    #[test]
    fn two_texts_with_nothing_in_common_take_no_time() {
        let text =
            |sign: &str| -> String { (0..200_000).map(|n| format!("{sign}{n}\n")).collect() };
        let began = std::time::Instant::now();
        let diff = Diff::between(&text("a"), &text("b"), &super::super::text::LONG);
        assert!(diff.goes_on());
        assert!(began.elapsed() < std::time::Duration::from_secs(3));
    }

    #[test]
    fn a_message_is_split_from_its_files() {
        let split = |text: &'static str| split_attached(text);
        assert_eq!(
            split("Fix it\n\nAttached file: /a/b.pdf"),
            ("Fix it", vec!["/a/b.pdf"])
        );
        assert_eq!(
            split("Attached files: /a/b, /c/d"),
            ("", vec!["/a/b", "/c/d"])
        );
        assert_eq!(
            split("Attached file: see below"),
            ("Attached file: see below", vec![])
        );
        assert_eq!(
            split("Attached file: /a\nmore"),
            ("Attached file: /a\nmore", vec![])
        );
        assert_eq!(split("See Attached file: /a"), ("See ", vec!["/a"]));
        let mixed = "x\nAttached files: b.txt, /u/playdown-uploads/1/c.txt";
        assert_eq!(split(mixed), ("x", vec!["/u/playdown-uploads/1/c.txt"]));
        assert_eq!(file_name("C:\\a\\b.txt"), "b.txt");
    }
}
