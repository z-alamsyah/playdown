//! The conversations of a folder, and what they are about: what a client shows
//! to choose one from. Each file is read once as a whole, and then only what was
//! added to it: a title can be anywhere in it.

use super::super::names::Names;
use super::super::text::clip;
use super::super::tools::text;
use super::{each_line, has, Disk};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::fs::{File, Metadata};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant, UNIX_EPOCH};

const FILES: usize = 200;
/// Files of which is remembered what is in them.
const REMEMBERED: usize = 2_000;
/// How long one search may read.
const SEARCH: Duration = Duration::from_secs(5);

/// The words of a text on one line.
fn one_line(text: &str, most: usize) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    let line = words.join(" ");
    match line.char_indices().nth(most) {
        Some((end, _)) => format!("{}…", &line[..end]),
        None => line,
    }
}

/// What Claude Code says about a conversation, in lines that it adds now and then.
#[derive(Clone, Default)]
struct About {
    title: Option<String>,
    /// The person has given it this one.
    custom: Option<String>,
    prompt: Option<String>,
}

impl About {
    /// The newest ones count.
    fn hear(&mut self, line: &[u8]) {
        let kinds = ["\"ai-title\"", "\"custom-title\"", "\"last-prompt\""];
        if !kinds.iter().any(|kind| has(line, kind)) {
            return;
        }
        let said: Value = serde_json::from_slice(line).unwrap_or_default();
        let (to, key) = match text(&said["type"]) {
            "ai-title" => (&mut self.title, "aiTitle"),
            "custom-title" => (&mut self.custom, "customTitle"),
            "last-prompt" => (&mut self.prompt, "lastPrompt"),
            _ => return,
        };
        if let Some(new) = said[key].as_str() {
            *to = Some(one_line(new, 160));
        }
    }

    /// The title that Claude Code gave it, or the person.
    fn name(&self) -> Option<&str> {
        let name = self.custom.as_deref().or(self.title.as_deref());
        name.filter(|name| !name.is_empty())
    }
}

/// What the person typed. Not what a command or Claude Code itself put there.
fn typed(said: &Value) -> Option<&str> {
    if said["isMeta"] == true {
        return None;
    }
    let content = &said["message"]["content"];
    let first = || {
        let blocks = content.as_array()?;
        let block = blocks.iter().find(|block| block["type"] == "text")?;
        block["text"].as_str()
    };
    let words = content.as_str().or_else(first)?;
    let own = words.starts_with('<') || words.starts_with("[Request interrupted");
    (!own && !words.trim().is_empty()).then_some(words)
}

#[derive(Clone, Default)]
struct Known {
    size: u64,
    modified: u64,
    about: About,
    /// Up to where the rest is of.
    upto: u64,
    first: Option<String>,
    count: u64,
    branch: Option<String>,
}

fn look(path: &Path, size: u64, modified: u64, before: Option<Known>) -> Option<Known> {
    if let Some(known) = &before {
        if known.size == size && known.modified == modified {
            return before;
        }
    }
    let known = before.filter(|known| known.upto <= size);
    let mut known = known.unwrap_or_default();
    (known.size, known.modified) = (size, modified);
    let mut file = File::open(path).ok()?;
    file.seek(SeekFrom::Start(known.upto)).ok()?;
    let rest = file.take(size - known.upto);
    known.upto += each_line(rest, |_, line| {
        known.about.hear(line);
        known.count_in(line);
        true
    });
    Some(known)
}

impl Known {
    fn title(&self) -> String {
        let title = self.about.name().or(self.first.as_deref());
        one_line(title.unwrap_or("Untitled session"), 120)
    }

    fn prompt(&self) -> &str {
        let prompt = self.about.prompt.as_deref().or(self.first.as_deref());
        prompt.unwrap_or_default()
    }

    fn count_in(&mut self, line: &[u8]) {
        const BRANCH: &[u8] = b"\"gitBranch\":\"";
        if let Some(at) = memchr::memmem::rfind(line, BRANCH) {
            let rest = &line[at + BRANCH.len()..];
            let end = memchr::memchr(b'"', rest).unwrap_or(0);
            let branch = std::str::from_utf8(&rest[..end]).unwrap_or_default();
            if !branch.contains('\\') {
                self.branch = (!branch.is_empty()).then(|| branch.into());
            }
        }
        let other = [
            "\"type\":\"tool_result\"",
            "\"isSidechain\":true",
            "\"isCompactSummary\":true",
            "\"isMeta\":true",
        ];
        if !has(line, "\"type\":\"user\"") || other.iter().any(|what| has(line, what)) {
            return;
        }
        let said: Value = serde_json::from_slice(line).unwrap_or_default();
        if let Some(words) = typed(&said).filter(|_| said["type"] == "user") {
            self.count += 1;
            if self.first.is_none() {
                self.first = Some(one_line(words, 160));
            }
        }
    }
}

