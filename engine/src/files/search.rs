//! A text in all the files of a folder.

use super::{is_folder, tree::LEFT_OUT};
use regex_lite::{Regex, RegexBuilder};
use serde_json::{json, Value};
use std::fs;
use std::io::Read;
use std::path::Path;
use std::time::{Duration, Instant};

const FOUND: usize = 500;
const LARGEST: u64 = 1_500_000;
/// How much of a line is shown.
const SHOWN: usize = 200;
/// After this long, what was found so far is the answer.
const LONGEST: Duration = Duration::from_secs(20);
/// How large an expression may be, ready for use: about 600 letters. With the
/// largest, one line of `LARGEST` takes some 8 seconds.
const EXPRESSION: usize = 32 << 10;

/// What a line has to have in it, in upper or lower case.
pub enum What {
    Words(String),
    Expression(Regex),
}

impl What {
    pub fn words(words: &str) -> What {
        What::Words(words.to_lowercase())
    }

    pub fn expression(pattern: &str) -> Result<What, String> {
        RegexBuilder::new(pattern)
            .case_insensitive(true)
            .size_limit(EXPRESSION)
            .build()
            .map(What::Expression)
            .map_err(|e| format!("cannot search for this expression: {e}"))
    }

    fn is_blank(&self) -> bool {
        match self {
            What::Words(words) => words.trim().is_empty(),
            What::Expression(pattern) => pattern.as_str().trim().is_empty(),
        }
    }

    /// Whether it is worth looking at the lines of `text`.
    fn may_be_in(&self, text: &str) -> bool {
        match self {
            What::Words(_) => self.is_in(text),
            What::Expression(_) => true,
        }
    }

    fn is_in(&self, line: &str) -> bool {
        match self {
            What::Words(words) => line.to_lowercase().contains(words),
            What::Expression(pattern) => pattern.is_match(line),
        }
    }
}

/// The lines with `what` in them. `links`: also in what links lead to.
pub fn search(root: &Path, what: What, links: bool) -> Value {
    let mut search = Search {
        what,
        links,
        until: Instant::now() + LONGEST,
        text: String::new(),
        found: Vec::new(),
    };
    if !search.what.is_blank() {
        search.folder(root);
    }
    search.found.into()
}

struct Search {
    what: What,
    links: bool,
    until: Instant,
    /// For one file after the other.
    text: String,
    found: Vec<Value>,
}

impl Search {
    /// First the files in it, then its folders. `None`: that is enough.
    fn folder(&mut self, folder: &Path) -> Option<()> {
        let entries = fs::read_dir(folder).into_iter().flatten().flatten();
        let mut entries: Vec<_> = entries
            .filter(|entry| self.links || !entry.file_type().is_ok_and(|kind| kind.is_symlink()))
            .map(|entry| (is_folder(&entry), entry.file_name()))
            .collect();
        entries.sort_unstable();
        for (is_dir, name) in entries {
            let path = folder.join(&name);
            if !is_dir {
                self.file(&path)?;
            } else if !name.to_str().is_some_and(|name| LEFT_OUT.contains(&name)) {
                self.folder(&path)?;
            }
        }
        Some(())
    }

    fn file(&mut self, path: &Path) -> Option<()> {
        self.in_time()?;
        let small = |m: fs::Metadata| m.is_file() && m.len() <= LARGEST;
        if !fs::metadata(path).is_ok_and(small) {
            return Some(());
        }
        self.text.clear();
        let file = fs::File::open(path).map(|file| file.take(LARGEST));
        // One that is not a text has none.
        if file
            .and_then(|mut file| file.read_to_string(&mut self.text))
            .is_err()
            || !self.what.may_be_in(&self.text)
        {
            return Some(());
        }
        for (n, line) in self.text.lines().enumerate() {
            self.in_time()?;
            if self.what.is_in(line) {
                let text: String = line.trim().chars().take(SHOWN).collect();
                let path = path.to_string_lossy();
                self.found
                    .push(json!({ "path": path, "line": n, "text": text }));
                if self.found.len() == FOUND {
                    return None;
                }
            }
        }
        Some(())
    }

    fn in_time(&self) -> Option<()> {
        (Instant::now() <= self.until).then_some(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::Place;
    use super::*;

    fn search(root: &Path, words: &str, links: bool) -> Value {
        super::search(root, What::words(words), links)
    }

    #[test]
    fn a_text_is_found_in_every_file_that_is_one() {
        let place = Place::new("search");
        place.with("b.txt", "nothing\n  \u{c4}pfel UND Birnen  \r\nund\n");
        place.with("a/c.txt", format!("und{}", "\u{e4}".repeat(300)));
        place.with("a/bin", b"und \xff");
        place.with("a/large", "und ".repeat(400_000));
        place.with("target/x.txt", "und");
        std::os::unix::fs::symlink(place.0.join("b.txt"), place.0.join("z")).unwrap();
        let line = |file: &str, line: u64, text: &str| json!({ "path": place.0.join(file), "line": line, "text": text });
        let long = format!("und{}", "\u{e4}".repeat(197));
        let here = [
            line("b.txt", 1, "\u{c4}pfel UND Birnen"),
            line("b.txt", 2, "und"),
        ];
        let link = [line("z", 1, "\u{c4}pfel UND Birnen"), line("z", 2, "und")];
        let below = [line("a/c.txt", 0, &long)];
        assert_eq!(
            search(&place.0, "Und", true),
            json!([&here[..], &link, &below].concat())
        );
        assert_eq!(
            search(&place.0, "Und", false),
            json!([&here[..], &below].concat())
        );
        assert_eq!(search(&place.0, "\u{e4}PFEL u", false), json!(here[..1]));
        assert_eq!(search(&place.0, " ", true), json!([]));
        place.with("0.txt", "und\n".repeat(600));
        assert_eq!(search(&place.0, "und", true).as_array().unwrap().len(), 500);
    }

    #[test]
    fn an_expression_is_looked_for_in_each_line() {
        let place = Place::new("expression");
        let text = "  let a = 1;\r\nLET bc = 22;\n// let it be\n\u{c4}pfel\n";
        place.with("a.rs", text);
        let found = |pattern: &str| -> Vec<u64> {
            let what = What::expression(pattern).unwrap();
            let found = super::search(&place.0, what, false);
            let lines = found.as_array().unwrap().iter();
            lines.map(|line| line["line"].as_u64().unwrap()).collect()
        };
        assert_eq!(found(r"let \w+ = \d+;$"), [0, 1]);
        assert_eq!(found(r"^\s+let"), [0]);
        assert_eq!(found(r"= \d{2}|be$"), [1, 2]);
        assert_eq!(found(r"1;\s+let"), [] as [u64; 0], "never over two lines");
        assert_eq!(found(r"^.pfel$"), [3]);
        assert_eq!(found(" "), [] as [u64; 0]);
        // The same as words, it is something else.
        assert_eq!(search(&place.0, r"let \w+", false), json!([]));
    }

    #[test]
    fn what_is_no_expression_or_too_large_a_one_is_refused() {
        let no = |pattern: &str| What::expression(pattern).err().unwrap();
        let why = "cannot search for this expression: ";
        assert_eq!(
            no("a(b"),
            format!("{why}found open group without closing ')'")
        );
        assert_eq!(no("a(?=b)"), format!("{why}look-around is not supported"));
        assert_eq!(
            no(r"\w{5000}"),
            format!("{why}compiled regex exceeded size limit")
        );
        assert!(What::expression(&"word".repeat(150)).is_ok());
    }
}
