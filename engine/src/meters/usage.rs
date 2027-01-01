//! How many tokens the sessions of Claude Code took, from what it leaves on
//! disk: one file for each session, `<its folder>/projects/<folder>/<id>.jsonl`.
//!
//! Claude Code calls that format its own, so nothing in it is counted on: what is
//! missing is `null`, a line that cannot be read is passed over. Only numbers and
//! the name of the model are kept, never a word of the conversation. Of a file
//! that has grown only what is new is read.

use super::epoch;
use memchr::{memchr, memmem};
use serde_json::{json, Value};
use std::collections::{HashMap, VecDeque};
use std::fs::{self, File, Metadata};
use std::hash::{BuildHasher, RandomState};
use std::io::{self, Read, Seek, SeekFrom};
use std::ops::{AddAssign, SubAssign};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// Sessions where nothing happened for longer are not shown.
const RECENT: Duration = Duration::from_secs(6 * 3600);
const PER_FOLDER: usize = 4;
pub const MOST_FOLDERS: usize = 16;
/// Of how many files it is kept how far they were read.
const MOST_FILES: usize = 32;
/// A longer line is something that was pasted, not a count.
const LONGEST: usize = 2 << 20;
/// The most that is read of a file at a time. A huge one is caught up with
/// over a few answers.
const AT_A_TIME: u64 = 64 << 20;
const PIECE: usize = 64 * 1024;
/// Claude Code writes a line for each part of a reply, all with the same count.
/// Of so many replies it is known what was counted.
const REPLIES: usize = 256;
/// It shortens the names of longer folders, and adds something that cannot be
/// worked out.
const LONGEST_NAME: usize = 200;

#[derive(Debug, Default, Clone, Copy, PartialEq)]
struct Tokens {
    input: u64,
    output: u64,
    cache_read: u64,
    cache_write: u64,
}

impl AddAssign for Tokens {
    fn add_assign(&mut self, more: Tokens) {
        self.input += more.input;
        self.output += more.output;
        self.cache_read += more.cache_read;
        self.cache_write += more.cache_write;
    }
}

impl SubAssign for Tokens {
    fn sub_assign(&mut self, less: Tokens) {
        self.input -= less.input;
        self.output -= less.output;
        self.cache_read -= less.cache_read;
        self.cache_write -= less.cache_write;
    }
}

/// What the lines of one file come to.
#[derive(Default)]
struct Count {
    all: Tokens,
    replies: VecDeque<(u64, Tokens)>,
    model: Option<String>,
    context: Option<u64>,
    cost: Option<f64>,
    /// A limit that stopped the last reply: which one, and until when.
    limit: Option<(String, u64)>,
    keys: RandomState,
}

impl Count {
    fn line(&mut self, line: &[u8]) {
        // Most lines are what tools said, and are not even looked into.
        let has = |what: &str| memmem::find(line, what.as_bytes()).is_some();
        if !has(r#""type":"assistant""#) && !has(r#""type":"cost-state""#) {
            return;
        }
        let Ok(line) = serde_json::from_slice::<Value>(line) else {
            return;
        };
        match line["type"].as_str() {
            Some("assistant") => self.reply(&line),
            Some("cost-state") => {
                let cost = line["totalCostUSD"].as_f64().filter(|cost| *cost >= 0.0);
                self.cost = cost.or(self.cost);
            }
            _ => {}
        }
    }