/// What is searched for, whatever its case.
struct Needle {
    lower: String,
    /// As it is spelled in JSON: a line that does not have it need not be read.
    in_json: String,
}

impl Needle {
    fn new(find: &str) -> Needle {
        let lower = find.to_lowercase();
        let json = Value::from(lower.as_str()).to_string();
        let in_json = json[1..json.len() - 1].to_string();
        Needle { lower, in_json }
    }

    fn is_in(&self, words: &str) -> bool {
        contains(words, &self.lower)
    }

    /// In what the person or Claude said. Not in what tools did.
    fn is_in_file(&self, path: &Path, until: Instant) -> bool {
        let Ok(file) = File::open(path) else {
            return false;
        };
        let mut found = false;
        each_line(file, |_, line| {
            let line = String::from_utf8_lossy(line);
            let said = ["\"type\":\"user\"", "\"type\":\"assistant\""];
            if said.iter().any(|kind| line.contains(kind)) && contains(&line, &self.in_json) {
                let said: Value = serde_json::from_str(&line).unwrap_or_default();
                found = match text(&said["type"]) {
                    "user" => typed(&said).is_some_and(|words| self.is_in(words)),
                    "assistant" => {
                        let blocks = said["message"]["content"].as_array();
                        let mut texts = (blocks.into_iter().flatten())
                            .filter(|block| block["type"] == "text")
                            .map(|block| text(&block["text"]));
                        texts.any(|words| self.is_in(words))
                    }
                    _ => false,
                };
            }
            !found && Instant::now() < until
        });
        found
    }
}

fn contains(words: &str, lower: &str) -> bool {
    if lower.is_ascii() {
        let (words, lower) = (words.as_bytes(), lower.as_bytes());
        let Some(first) = lower.first() else {
            return true;
        };
        let begins = memchr::memchr2_iter(*first, first.to_ascii_uppercase(), words);
        let mut parts = begins.filter_map(|at| words.get(at..at + lower.len()));
        parts.any(|part| part.eq_ignore_ascii_case(lower))
    } else {
        words.to_lowercase().contains(lower)
    }
}

/// What a client asks of the list.
#[derive(Debug, Default)]
pub struct Find {
    pub words: Option<String>,
    /// The last one it has: when it was changed, and its ID.
    pub before: Option<(u64, Option<String>)>,
    pub most: usize,
}

#[derive(Default)]
pub struct List(Mutex<HashMap<PathBuf, Known>>);

impl List {
    fn look(&self, path: &Path, size: u64, modified: u64) -> Option<Known> {
        let before = self.0.lock().unwrap().get(path).cloned();
        let known = look(path, size, modified, before)?;
        let mut all = self.0.lock().unwrap();
        if all.len() >= REMEMBERED {
            all.clear();
        }
        all.insert(path.into(), known.clone());
        Some(known)
    }

    /// The title that Claude Code gave a conversation, or the person. It comes a
    /// moment after the first turn.
    pub fn title(&self, path: &Path) -> Option<String> {
        let (size, modified) = stamp(&path.metadata().ok()?)?;
        let known = self.look(path, size, modified)?;
        known.about.name().map(|name| one_line(name, 80))
    }

    /// The newest conversations of a folder. `open`: the chat that has one open.
    pub fn page(
        &self,
        disk: &Disk,
        cwd: &str,
        find: &Find,
        names: &Names,
        open: &dyn Fn(&str) -> Option<String>,
    ) -> Value {
        self.page_within(disk, cwd, find, names, open, SEARCH)
    }

