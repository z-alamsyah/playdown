//! What a client gets of a chat only when it asks: a text that came cut, in full
//! (`ui_row`), and all rows of a subagent (`ui_kids`). CONTRACT.md, K6.6.
//!
//! What is too long to be kept is read from the files of Claude Code.

use super::agent::claude::disk;
use super::event::Input;
use super::model::{Model, Row, Turn, What};
use super::ops::PART_BYTES;
use super::shape::{self, runs, shown};
use super::text::Text;
use super::view::limits;
use super::{Chat, Chats};
use crate::desk::off_the_loop;
use crate::term::now_ms;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

/// Of a text, in one answer.
const PIECE: usize = 64 * 1024;
/// Rows of a subagent in one answer. Fewer when they are long.
const KIDS: usize = 100;
/// Subagents in subagents.
const DEEP: usize = 8;

const BAD: &str = "bad arguments";
const NO_ROW: &str = "no such row";

#[derive(Clone, Copy, PartialEq)]
enum Part {
    /// What the person wrote.
    Message,
    Text,
    Command,
    Output,
    Report,
    Plan,
    Diff,
}

impl Part {
    fn named(name: &str) -> Option<Part> {
        Some(match name {
            "u" => Part::Message,
            "x" => Part::Text,
            "cmd" => Part::Command,
            "out" => Part::Output,
            "res" => Part::Report,
            "plan" => Part::Plan,
            "diff" => Part::Diff,
            _ => return None,
        })
    }
}

/// Where the rest of a text is.
enum Rest {
    /// The line of an answer, and which of its parts.
    Answer(String, usize),
    /// Of a message of the person this is the start.
    Message(String),
    Call(String, Part),
}

struct Found {
    text: String,
    /// There may be more of it later.
    grows: bool,
    /// It is cut, and all of it is there.
    rest: Option<Rest>,
    /// The subagent that it belongs to.
    inside: Option<String>,
}

/// What came of looking for a row.
enum Got<T> {
    Is(T),
    /// The rows of this subagent are not in memory, and this is the way from there.
    OnDisk(String, Vec<usize>),
    No,
}

/// Go down to a row. `then` gets it, and the subagent that it is in.
fn reach<T>(
    model: &Model,
    rows: &[Row],
    path: &[usize],
    inside: Option<&str>,
    then: &impl Fn(&Model, &Row, Option<&str>) -> Got<T>,
) -> Got<T> {
    let Some((at, path)) = path.split_first() else {
        return Got::No;
    };
    let Some(row) = shown(model, rows).nth(*at) else {
        return Got::No;
    };
    if path.is_empty() {
        return then(model, row, inside);
    }
    let Some(tool) = model.tools.get(&row.id) else {
        return Got::No;
    };
    match &tool.agent {
        Some(agent) if agent.rows.is_empty() => Got::OnDisk(tool.id.clone(), path.to_vec()),
        Some(agent) => reach(model, &agent.rows, path, Some(&tool.id), then),
        None => Got::No,
    }
}

/// A text of a row, as much of it as is kept.
fn text_of(model: &Model, row: &Row, part: Part) -> Option<Found> {
    let found = |text: &Text, grows, rest: Option<Rest>| Found {
        text: text.cut(usize::MAX),
        grows,
        rest: rest.filter(|_| text.goes_on()),
        inside: None,
    };
    let tool = match &row.what {
        What::Text { text, whole } if part == Part::Text => {
            let whole = whole.as_deref().cloned();
            let rest = whole.map(|(line, nth)| Rest::Answer(line, nth));
            return Some(found(text, false, rest));
        }
        What::Note(text, _) if part == Part::Text => return Some(found(text, false, None)),
        What::Tool => model.tools.get(&row.id)?,
        _ => return None,
    };
    let rest = Some(Rest::Call(tool.id.clone(), part));
    let grows = runs(tool);
    let text = match (part, &tool.input) {
        (Part::Command, Input::Command(text)) | (Part::Plan, Input::Plan(text)) => text,
        (Part::Diff, Input::Diff(diff)) if !diff.is_empty() => {
            return Some(Found {
                text: diff.as_str().into(),
                grows,
                rest: rest.filter(|_| diff.goes_on()),
                inside: None,
            });
        }
        (Part::Output, _) if tool.agent.is_none() => tool.found.as_ref()?,
        (Part::Report, _) if tool.agent.is_some() => {
            let behind = tool.behind.as_ref().and_then(|b| b.result.as_ref());
            behind.or(tool.found.as_ref())?
        }
        _ => return None,
    };
    Some(found(text, grows, rest))
}

