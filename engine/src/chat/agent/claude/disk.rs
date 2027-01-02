//! What Claude Code itself keeps of its conversations, in its own folder. The
//! engine only reads there. A file may be hundreds of megabytes long, so it is
//! read line by line, and of most lines only where they are is kept.

mod list;
mod runs;

pub use list::{Find, List};
pub use runs::{bare_subagent, run, steps, subagent, subagent_file};

use super::past::{self, Line};
use super::said::Reader;
use super::{is_uuid, CLAUDE};
use crate::chat::agent::Agent;
use crate::chat::event::{Block, Level, Said};
use crate::chat::model::{Gone, Model, Row, Turn, What};
use crate::chat::talk::Talk;
use crate::chat::text::Text;
use crate::chat::tools::split_attached;
use serde_json::Value;
use std::fs::File;
use std::io::{BufRead, BufReader, Read};
use std::os::unix::fs::FileExt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// One that is longer is passed over.
const LONGEST: usize = 32 << 20;
/// More than this of a line that is done with is given back.
const LINE: usize = 1 << 20;

/// One conversation at a time is read as a whole.
static ONE: Mutex<()> = Mutex::new(());

/// The conversations in a folder of Claude Code.
#[derive(Clone)]
pub struct Disk {
    projects: PathBuf,
}

/// The file of a conversation, and the folder it was in.
pub struct Found {
    pub file: PathBuf,
    pub cwd: String,
}

impl Disk {
    /// `claude`: `~/.claude`, or what the person has instead.
    pub fn new(claude: &Path) -> Disk {
        let projects = claude.join("projects");
        Disk { projects }
    }

    /// Where the conversations of a folder may be: Claude Code goes by the
    /// resolved path.
    fn of(&self, cwd: &str) -> Vec<PathBuf> {
        let mut names = vec![crate::meters::project(cwd)];
        if let Ok(real) = std::fs::canonicalize(cwd) {
            let real = crate::meters::project(&real.to_string_lossy());
            if !names.contains(&real) {
                names.push(real);
            }
        }
        let folders = names.into_iter().map(|name| self.projects.join(name));
        folders.filter(|folder| folder.is_dir()).collect()
    }

    pub fn file(&self, cwd: &str, id: &str) -> Option<PathBuf> {
        if !is_uuid(id) {
            return None;
        }
        let folders = self.of(cwd).into_iter();
        let mut files = folders.map(|folder| folder.join(format!("{id}.jsonl")));
        files.find(|file| file.is_file())
    }

    /// A conversation of which only the ID is known.
    pub fn find(&self, id: &str) -> Option<Found> {
        if !is_uuid(id) {
            return None;
        }
        let folders = std::fs::read_dir(&self.projects).ok()?.flatten();
        let mut files = folders.map(|folder| folder.path().join(format!("{id}.jsonl")));
        let file = files.find(|file| file.is_file())?;
        let mut cwd = None;
        each_line(File::open(&file).ok()?, |_, line| {
            let said: Option<Value> = serde_json::from_slice(line).ok();
            cwd = said.and_then(|said| said["cwd"].as_str().map(str::to_string));
            cwd.is_none()
        });
        Some(Found { file, cwd: cwd? })
    }
}

/// Each line, and where it begins, until `each` says `false`. Up to where the file
/// was read, without a last line that has no end yet.
fn each_line(from: impl Read, mut each: impl FnMut(u64, &[u8]) -> bool) -> u64 {
    let mut from = BufReader::with_capacity(256 * 1024, from);
    let (mut line, mut at, mut skips, mut read) = (Vec::new(), 0, false, 0);
    loop {
        let data = match from.fill_buf() {
            Ok(data) if !data.is_empty() => data,
            _ => break,
        };
        let end = memchr::memchr(b'\n', data);
        let part = &data[..end.unwrap_or(data.len())];
        skips |= line.len() + part.len() > LONGEST;
        // Mostly it is there as a whole.
        let goes_on = match end {
            Some(_) if skips => true,
            Some(_) if line.is_empty() => part.is_empty() || each(at, part),
            Some(_) => {
                line.extend_from_slice(part);
                each(at, &line)
            }
            None => {
                if !skips {
                    line.extend_from_slice(part);
                }
                true
            }
        };
        let used = part.len() + usize::from(end.is_some());
        from.consume(used);
        read += used as u64;
        if end.is_some() {
            (at, skips) = (read, false);
            line.clear();
            line.shrink_to(LINE);
        }
        if !goes_on {
            return at;
        }
    }
    // One that is whole, but for its end.
    if !line.is_empty() && !skips && serde_json::from_slice::<serde::de::IgnoredAny>(&line).is_ok()
    {
        each(at, &line);
        return read;
    }
    at
}