    fn page_within(
        &self,
        disk: &Disk,
        cwd: &str,
        find: &Find,
        names: &Names,
        open: &dyn Fn(&str) -> Option<String>,
        within: Duration,
    ) -> Value {
        let until = Instant::now() + within;
        let mut files = files(&disk.of(cwd));
        files.retain(|(_, id, _, modified)| match &find.before {
            None => true,
            Some((before, None)) => modified < before,
            Some((before, Some(last))) => modified < before || modified == before && id > last,
        });
        let needle = find.words.as_deref().map(Needle::new);
        let (mut rows, mut looked) = (Vec::new(), 0);
        for (path, id, size, modified) in &files {
            if rows.len() >= find.most || needle.is_some() && Instant::now() > until {
                break;
            }
            looked += 1;
            let Some(known) = self.look(path, *size, *modified) else {
                continue;
            };
            let name = names.get(id);
            let (known_as, prompt) = (known.title(), known.prompt());
            let title = name.as_deref().unwrap_or(&known_as);
            if let Some(needle) = &needle {
                let first = known.first.as_deref().unwrap_or_default();
                let mut short = [title, &known_as, prompt, first].into_iter();
                if !short.any(|words| needle.is_in(words)) && !needle.is_in_file(path, until) {
                    continue;
                }
            }
            let mut row = json!({
                "id": id,
                "t": clip(title, 120),
                "p": clip(prompt, 160),
                "m": modified,
                "sz": size,
                "rid": open(id),
                "c": known.count,
            });
            if let Some(first) = &known.first {
                row["f"] = clip(first, 160).into();
            }
            if let Some(branch) = &known.branch {
                row["br"] = clip(branch, 120).into();
            }
            rows.push(row);
        }
        let more = looked < files.len();
        let mut page = json!({ "sessions": rows, "more": more });
        if let Some((_, id, _, modified)) = looked.checked_sub(1).map(|at| &files[at]) {
            if more {
                page["next"] = json!({ "m": modified, "id": id });
            }
        }
        page
    }
}

/// How large it is, and when it was changed, in Unix seconds.
fn stamp(meta: &Metadata) -> Option<(u64, u64)> {
    let modified = meta.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
    Some((meta.len(), modified.as_secs()))
}

