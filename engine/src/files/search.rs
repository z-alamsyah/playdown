//! A text in all the files of a folder.

use super::{is_folder, tree::LEFT_OUT};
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

/// The lines with `what` in them, in upper or lower case. `links`: also in what
/// links lead to.
pub fn search(root: &Path, what: &str, links: bool) -> Value {
    let mut search = Search {
        what: what.to_lowercase(),
        links,
        until: Instant::now() + LONGEST,
        text: String::new(),
        found: Vec::new(),
    };
    if !what.trim().is_empty() {
        search.folder(root);
    }
    search.found.into()
}

struct Search {
    what: String,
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
        if Instant::now() > self.until {
            return None;
        }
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
            || !self.text.to_lowercase().contains(&self.what)
        {
            return Some(());
        }
        for (n, line) in self.text.lines().enumerate() {
            if line.to_lowercase().contains(&self.what) {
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
}

#[cfg(test)]
mod tests {
    use super::super::tests::Place;
    use super::*;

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
}