/// The last part of a file, from the beginning of a line.
fn tail(path: &Path, most: u64) -> Option<(Vec<u8>, bool)> {
    let file = File::open(path).ok()?;
    let from = file.metadata().ok()?.len().saturating_sub(most);
    let mut end = vec![0; most.min(file.metadata().ok()?.len()) as usize];
    let read = file.read_at(&mut end, from).ok()?;
    end.truncate(read);
    if from > 0 {
        let first = memchr::memchr(b'\n', &end).map_or(end.len(), |at| at + 1);
        end.drain(..first);
    }
    Some((end, from > 0))
}

fn has(line: &[u8], what: &str) -> bool {
    memchr::memmem::find(line, what.as_bytes()).is_some()
}

/// Where a line is.
struct At {
    from: u64,
    len: u32,
    /// It tells how something in the background ended.
    is_notice: bool,
}

/// A conversation as a whole: where its lines are, and their order.
struct Conversation {
    file: File,
    lines: Vec<Option<Line>>,
    places: Vec<At>,
    order: Vec<usize>,
}

impl Conversation {
    fn open(path: &Path) -> Option<Conversation> {
        let file = File::open(path).ok()?;
        let (mut lines, mut places) = (Vec::new(), Vec::new());
        each_line(&file, |from, line| {
            lines.push(past::line(line));
            places.push(At {
                from,
                len: line.len() as u32,
                is_notice: has(line, "<task-notification>"),
            });
            true
        });
        let order = past::in_order(&lines);
        Some(Conversation {
            file,
            lines,
            places,
            order,
        })
    }

    fn text(&self, line: usize) -> Option<String> {
        let at = &self.places[line];
        let mut text = vec![0; at.len as usize];
        self.file.read_exact_at(&mut text, at.from).ok()?;
        String::from_utf8(text).ok()
    }
}

/// Show what is on disk of it. `false`: nothing is there.
pub fn load(talk: &mut Talk, file: &Path) -> bool {
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let Some(all) = Conversation::open(file) else {
        return false;
    };
    past::load(talk, &all.order, false, |line| all.text(line));
    // Of a workflow the conversation only says that it began.
    let flows = talk.chat.flows();
    let flows = flows.filter_map(|(tool, flow)| Some((tool.id.clone(), flow.run.clone()?)));
    for (call, id) in flows.collect::<Vec<_>>() {
        if let Some(read) = run(file, &id, &[]) {
            talk.chat.flow_read(&call, &read, true);
        }
    }
    true
}

/// Turns that the engine does not keep anymore, read once more.
pub struct Old {
    pub model: Model,
    /// The first of them.
    from: u64,
    turns: Vec<Turn>,
}

impl Old {
    pub fn turn(&self, ix: u64) -> Option<&Turn> {
        self.turns
            .get(usize::try_from(ix.checked_sub(self.from)?).ok()?)
    }

    pub fn turns(&mut self) -> &mut [Turn] {
        &mut self.turns
    }
}

/// What is known of turns that are not kept, to find them again.
pub struct Lost {
    who: &'static Agent,
    cwd: String,
    /// The last line before `turns`. `None`: they are the first ones.
    after: Option<String>,
    /// The number of the first of `turns`.
    base: u64,
    turns: Vec<Gone>,
    /// The first one that is wanted.
    from: u64,
}