/// The newest ones first: path, ID, size, and when it was changed.
fn files(folders: &[PathBuf]) -> Vec<(PathBuf, String, u64, u64)> {
    let files = folders
        .iter()
        .filter_map(|folder| std::fs::read_dir(folder).ok());
    let files = files.flatten().flatten().filter_map(|file| {
        let path = file.path();
        let id = path
            .file_name()?
            .to_str()?
            .strip_suffix(".jsonl")?
            .to_string();
        let (size, modified) = stamp(&file.metadata().ok()?).filter(|(size, _)| *size > 0)?;
        super::super::run::is_uuid(&id).then_some((path, id, size, modified))
    });
    let mut files: Vec<_> = files.collect();
    files.sort_by(|a, b| b.3.cmp(&a.3).then_with(|| a.1.cmp(&b.1)));
    files.dedup_by(|a, b| a.1 == b.1);
    files.truncate(FILES);
    files
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(kind: &str, words: Value) -> String {
        json!({ "type": kind, "gitBranch": "main", "message": { "content": words } }).to_string()
    }

    fn id(n: usize) -> String {
        format!("0000000{n}-1111-4111-8111-000000000000")
    }

    /// A folder with two conversations. The second one is newer.
    fn some(name: &str) -> (PathBuf, Disk, PathBuf) {
        let claude = crate::home::of_a_test(name);
        let folder = claude.join("projects/-w");
        std::fs::create_dir_all(&folder).unwrap();
        let first = [
            r#"{"type":"user","isMeta":true,"message":{"content":"meta"}}"#.to_string(),
            said("user", json!("<command-name>/model</command-name>")),
            said("user", json!("  fix the   login\nbutton ")),
            said(
                "user",
                json!([{ "type": "tool_result", "tool_use_id": "t", "content": "ok" }]),
            ),
            said(
                "assistant",
                json!([
                    { "type": "text", "text": "The \"Linker\" failed" },
                    { "type": "tool_use", "name": "Write", "input": { "content": "zebra" } },
                ]),
            ),
            said("user", json!("[Request interrupted by user]")),
            said("user", json!([{ "type": "text", "text": "and the tests" }])),
        ];
        std::fs::write(folder.join(id(1) + ".jsonl"), first.join("\n") + "\n").unwrap();
        let second = [
            said("user", json!("hello")),
            r#"{"type":"ai-title","aiTitle":"Old"}"#.into(),
            r#"{"type":"ai-title","aiTitle":"New"}"#.into(),
            r#"{"type":"last-prompt","lastPrompt":"do it"}"#.into(),
        ];
        std::fs::write(folder.join(id(2) + ".jsonl"), second.join("\n") + "\n").unwrap();
        let file = File::options()
            .write(true)
            .open(folder.join(id(2) + ".jsonl"));
        let later = std::time::SystemTime::now() + Duration::from_secs(100);
        file.unwrap().set_modified(later).unwrap();
        std::fs::write(folder.join("notes.jsonl"), "{}\n").unwrap();
        (claude.clone(), Disk::new(&claude), folder)
    }

    #[test]
    fn conversations_are_listed_and_searched() {
        let (claude, disk, folder) = some("chat-list");
        let (list, names) = (List::default(), Names::default());
        let open = |id: &str| id.starts_with("00000001").then(|| "c1".to_string());
        let page = |words: Option<&str>, before: Option<(u64, Option<String>)>, most: usize| {
            let words = words.map(str::to_string);
            let find = Find {
                words,
                before,
                most,
            };
            list.page(&disk, "/w", &find, &names, &open)
        };
        let ids = |page: &Value| -> Vec<String> {
            let rows = page["sessions"].as_array().unwrap().iter();
            rows.map(|row| row["id"].as_str().unwrap().to_string())
                .collect()
        };
        let all = page(None, None, 60);
        assert_eq!(ids(&all), [id(2), id(1)]);
        assert_eq!((&all["more"], all.get("next")), (&json!(false), None));
        let row = |n: usize| {
            let mut row = all["sessions"][n].clone();
            for key in ["m", "sz", "id"] {
                assert!(row.as_object_mut().unwrap().remove(key).is_some());
            }
            row
        };
        assert_eq!(
            row(0),
            json!({ "t": "New", "p": "do it", "rid": null, "c": 1, "f": "hello", "br": "main" })
        );
        let login = "fix the login button";
        assert_eq!(
            row(1),
            json!({ "t": login, "p": login, "rid": "c1", "c": 2, "f": login, "br": "main" })
        );

        let one = page(None, None, 1);
        assert_eq!((ids(&one), &one["more"]), (vec![id(2)], &json!(true)));
        let next = (
            one["next"]["m"].as_u64().unwrap(),
            one["next"]["id"].as_str().map(str::to_string),
        );
        assert_eq!(ids(&page(None, Some(next.clone()), 1)), [id(1)]);
        assert_eq!(ids(&page(None, Some((next.0, None)), 1)), [id(1)]);

        assert_eq!(ids(&page(Some("LOGIN"), None, 60)), [id(1)]);
        assert_eq!(ids(&page(Some("\"linker\""), None, 60)), [id(1)]);
        assert!(
            ids(&page(Some("zebra"), None, 60)).is_empty(),
            "a tool wrote that"
        );
        assert!(ids(&page(Some("gitBranch"), None, 60)).is_empty());

        // As the person calls it. What it is about is still found.
        names.set(&id(1), Some("Sign-in"), 1);
        assert_eq!(page(None, None, 60)["sessions"][1]["t"], "Sign-in");
        assert_eq!(ids(&page(Some("sign-in"), None, 60)), [id(1)]);
        assert_eq!(ids(&page(Some("login"), None, 60)), [id(1)]);

        // More is written: only that is read, but not a line without its end.
        let path = folder.join(id(1) + ".jsonl");
        let mut lines = std::fs::read_to_string(&path).unwrap();
        lines += &(said("user", json!("third")) + "\n{\"type\":\"user\",\"mess");
        std::fs::write(&path, &lines).unwrap();
        assert_eq!(page(None, None, 60)["sessions"][1]["c"], 3);
        let upto = list.0.lock().unwrap()[&path].upto;
        assert_eq!(upto, lines.rfind('\n').unwrap() as u64 + 1);
        std::fs::write(&path, said("user", json!("only one")) + "\n").unwrap();
        let now = page(None, None, 60);
        assert_eq!(
            (&now["sessions"][1]["c"], &now["sessions"][1]["f"]),
            (&json!(1), &json!("only one"))
        );
        std::fs::remove_dir_all(claude).unwrap();
    }

    #[test]
    fn the_newest_title_counts_and_the_persons_own_most() {
        let (claude, _, folder) = some("chat-title");
        let list = List::default();
        let title = |path: &Path| list.title(path);
        let path = folder.join(id(2) + ".jsonl");
        assert_eq!(title(&path).as_deref(), Some("New"));
        let mut lines = std::fs::read_to_string(&path).unwrap();
        // Far from the end, and from the beginning: also for one that reads it anew.
        let long = said("assistant", json!("x".repeat(400_000))) + "\n";
        lines = long.clone() + &lines + &long;
        std::fs::write(&path, &lines).unwrap();
        assert_eq!(List::default().title(&path).as_deref(), Some("New"));
        assert_eq!(title(&path).as_deref(), Some("New"));
        lines += "{\"type\":\"custom-title\",\"customTitle\":\"Mine\"}\n";
        std::fs::write(&path, &lines).unwrap();
        assert_eq!(title(&path).as_deref(), Some("Mine"));
        assert_eq!(title(&folder.join(id(1) + ".jsonl")), None);
        std::fs::remove_dir_all(claude).unwrap();
    }
}