/// All of it, from a file of Claude Code.
fn read(file: &Path, cwd: &str, rest: &Rest) -> Option<String> {
    match rest {
        Rest::Answer(line, nth) => disk::answer(file, line, *nth),
        Rest::Message(start) => disk::message(file, start),
        Rest::Call(id, part) => {
            let model = disk::call(file, cwd, id)?;
            let turn = model.turns.back()?;
            let mut all = turn.rows.iter();
            let row = all.find(|row| model.tools.get(&row.id).is_some_and(|t| t.id == *id))?;
            Some(text_of(&model, row, *part)?.text)
        }
    }
}

/// A piece of a text, by its bytes. Never half a character.
fn piece(text: &str, from: usize, grows: bool) -> Value {
    let whole = |mut at: usize| {
        while !text.is_char_boundary(at) {
            at -= 1;
        }
        at
    };
    let from = whole(from.min(text.len()));
    let until = whole((from + PIECE).min(text.len()));
    json!({
        "text": &text[from..until],
        "from": from,
        "next": (until < text.len()).then_some(until),
        "total": text.len(),
        "partial": grows,
    })
}

/// Which row is meant, and from where on.
struct Asked {
    ix: u64,
    path: Vec<usize>,
    from: usize,
}

fn asked(args: &Value) -> Option<Asked> {
    let number = |value: &Value| usize::try_from(value.as_u64()?).ok();
    let path = args["path"].as_array().filter(|path| path.len() <= DEEP)?;
    Some(Asked {
        ix: args["ix"].as_u64()?,
        path: path.iter().map(number).collect::<Option<_>>()?,
        from: match args.get("from") {
            None => 0,
            Some(from) => number(from)?,
        },
    })
}

impl Chats {
    /// `ui_row`
    pub async fn row(&self, chat: &Chat, args: &Value) -> Result<Value, String> {
        let part = args["part"].as_str().and_then(Part::named).ok_or(BAD)?;
        let Asked { ix, path, from } = asked(args).ok_or(BAD)?;
        let found = if part == Part::Message {
            let of = |_: &Model, turn: &Turn| {
                let text = &turn.person.as_ref()?.text;
                let rest = text.goes_on().then(|| Rest::Message(text.as_str().into()));
                Some(Found {
                    text: text.cut(usize::MAX),
                    grows: false,
                    rest,
                    inside: None,
                })
            };
            let found = self.in_turn(chat, ix, of).await.flatten();
            found.filter(|_| path.is_empty())
        } else {
            let of = move |model: &Model, row: &Row, inside: Option<&str>| {
                let inside = inside.map(str::to_string);
                match text_of(model, row, part) {
                    Some(found) => Got::Is(Found { inside, ..found }),
                    None => Got::No,
                }
            };
            self.find(chat, ix, path, of).await
        };
        let mut found = found.ok_or(NO_ROW)?;
        if let Some(rest) = found.rest.take() {
            let (files, cwd) = (self.files_of(chat).await, chat.cwd.display().to_string());
            let _one = self.reading.acquire().await;
            let inside = found.inside.take();
            let all = off_the_loop(move || {
                let mut files = files.iter().filter_map(|file| match &inside {
                    Some(call) => disk::subagent_file(file, call),
                    None => Some(PathBuf::from(file)),
                });
                files.find_map(|file| read(&file, &cwd, &rest))
            });
            // Or as much of it as there is.
            if let Some(all) = all.await? {
                found.text = all;
            }
        }
        Ok(piece(&found.text, from, found.grows))
    }