impl Lost {
    /// Those from `from` up to `until`.
    pub fn of(chat: &Model, from: u64, until: u64) -> Option<Lost> {
        let until = (until as usize).min(chat.gone.len());
        let known = |base: &usize| *base == 0 || chat.gone[base - 1].last.is_some();
        let base = (0..=from as usize).rev().find(known)?;
        (from < until as u64).then(|| Lost {
            who: chat.who,
            cwd: chat.cwd().into(),
            after: base
                .checked_sub(1)
                .and_then(|at| chat.gone[at].last.clone()),
            base: base as u64,
            turns: chat.gone[base..until].to_vec(),
            from,
        })
    }

    /// `Err`: it is not there, or another one by now.
    pub fn read(self, file: &Path) -> Result<Old, Lost> {
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let Some(all) = Conversation::open(file) else {
            return Err(self);
        };
        let place = |id: &String| {
            let id = past::short(id);
            let is = |line: &usize| all.lines[*line].is_some_and(|line| line.id == id);
            all.order.iter().position(is)
        };
        let start = match &self.after {
            Some(id) => match place(id) {
                Some(place) => place + 1,
                None => return Err(self),
            },
            None => 0,
        };
        let last = self.turns.iter().rev().find_map(|turn| turn.last.as_ref());
        let last = last.and_then(place);
        let mut model = Model::new(&CLAUDE, &self.cwd);
        model.reads();
        let mut over = false;
        for (at, line) in all.order.iter().enumerate().skip(start) {
            let enough = model.len() > self.turns.len() as u64;
            over |= enough && last.is_none_or(|last| at > last);
            // How an agent of one of these turns ended is told in a later one.
            if over && !all.places[*line].is_notice {
                continue;
            }
            let Some(text) = all.text(*line) else {
                continue;
            };
            match Reader::new(&self.cwd).past(&text) {
                Some(said) if !over => model.read(said, text.len()),
                Some(said @ Said::TaskOver(_)) => model.read(said, 0),
                _ => {}
            }
        }
        model.was_read();
        Ok(self.sorted(model))
    }

    /// There is nothing to read.
    pub fn without(self) -> Old {
        let skip = (self.from - self.base) as usize;
        let why = match self.who.has_files {
            true => NOT_FOUND,
            false => "This part of the chat is not kept here anymore.",
        };
        let turns = self.turns.iter().skip(skip);
        Old {
            model: Model::new(self.who, &self.cwd),
            from: self.from,
            turns: turns.map(|gone| not_there(gone, why)).collect(),
        }
    }

    /// Give the turns that were read the names and numbers they had. Those of a
    /// conversation that is going on do not begin at all the same places.
    fn sorted(self, mut model: Model) -> Old {
        let missing = model.gone.len();
        let mut read: Vec<Option<Turn>> = (0..missing).map(|_| None).collect();
        read.extend(std::mem::take(&mut model.turns).into_iter().map(Some));
        let lasts: Vec<Option<String>> = (read.iter().enumerate())
            .map(|(at, turn)| match turn {
                Some(turn) => turn.last.clone(),
                None => model.gone[at].last.clone(),
            })
            .collect();
        let mut places = Vec::new();
        let mut next = 0;
        for gone in &self.turns {
            let by_last = gone.last.as_ref().and_then(|last| {
                let is = |known: &Option<String>| known.as_ref() == Some(last);
                Some(next + lasts.get(next..)?.iter().position(is)?)
            });
            // One that has no answer.
            let by_place = || (lasts.get(next)?.is_none() || gone.last.is_some()).then_some(next);
            let place = by_last.or_else(by_place);
            next = place.map_or(next, |place| place + 1);
            places.push(place);
        }
        let mut turns = Vec::new();
        let mut from = self.base + self.turns.len() as u64;
        for (gone, place) in self.turns.into_iter().zip(places).rev() {
            if from == self.from || place.is_some_and(|place| place < missing) {
                break;
            }
            from -= 1;
            let turn = place.and_then(|place| read[place].take());
            let mut turn = turn.unwrap_or_else(|| not_there(&gone, NOT_FOUND));
            turn.key = gone.key;
            turn.outcome = gone.outcome;
            turn.at = gone.at.or(turn.at);
            turn.until = gone.until.or(turn.until);
            turn.done = true;
            turns.push(turn);
        }
        turns.reverse();
        Old { model, from, turns }
    }
}

const NOT_FOUND: &str = "This part of the chat was not found on disk.";