    fn reply(&mut self, line: &Value) {
        let quota = &line["quotaLimits"];
        if quota.is_object() {
            let until = quota["resetsAt"].as_u64();
            let until = until.filter(|_| quota["status"] == "rejected");
            let kind = quota["rateLimitType"].as_str().unwrap_or_default();
            self.limit = until.map(|until| (kind.to_string(), until));
        }
        let message = &line["message"];
        // One in <> is of a reply that Claude Code made up itself, such as an
        // error.
        let model = message["model"].as_str();
        let model = model.filter(|model| !model.is_empty() && *model != "<synthetic>");
        let (Some(model), usage @ Value::Object(_)) = (model, &message["usage"]) else {
            return;
        };
        let of = |name: &str| usage[name].as_u64().unwrap_or(0).min(1 << 40);
        let tokens = Tokens {
            input: of("input_tokens"),
            output: of("output_tokens"),
            cache_read: of("cache_read_input_tokens"),
            cache_write: of("cache_creation_input_tokens"),
        };
        if let Some(id) = message["id"].as_str().filter(|id| !id.is_empty()) {
            let key = self.keys.hash_one((id, line["requestId"].as_str()));
            // The later line of a reply counts, not both.
            if let Some(at) = self.replies.iter().position(|(known, _)| *known == key) {
                if let Some((_, before)) = self.replies.remove(at) {
                    self.all -= before;
                }
            }
            self.replies.push_back((key, tokens));
            if self.replies.len() > REPLIES {
                self.replies.pop_front();
            }
        }
        self.all += tokens;
        // A reply after one that was refused: the limit is over, or was that of
        // another model.
        if !quota.is_object() {
            self.limit = None;
        }
        // What a subagent takes counts, but it has a context of its own.
        if line["isSidechain"] != true {
            if self.model.as_deref() != Some(model) {
                self.model = Some(model.chars().take(100).collect());
            }
            self.context = Some(tokens.input + tokens.cache_read + tokens.cache_write);
        }
    }

    fn limit(&self, now: u64) -> Value {
        match &self.limit {
            Some((kind, until)) if *until > now => json!({ "kind": kind, "resets_at": until }),
            _ => Value::Null,
        }
    }
}

/// A file, and how far it was read.
#[derive(Default)]
struct Read1 {
    /// Which file it was: another can have its name now.
    file: u64,
    at: u64,
    /// In the middle of a line that is too long.
    skipping: bool,
    count: Count,
}

impl Read1 {
    /// Take in what is new. One that is shorter than it was, or another file, is
    /// read from its beginning.
    fn go_on(&mut self, path: &Path, now: &Metadata) -> io::Result<()> {
        if now.len() < self.at || now.ino() != self.file {
            *self = Read1 {
                file: now.ino(),
                ..Read1::default()
            };
        }
        if now.len() == self.at {
            return Ok(());
        }
        let mut file = File::open(path)?;
        file.seek(SeekFrom::Start(self.at))?;
        let mut left = file.take((now.len() - self.at).min(AT_A_TIME));
        let mut piece = vec![0; PIECE];
        // The beginning of a line that is not all there yet.
        let mut begun = Vec::new();
        loop {
            let read = left.read(&mut piece)?;
            if read == 0 {
                break;
            }
            self.at += read as u64;
            self.take(&piece[..read], &mut begun);
        }
        // It is read again when there is more of it.
        self.at -= begun.len() as u64;
        Ok(())
    }

    fn take(&mut self, mut piece: &[u8], begun: &mut Vec<u8>) {
        while let Some(end) = memchr(b'\n', piece) {
            let line = &piece[..end];
            if self.skipping {
                self.skipping = false;
            } else if begun.is_empty() {
                self.count.line(line);
            } else {
                begun.extend_from_slice(line);
                self.count.line(begun);
                begun.clear();
            }
            piece = &piece[end + 1..];
        }
        if !self.skipping {
            begun.extend_from_slice(piece);
            if begun.len() > LONGEST {
                *begun = Vec::new();
                self.skipping = true;
            }
        }
    }
}

#[derive(Default)]
pub struct Usage {
    files: HashMap<PathBuf, Read1>,
}

impl Usage {
    /// The last sessions in each of these folders. `projects`: where Claude Code
    /// has them.
    pub fn of(&mut self, projects: &Path, folders: &[String]) -> Value {
        let now = SystemTime::now();
        let mut rows = Vec::new();
        let mut used = Vec::new();
        for (at, folder) in folders.iter().enumerate() {
            if !folder.starts_with('/') || folders[..at].contains(folder) {
                continue;
            }
            let name = project(folder);
            if name.len() > LONGEST_NAME {
                continue;
            }
            for (path, meta) in recent(&projects.join(name), now) {
                let read = self.files.entry(path.clone()).or_default();
                if read.go_on(&path, &meta).is_ok() {
                    rows.push(row(&path, folder, &meta, &read.count, epoch(now)));
                }
                used.push(path);
            }
        }
        if self.files.len() > MOST_FILES {
            self.files.retain(|path, _| used.contains(path));
        }
        rows.into()
    }
}