    /// `ui_kids`. The rows are as this client gets those of a chat.
    pub async fn kids(&self, chat: &Chat, args: &Value, long: bool) -> Result<Value, String> {
        let limits = limits(long);
        let Asked { ix, path, from } = asked(args).ok_or(BAD)?;
        let now = now_ms();
        let of = move |model: &Model, row: &Row, inside: Option<&str>| {
            let tool = model.tools.get(&row.id);
            let Some((tool, agent)) = tool.and_then(|t| Some((t, t.agent.as_ref()?))) else {
                return Got::No;
            };
            if agent.rows.is_empty() && inside != Some(&tool.id) {
                return Got::OnDisk(tool.id.clone(), Vec::new());
            }
            let total = shown(model, &agent.rows).count();
            let (mut rows, mut bytes) = (Vec::new(), 0);
            for row in shown(model, &agent.rows).skip(from).take(KIDS) {
                let row = shape::row(model, row, limits, now, 1);
                bytes += row.to_string().len();
                if bytes > PART_BYTES && !rows.is_empty() {
                    break;
                }
                rows.push(row);
            }
            let next = from + rows.len();
            Got::Is(json!({
                "rows": rows,
                "from": from,
                "next": (next < total && next > from).then_some(next),
                "total": total,
            }))
        };
        let found = self.find(chat, ix, path, of).await;
        found.ok_or_else(|| NO_ROW.into())
    }

    /// Something of a turn, also of one that is not kept anymore.
    async fn in_turn<T>(&self, chat: &Chat, ix: u64, of: impl Fn(&Model, &Turn) -> T) -> Option<T> {
        let kept = |model: &Model| model.turn(ix).map(|turn| of(model, turn));
        if let Some(found) = chat.read(|talk| kept(&talk.chat)) {
            return Some(found);
        }
        let _one = self.reading.acquire().await;
        let old = self.old(chat, ix, ix + 1).await?;
        Some(of(&old.model, old.turn(ix)?))
    }

    async fn find<T: Send + 'static>(
        &self,
        chat: &Chat,
        ix: u64,
        path: Vec<usize>,
        of: impl Fn(&Model, &Row, Option<&str>) -> Got<T> + Send + Sync + 'static,
    ) -> Option<T> {
        let in_turn = |model: &Model, turn: &Turn| reach(model, &turn.rows, &path, None, &of);
        let (call, rest) = match self.in_turn(chat, ix, in_turn).await? {
            Got::Is(found) => return Some(found),
            Got::OnDisk(call, rest) => (call, rest),
            Got::No => return None,
        };
        let (files, cwd) = (self.files_of(chat).await, chat.cwd.display().to_string());
        let _one = self.reading.acquire().await;
        let read = off_the_loop(move || {
            let (mut call, mut rest) = (call, rest);
            // Each time one step further down.
            for _ in 0..DEEP {
                let mut models = files.iter().map(|file| disk::subagent(file, &cwd, &call));
                // It has done nothing yet, or has no file.
                let bare = || disk::bare_subagent(&cwd, &call);
                let model = models.find_map(|model| model).or_else(bare)?;
                let path: Vec<usize> = std::iter::once(0).chain(rest).collect();
                let rows = &model.turns.back()?.rows;
                match reach(&model, rows, &path, Some(&call), &of) {
                    Got::Is(found) => return Some(found),
                    Got::OnDisk(next, _) if next == call => return None,
                    Got::OnDisk(next, way) => (call, rest) = (next, way),
                    Got::No => return None,
                }
            }
            None
        });
        read.await.ok().flatten()
    }
}