fn not_there(gone: &Gone, why: &str) -> Turn {
    let row = Row {
        id: u32::MAX,
        what: What::Note(Text::new(why, 200), Level::Info),
    };
    Turn::of(gone.key, vec![row])
}

/// A picture that came with a message: its kind, and the picture in base64.
pub fn picture(file: &Path, line: &str, nth: usize) -> Option<(String, String)> {
    let mut found = None;
    each_line(File::open(file).ok()?, |_, json| {
        if !has(json, line) {
            return true;
        }
        let said: Option<Value> = serde_json::from_slice(json).ok();
        let Some(mut said) = said.filter(|said| said["uuid"] == *line) else {
            return true;
        };
        let blocks = said["message"]["content"].as_array_mut();
        let mut pictures = blocks
            .into_iter()
            .flatten()
            .filter(|b| b["type"] == "image");
        if let Some(source) = pictures.nth(nth).map(|block| block["source"].take()) {
            let text = |key: &str| source[key].as_str().map(str::to_string);
            found = text("media_type").zip(text("data"));
        }
        false
    });
    found
}

/// What is said in each line that has this in it.
fn each_with(file: &Path, reader: Reader, what: &str, mut each: impl FnMut(Said, usize) -> bool) {
    let Ok(file) = File::open(file) else {
        return;
    };
    each_line(file, |_, json| {
        if !has(json, what) {
            return true;
        }
        let line = std::str::from_utf8(json).unwrap_or_default();
        // The same for what a subagent said.
        reader.past(line).is_none_or(|said| each(said, json.len()))
    });
}

/// A part of an answer, whole: the line, and which of its parts.
pub fn answer(file: &Path, line: &str, nth: usize) -> Option<String> {
    let mut found = None;
    each_with(file, Reader::new(""), line, |said, _| {
        if let Said::Reply(reply) = said {
            if reply.uuid.as_deref() == Some(line) {
                if let Some(Block::Text(text)) = reply.blocks.into_iter().nth(nth) {
                    found = Some(text);
                }
                return false;
            }
        }
        true
    });
    found
}

/// What the person wrote, whole. `start`: what is kept of it.
pub fn message(file: &Path, start: &str) -> Option<String> {
    let mut found = None;
    each_with(file, Reader::new(""), "\"user\"", |said, _| {
        if let Said::Prompt(prompt) = said {
            let (body, _) = split_attached(&prompt.text);
            if body.starts_with(start) {
                found = Some(body.to_string());
            }
        }
        true
    });
    found
}