fn row(path: &Path, folder: &str, meta: &Metadata, count: &Count, now: u64) -> Value {
    json!({
        "session_id": path.file_stem().unwrap_or_default().to_string_lossy(),
        "cwd": folder,
        "model": count.model,
        "context_tokens": count.context,
        "input": count.all.input,
        "output": count.all.output,
        "cache_read": count.all.cache_read,
        "cache_write": count.all.cache_write,
        "cost_usd": count.cost,
        "limit": count.limit(now),
        "last_activity": meta.modified().ok().map(epoch),
    })
}

/// What Claude Code calls the folder with the sessions of `folder`.
pub fn project(folder: &str) -> String {
    let folder = folder.trim_end_matches('/').chars();
    folder
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect()
}

/// The newest files of sessions in there.
fn recent(folder: &Path, now: SystemTime) -> Vec<(PathBuf, Metadata)> {
    let Ok(entries) = fs::read_dir(folder) else {
        return Vec::new();
    };
    let old = |at: SystemTime| now.duration_since(at).is_ok_and(|ago| ago > RECENT);
    let mut files: Vec<(SystemTime, PathBuf, Metadata)> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|end| end == "jsonl"))
        .filter_map(|path| {
            let meta = fs::metadata(&path).ok().filter(Metadata::is_file)?;
            let at = meta.modified().ok().filter(|at| !old(*at))?;
            Some((at, path, meta))
        })
        .collect();
    files.sort_by_key(|file| std::cmp::Reverse(file.0));
    files.truncate(PER_FOLDER);
    let file = |(_, path, meta)| (path, meta);
    files.into_iter().map(file).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn reply(id: &str, model: &str, [input, output, read, write]: [u64; 4], sub: bool) -> String {
        let line = json!({
            "parentUuid": "x",
            "isSidechain": sub,
            "type": "assistant",
            "requestId": format!("r-{id}"),
            "message": {
                "id": id,
                "model": model,
                "content": [{ "type": "text", "text": "hi" }],
                "usage": {
                    "input_tokens": input,
                    "output_tokens": output,
                    "cache_read_input_tokens": read,
                    "cache_creation_input_tokens": write,
                    "service_tier": "standard",
                },
            },
        });
        format!("{line}\n")
    }

    fn count(lines: &[String]) -> Count {
        let mut count = Count::default();
        lines
            .iter()
            .for_each(|l| count.line(l.trim_end().as_bytes()));
        count
    }

    fn tokens([input, output, cache_read, cache_write]: [u64; 4]) -> Tokens {
        Tokens {
            input,
            output,
            cache_read,
            cache_write,
        }
    }

    #[test]
    fn a_reply_counts_once_however_many_lines_it_has() {
        let part = reply("a", "claude-x", [2, 4, 100, 5], false);
        let last = reply("a", "claude-x", [2, 10, 100, 5], false);
        let next = reply("b", "claude-x", [1, 20, 200, 0], false);
        let count = count(&[part.clone(), part, last, next]);
        assert_eq!(count.all, tokens([3, 30, 300, 5]));
        assert_eq!(count.context, Some(201));
        assert_eq!(count.model.as_deref(), Some("claude-x"));
    }

    #[test]
    fn a_subagent_counts_but_has_its_own_context() {
        let count = count(&[
            reply("a", "claude-main", [1, 1, 50, 0], false),
            reply("b", "claude-sub", [1, 1, 999, 0], true),
        ]);
        assert_eq!(count.context, Some(51));
        assert_eq!(count.model.as_deref(), Some("claude-main"));
        assert_eq!(count.all.cache_read, 1049);
    }

    #[test]
    fn what_is_no_reply_does_not_count() {
        let count = count(&[
            reply("a", "<synthetic>", [1, 1, 1, 1], false),
            json!({ "type": "user", "message": r#""type":"assistant""# }).to_string(),
            r#"not json, but "type":"assistant""#.into(),
            r#"{"type":"assistant","message":"oops"}"#.into(),
            r#"{"type":"assistant","message":{"model":"m","usage":7}}"#.into(),
        ]);
        assert_eq!(count.all, Tokens::default());
        assert_eq!((count.context, count.model), (None, None));
    }

    #[test]
    fn a_limit_holds_until_it_is_over_or_a_reply_comes() {
        let refused = json!({
            "type": "assistant",
            "quotaLimits": { "status": "rejected", "resetsAt": 2000, "rateLimitType": "seven_day" },
            "message": { "model": "<synthetic>", "usage": { "input_tokens": 0 } },
        });
        let refused = refused.to_string();
        let cost = r#"{"type":"cost-state","sessionId":"s","totalCostUSD":8.1}"#.to_string();
        let now = count(&[cost, refused.clone()]);
        assert_eq!(now.cost, Some(8.1));
        let limit = json!({ "kind": "seven_day", "resets_at": 2000 });
        assert_eq!(now.limit(1000), limit);
        assert_eq!(now.limit(2000), Value::Null);
        let good = reply("a", "claude-x", [1, 1, 1, 1], false);
        assert_eq!(count(&[refused, good]).limit(1000), Value::Null);
        let allowed = r#"{"type":"assistant","quotaLimits":{"status":"allowed","resetsAt":2000}}"#;
        assert_eq!(count(&[allowed.into()]).limit(1000), Value::Null);
    }

    #[test]
    fn folders_are_named_as_claude_code_does() {
        let name = project("/Users/me/.claude/my-space/");
        assert_eq!(name, "-Users-me--claude-my-space");
        assert_eq!(project("/a b/c_d"), "-a-b-c-d");
    }

    #[test]
    fn a_file_is_read_on_from_where_it_was() {
        let home = crate::home::of_a_test("usage");
        let projects = &home;
        let folder = projects.join(project("/work/app-one"));
        fs::create_dir_all(&folder).unwrap();
        let path = folder.join("sess-1.jsonl");
        let one = reply("a", "claude-x", [1, 10, 0, 0], false);
        let two = reply("b", "claude-y", [1, 5, 0, 0], false);
        fs::write(&path, &one).unwrap();
        fs::write(folder.join("notes.txt"), "x").unwrap();
        let old = folder.join("sess-old.jsonl");
        fs::write(&old, &one).unwrap();
        let then = SystemTime::now() - Duration::from_secs(7 * 3600);
        let file = File::options().write(true).open(&old).unwrap();
        file.set_modified(then).unwrap();

        let mut usage = Usage::default();
        let mut now = || {
            let folders = ["/work/app-one", "/work/app-one", "relative", "ssh://host/x"];
            let rows = usage.of(projects, &folders.map(String::from));
            assert_eq!(rows.as_array().unwrap().len(), 1, "{rows}");
            rows[0].clone()
        };
        let first = now();
        assert_eq!(first["session_id"], "sess-1");
        assert_eq!(first["cwd"], "/work/app-one");
        assert_eq!(first["output"], 10);
        assert!(first["last_activity"].as_u64().is_some());

        let mut file = File::options().append(true).open(&path).unwrap();
        let (half, rest) = two.split_at(77);
        file.write_all(half.as_bytes()).unwrap();
        assert_eq!(now()["output"], 10, "half a line is none yet");
        file.write_all(rest.as_bytes()).unwrap();
        let more = now();
        assert_eq!(
            (&more["output"], &more["model"]),
            (&json!(15), &json!("claude-y"))
        );

        // Something large was pasted, and the count goes on after it.
        let large = "a".repeat(LONGEST + PIECE);
        write!(file, r#"{{"type":"assistant","x":"{large}"#).unwrap();
        assert_eq!(now()["output"], 15);
        write!(
            file,
            "\"}}\n{}",
            reply("c", "claude-y", [0, 2, 0, 0], false)
        )
        .unwrap();
        assert_eq!(now()["output"], 17);

        fs::write(&path, &two).unwrap();
        assert_eq!(now()["output"], 5, "a new file, from its beginning");
    }
}
