//! What calls of tools are shown with in a chat: a title, and what an edit changed.

use super::text::Limits;
use serde_json::Value;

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