/// A call of a tool with nothing cut: what it was asked, what it answered, and
/// what an agent in the background reported.
pub fn call(file: &Path, cwd: &str, id: &str) -> Option<Model> {
    let mut model = Model::of_all(&CLAUDE, cwd);
    each_with(file, Reader::of_all(cwd), id, |said, size| {
        model.read(said, size);
        true
    });
    model.call(Some(id)).is_some().then_some(model)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chat::text::SHORT;
    use crate::chat::{seen::From, shape};
    use serde_json::json;

    fn user(id: &str, before: Option<&str>, text: &str) -> String {
        json!({ "type": "user", "uuid": id, "parentUuid": before, "cwd": "/work/shop",
            "message": { "role": "user", "content": text } })
        .to_string()
    }

    fn claude(id: &str, before: &str, text: &str) -> String {
        json!({ "type": "assistant", "uuid": id, "parentUuid": before,
            "message": { "id": format!("m{id}"), "content": [{ "type": "text", "text": text }],
                "usage": { "input_tokens": 7, "output_tokens": 1 } } })
        .to_string()
    }

    /// `n` questions and answers, each of them `long`.
    fn chat(n: usize, long: usize) -> String {
        let (mut lines, mut before) = (Vec::new(), None);
        for at in 0..n {
            let (ask, say) = (format!("u{at}"), format!("a{at}"));
            lines.push(user(&ask, before.as_deref(), &format!("question {at}")));
            // Another try, which does not count.
            lines.push(claude(&format!("x{at}"), &ask, "not this one"));
            lines.push(claude(
                &say,
                &ask,
                &format!("answer {at} {}", "x".repeat(long)),
            ));
            before = Some(say);
        }
        lines.join("\n") + "\n"
    }

    #[test]
    fn lines_come_with_their_places() {
        let all = |text: &str| {
            let mut seen = Vec::new();
            let end = each_line(text.as_bytes(), |at, line| {
                seen.push((at, String::from_utf8_lossy(line).into_owned()));
                true
            });
            (seen, end)
        };
        let some = |lines: &[(u64, &str)]| -> Vec<(u64, String)> {
            lines
                .iter()
                .map(|(at, line)| (*at, line.to_string()))
                .collect()
        };
        assert_eq!(all("1\n\n22\n"), (some(&[(0, "1"), (3, "22")]), 6));
        // The last one is whole, or it is still being written.
        assert_eq!(all("1\n[2]"), (some(&[(0, "1"), (2, "[2]")]), 5));
        assert_eq!(all("1\n[2"), (some(&[(0, "1")]), 2));
        let long = "x".repeat(600_000);
        let (seen, end) = all(&format!("{long}\n7\n"));
        assert_eq!(
            (seen[0].1.len(), &seen[1], end),
            (600_000, &(600_001, "7".into()), 600_003)
        );
        let mut n = 0;
        let end = each_line("1\n2\n3\n".as_bytes(), |_, _| {
            n += 1;
            n < 2
        });
        assert_eq!((n, end), (2, 4));
    }

    #[test]
    fn a_conversation_is_found_by_its_id() {
        let claude = crate::home::of_a_test("chat-find");
        let id = "00000001-1111-4111-8111-000000000001";
        let project = claude.join("projects/-work-shop");
        std::fs::create_dir_all(&project).unwrap();
        let file = project.join(format!("{id}.jsonl"));
        std::fs::write(&file, format!("{{\"type\":\"summary\"}}\n{}", chat(1, 1))).unwrap();
        let disk = Disk::new(&claude);
        let found = disk.find(id).unwrap();
        assert_eq!((&found.file, found.cwd.as_str()), (&file, "/work/shop"));
        assert_eq!(disk.file("/work/shop", id), Some(file));
        assert!(disk.file("/work/other", id).is_none());
        assert!(disk.find("../../secret").is_none());
        assert!(disk.find("00000001-1111-4111-8111-000000000002").is_none());
        std::fs::remove_dir_all(claude).unwrap();
    }

    #[test]
    fn what_is_not_kept_anymore_is_read_again() {
        let folder = crate::home::of_a_test("chat-old");
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("chat.jsonl");
        std::fs::write(&file, chat(200, 100_000)).unwrap();
        let mut talk = Talk::new(&CLAUDE, "/work/shop", 0);
        talk.resume("s".into());
        assert!(load(&mut talk, &file));
        let chat = &talk.chat;
        assert_eq!((chat.len(), chat.context), (200, 8));
        let gone = chat.gone.len() as u64;
        assert!(gone > 50, "{gone}");
        // The same as when they were kept.
        let json = |model: &Model, turn: &Turn, ix: u64| {
            let from = From {
                model,
                limits: &SHORT,
                now: 0,
            };
            from.json_of(turn, &from.look(ix, turn, None), 0)
        };
        let old = Lost::of(chat, 10, 30).unwrap().read(&file).ok().unwrap();
        for ix in 10..30 {
            let turn = old.turn(ix).unwrap();
            let said: Value = serde_json::from_str(&json(&old.model, turn, ix)).unwrap();
            assert_eq!(said["u"], format!("question {ix}"));
            assert_eq!(said["k"], shape::key(chat.gone[ix as usize].key));
            let answer = said["rows"][0]["x"].as_str().unwrap();
            assert!(
                answer.starts_with(&format!("answer {ix} x")),
                "{}",
                &answer[..20]
            );
            assert_eq!(said["rows"].as_array().unwrap().len(), 1);
        }
        assert!(old.turn(9).is_none() && old.turn(30).is_none());
        // More than there is room for: the newest of them.
        let old = Lost::of(chat, 0, gone).unwrap().read(&file).ok().unwrap();
        assert!(old.turn(0).is_none() && old.turn(gone - 1).is_some());
        std::fs::remove_dir_all(folder).unwrap();
    }
}
