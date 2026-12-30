//! What Claude Code says, line by line, as `claude -p` prints it and as it keeps
//! it on disk. Its format is known here and nowhere else: when it changes, this
//! is what changes. Whatever is not known is passed over, never an error.

use super::tools::{any_text, text};
use crate::long::without_pictures;
use serde::de::{DeserializeSeed, Error};
use serde::de::{Deserializer, IgnoredAny, MapAccess, SeqAccess, Visitor};
use serde_json::{Number, Value};
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Level {
    Info,
    Warn,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    Agent,
    Workflow,
    Command,
}

impl Kind {
    fn new(said: &Value) -> Kind {
        match text(said) {
            "local_agent" => Kind::Agent,
            "local_workflow" => Kind::Workflow,
            _ => Kind::Command,
        }
    }
}

/// A part of an answer.
#[derive(Debug)]
pub enum Block {
    Text(String),
    Thinking,
    Tool {
        id: Option<String>,
        name: String,
        input: Value,
        /// The first text of the input: they have no order in `input`.
        first: Option<String>,
    },
    /// What a tool of Anthropic's own servers found.
    Found(Found),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Sort {
    Text,
    Thinking,
    Tool,
}

impl Block {
    pub fn sort(&self) -> Sort {
        match self {
            Block::Text(_) => Sort::Text,
            Block::Thinking => Sort::Thinking,
            Block::Tool { .. } | Block::Found(_) => Sort::Tool,
        }
    }
}

/// What a tool answers.
#[derive(Debug)]
pub struct Found {
    pub tool: String,
    pub text: String,
    pub error: bool,
}

#[derive(Debug)]
pub struct Reply {
    pub uuid: Option<String>,
    pub at: Option<u64>,
    /// The call of the subagent that says it.
    pub parent: Option<String>,
    pub message: Option<String>,
    pub model: Option<String>,
    pub blocks: Vec<Block>,
    /// How much of the context it takes.
    pub context: Option<u64>,
    pub thought_ms: Option<Number>,
}

/// Something in the background.
#[derive(Debug)]
pub struct Listed {
    pub id: String,
    pub kind: Kind,
    pub name: String,
    pub started: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Step {
    Started,
    Progress,
    Updated,
    Over,
}

/// News of something in the background.
#[derive(Debug)]
pub struct Task {
    pub step: Step,
    pub id: Option<String>,
    pub tool: Option<String>,
    /// A subagent runs it, not the conversation itself.
    pub inside: bool,
    pub kind: Option<Kind>,
    /// The turn waits for it.
    pub waits: bool,
    pub said: Value,
}

/// The end of a turn.
#[derive(Debug)]
pub struct Ended {
    pub cost: Option<Number>,
    pub ms: Option<Number>,
    pub error: bool,
    /// `None`: it went well.
    pub wrong: Option<Wrong>,
    pub usage: Value,
}

#[derive(Debug)]
pub struct Wrong {
    /// How it is when a person stops Claude.
    pub cut_short: bool,
    pub why: String,
}

/// The end of something in the background, as it is told to Claude.
#[derive(Debug)]
pub struct TaskOver {
    pub id: Option<String>,
    pub tool: Option<String>,
    pub status: Option<String>,
    pub summary: String,
    pub result: Option<String>,
    pub ms: Option<u64>,
    pub parent: Option<String>,
}

/// What the person wrote. Only in what is on disk: of a running session it is
/// known already.
#[derive(Debug, Default)]
pub struct Prompt {
    pub text: String,
    pub command: Option<String>,
    pub at: Option<u64>,
    /// The kinds of the pictures; `None` for one that is somewhere else.
    pub pictures: Vec<Option<String>>,
    /// The ID of the line that they are in.
    pub line: Option<String>,
}

#[derive(Debug)]
pub enum Said {
    Begun {
        session: Option<String>,
        model: Option<String>,
        mode: Option<String>,
    },
    Compacted,
    /// The summary that it goes on with.
    Summary,
    /// It asks its model for something.
    Asks,
    Background(Vec<Listed>),
    Task(Box<Task>),
    Note {
        text: String,
        level: Level,
        parent: Option<String>,
    },
    MessageBegins(Option<String>),
    BlockBegins(u64, Block),
    TextGrows(u64, String),
    InputGrows(u64, String),
    BlockEnds(u64),
    Reply(Box<Reply>),
    Found {
        found: Vec<Found>,
        about: Value,
    },
    TaskOver(Box<TaskOver>),
    Prompt(Box<Prompt>),
    Interrupted,
    Ended(Box<Ended>),
    /// It wants to know something, and waits.
    Wants {
        id: String,
        what: Value,
        first: Option<String>,
    },
    Answers {
        id: String,
        answer: Result<Value, String>,
    },
    /// Nothing for a chat.
    Nothing,
}

/// A line of a running session. `None`: this is no line of Claude Code.
pub fn live(line: &str) -> Option<Said> {
    let said = without_pictures(line)?;
    said.is_object().then(|| read(said, line, true))
}

/// A line of a conversation on disk.
pub fn past(line: &str) -> Option<Said> {
    let mut said = without_pictures(line)?;
    match text(&said["type"]) {
        "user" if said["isMeta"] == true => return Some(Said::Nothing),
        "assistant" | "user" => {}
        "system" if said["subtype"] == "compact_boundary" => {}
        _ => return Some(Said::Nothing),
    }
    // It has other names there.
    if let Some(about) = said.get_mut("toolUseResult").map(Value::take) {
        said["tool_use_result"] = about;
    }
    Some(read(said, line, false))
}

/// A line of what a subagent did, which has a file of its own. `call`: the one that
/// began it.
pub fn past_inside(line: &str, call: &str) -> Option<Said> {
    let mut said = without_pictures(line)?;
    if !matches!(text(&said["type"]), "assistant" | "user") || said["isMeta"] == true {
        return None;
    }
    if let Some(about) = said.get_mut("toolUseResult").map(Value::take) {
        said["tool_use_result"] = about;
    }
    said["parent_tool_use_id"] = call.into();
    Some(read(said, line, false))
}

fn read(mut said: Value, line: &str, live: bool) -> Said {
    match text(&said["type"]) {
        "system" => system(said),
        "stream_event" => event(said, line),
        "assistant" => Said::Reply(Box::new(reply(said, line))),
        "user" => user(said, live),
        "result" => Said::Ended(Box::new(ended(said))),
        "control_request" => match said["request_id"].take() {
            Value::String(id) => Said::Wants {
                first: first_text(line, &[Key("request"), Key("input")]),
                what: said["request"].take(),
                id,
            },
            _ => Said::Nothing,
        },
        "control_response" => {
            let response = &mut said["response"];
            let Value::String(id) = response["request_id"].take() else {
                return Said::Nothing;
            };
            let answer = if response["subtype"] == "success" {
                Ok(response["response"].take())
            } else {
                let why = some(&response["error"]);
                Err(why.unwrap_or_else(|| "The request was refused.".into()))
            };
            Said::Answers { id, answer }
        }
        _ => Said::Nothing,
    }
}

fn some(value: &Value) -> Option<String> {
    value.as_str().map(str::to_string)
}

/// Unix milliseconds of a time like `2026-01-05T09:00:00.000Z`.
fn at(value: &Value) -> Option<u64> {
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

/// Its own notes for those who look for a mistake in it.
fn is_diagnostic(text: &str) -> bool {
    text.starts_with("[ede_diagnostic]")
}

fn system(mut said: Value) -> Said {
    let subtype = said["subtype"].take();
    let parent = some(&said["parent_tool_use_id"]);
    let step = match text(&subtype) {
        "init" => {
            return Said::Begun {
                session: some(&said["session_id"]),
                model: some(&said["model"]),
                mode: some(&said["permissionMode"]),
            }
        }
        "compact_boundary" => return Said::Compacted,
        "status" if said["status"] == "requesting" => return Said::Asks,
        "background_tasks_changed" => {
            let Some(tasks) = said["tasks"].as_array() else {
                return Said::Nothing;
            };
            let task = |task: &Value| Listed {
                id: any_text(&task["task_id"]),
                kind: Kind::new(&task["task_type"]),
                name: any_text(&task["description"]),
                started: task["start_time"].as_u64(),
            };
            return Said::Background(tasks.iter().map(task).collect());
        }
        "informational" => {
            let text = text(&said["content"]);
            if said["tag"] == "hook_no_verdict" || is_diagnostic(text) {
                return Said::Nothing;
            }
            let level = match said["level"].as_str() {
                Some("error") => Level::Error,
                Some("warning") => Level::Warn,
                _ => Level::Info,
            };
            return note(text, level, parent);
        }
        kind @ ("api_error" | "api_retry") => {
            let all = [
                &said["error"]["message"],
                &said["message"],
                &said["content"],
            ];
            let why = all.into_iter().find(|why| !why.is_null());
            let why = why.and_then(Value::as_str).unwrap_or("API error");
            let retry = kind == "api_retry";
            return note(why, if retry { Level::Warn } else { Level::Error }, None);
        }
        "permission_denied" => return note(text(&said["content"]), Level::Warn, parent),
        "task_started" => Step::Started,
        "task_progress" => Step::Progress,
        "task_updated" => Step::Updated,
        "task_notification" => Step::Over,
        _ => return Said::Nothing,
    };
    let kind = said["task_type"].is_string();
    Said::Task(Box::new(Task {
        step,
        id: some(&said["task_id"]),
        tool: some(&said["tool_use_id"]).or_else(|| some(&said["toolUseId"])),
        inside: said["owned_by_subagent"] == true,
        kind: kind.then(|| Kind::new(&said["task_type"])),
        waits: said["is_backgrounded"] == false,
        said,
    }))
}

fn note(text: &str, level: Level, parent: Option<String>) -> Said {
    let text = text.to_string();
    Said::Note {
        text,
        level,
        parent,
    }
}

fn event(mut said: Value, line: &str) -> Said {
    // Subagents come with whole messages.
    if said["parent_tool_use_id"].is_string() {
        return Said::Nothing;
    }
    let event = &mut said["event"];
    let index = event["index"].as_u64().unwrap_or(0);
    match text(&event["type"]) {
        "message_start" => Said::MessageBegins(some(&event["message"]["id"])),
        "content_block_start" => {
            let path = [Key("event"), Key("content_block")];
            match block(event["content_block"].take(), line, &path) {
                Some(block) => Said::BlockBegins(index, block),
                None => Said::Nothing,
            }
        }
        "content_block_delta" => {
            let delta = &mut event["delta"];
            let of = match text(&delta["type"]) {
                "text_delta" => "text",
                "input_json_delta" => "partial_json",
                _ => return Said::Nothing,
            };
            match (of, delta[of].take()) {
                ("text", Value::String(more)) => Said::TextGrows(index, more),
                (_, Value::String(more)) => Said::InputGrows(index, more),
                _ => Said::Nothing,
            }
        }
        "content_block_stop" => Said::BlockEnds(index),
        _ => Said::Nothing,
    }
}

/// `path`: where the block is in the line.
fn block(mut block: Value, line: &str, path: &[On]) -> Option<Block> {
    let kind = block["type"].take();
    Some(match text(&kind) {
        "" => return None,
        "text" => match block["text"].take() {
            Value::String(text) => Block::Text(text),
            _ => Block::Text(String::new()),
        },
        "thinking" | "redacted_thinking" => Block::Thinking,
        found if found.ends_with("_tool_result") => Block::Found(Found::new(&block)?),
        // One that is not known is shown with its name.
        kind => {
            let mut path = path.to_vec();
            path.push(Key("input"));
            let known = kind.ends_with("tool_use");
            let name = some(&block["name"]).unwrap_or_else(|| "Tool".into());
            Block::Tool {
                id: some(&block["id"]),
                name: if known { name } else { kind.into() },
                input: block["input"].take(),
                first: first_text(line, &path),
            }
        }
    })
}

impl Found {
    fn new(said: &Value) -> Option<Found> {
        Some(Found {
            tool: some(&said["tool_use_id"])?,
            text: text_of(&said["content"]),
            error: said["is_error"] == true,
        })
    }
}

/// The text of what a tool answers.
pub fn text_of(content: &Value) -> String {
    let Some(blocks) = content.as_array() else {
        return any_text(content);
    };
    let texts = blocks.iter().map(|block| match text(&block["type"]) {
        "text" => text(&block["text"]),
        "image" => "[image]",
        _ => "",
    });
    let texts: Vec<&str> = texts.filter(|text| !text.is_empty()).collect();
    texts.join("\n")
}

fn reply(mut said: Value, line: &str) -> Reply {
    let mut message = said["message"].take();
    let blocks = match message["content"].take() {
        Value::Array(blocks) => blocks,
        _ => Vec::new(),
    };
    let blocks = blocks
        .into_iter()
        .enumerate()
        .filter_map(|(n, one)| block(one, line, &[Key("message"), Key("content"), Nth(n)]));
    let usage = &message["usage"];
    let tokens = |key: &str| usage[key].as_u64().unwrap_or(0);
    Reply {
        uuid: some(&said["uuid"]),
        at: at(&said["timestamp"]),
        parent: some(&said["parent_tool_use_id"]),
        message: some(&message["id"]),
        // "<synthetic>": Claude Code wrote the answer itself.
        model: some(&message["model"]).filter(|model| model != "<synthetic>"),
        blocks: blocks.collect(),
        context: usage.is_object().then(|| {
            tokens("input_tokens")
                + tokens("cache_read_input_tokens")
                + tokens("cache_creation_input_tokens")
                + tokens("output_tokens")
        }),
        thought_ms: said["thinkingDurationMs"].as_number().cloned(),
    }
}

/// `<name>` ... `</name>` in a text.
fn tag<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    let (_, rest) = text.split_once(&format!("<{name}>"))?;
    let (inside, _) = rest.split_once(&format!("</{name}>"))?;
    Some(inside.trim())
}

fn user(mut said: Value, live: bool) -> Said {
    let content = said["message"]["content"].take();
    let blocks = content.as_array().map(Vec::as_slice).unwrap_or_default();
    if blocks.iter().any(|block| block["type"] == "tool_result") {
        let found = blocks.iter().filter(|b| b["type"] == "tool_result");
        return Said::Found {
            found: found.filter_map(Found::new).collect(),
            about: said["tool_use_result"].take(),
        };
    }
    let words = match &content {
        Value::String(text) => text.clone(),
        _ => {
            let texts = blocks.iter().filter(|block| block["type"] == "text");
            let texts: Vec<&str> = texts.map(|block| text(&block["text"])).collect();
            texts.join("\n")
        }
    };
    if said["isCompactSummary"] == true {
        return Said::Summary;
    }
    let parent = some(&said["parent_tool_use_id"]);
    let printed = ["local-command-stdout", "local-command-stderr"];
    if let Some(printed) = printed.iter().find_map(|name| tag(&words, name)) {
        let printed = if printed.is_empty() {
            "(no output)"
        } else {
            printed
        };
        return note(printed, Level::Info, parent);
    }
    if words.contains("<local-command-caveat>") {
        return Said::Nothing;
    }
    let of_task = said["origin"]["kind"] == "task-notification";
    if of_task || words.starts_with("<task-notification>") {
        let owned = |name: &str| tag(&words, name).map(str::to_string);
        let count = |name: &str| tag(&words, name)?.parse().ok().filter(|n| *n > 0);
        return Said::TaskOver(Box::new(TaskOver {
            id: owned("task-id"),
            tool: owned("tool-use-id"),
            status: owned("status"),
            summary: owned("summary")
                .or_else(|| owned("result"))
                .unwrap_or_default(),
            result: owned("result"),
            ms: count("duration_ms"),
            parent,
        }));
    }
    // Our own come back, and what a subagent is asked is no message.
    if live || parent.is_some() {
        return Said::Nothing;
    }
    let stopped = [
        "[Request interrupted by user]",
        "[Request interrupted by user for tool use]",
    ];
    if stopped.contains(&words.trim()) {
        return Said::Interrupted;
    }
    let at = at(&said["timestamp"]);
    if let Some(command) = tag(&words, "command-name").filter(|name| !name.is_empty()) {
        let with = tag(&words, "command-args").unwrap_or_default();
        return Said::Prompt(Box::new(Prompt {
            text: format!("{command} {with}").trim().into(),
            command: Some(command.into()),
            at,
            ..Prompt::default()
        }));
    }
    let picture = |block: &Value| {
        let source = &block["source"];
        let here = source["type"] == "base64" && source["data"].is_string();
        some(&source["media_type"]).filter(|_| here)
    };
    let pictures = blocks.iter().filter(|block| block["type"] == "image");
    let pictures: Vec<Option<String>> = pictures.map(picture).collect();
    if words.trim().is_empty() && pictures.is_empty() {
        return Said::Nothing;
    }
    Said::Prompt(Box::new(Prompt {
        text: words,
        command: None,
        at,
        line: some(&said["uuid"]).filter(|_| !pictures.is_empty()),
        pictures,
    }))
}

fn ended(mut said: Value) -> Ended {
    let subtype = said["subtype"].take();
    let wrong = match text(&subtype) {
        "" | "success" => None,
        "error_max_turns" => Some("Stopped: turn limit reached.".to_string()),
        _ => {
            let errors = said["errors"]
                .as_array()
                .into_iter()
                .flatten()
                .map(any_text);
            let errors: Vec<String> = errors.filter(|e| !is_diagnostic(e)).collect();
            let mut all = [errors.join("\n"), any_text(&said["result"])].into_iter();
            let why = all.find(|why| !why.is_empty());
            Some(why.unwrap_or_else(|| "The turn ended with an error.".into()))
        }
    };
    Ended {
        cost: said["total_cost_usd"].as_number().cloned(),
        ms: said["duration_ms"].as_number().cloned(),
        error: said["is_error"] == true,
        wrong: wrong.map(|why| Wrong {
            cut_short: text(&subtype) == "error_during_execution",
            why,
        }),
        usage: said["modelUsage"].take(),
    }
}

// The order of what is in an object is not kept when it is read. This looks for
// one thing in a line without keeping any of it.

#[derive(Clone, Copy)]
enum On<'a> {
    Key(&'a str),
    Nth(usize),
}
use On::{Key, Nth};

/// The first text in the object that `path` leads to.
fn first_text(line: &str, path: &[On]) -> Option<String> {
    let mut from = serde_json::Deserializer::from_str(line);
    Walk(path).deserialize(&mut from).ok()?
}

/// The same of an input that came bit by bit.
pub fn first_text_of(input: &str) -> Option<String> {
    first_text(input, &[])
}

struct Walk<'a>(&'a [On<'a>]);

impl<'de> DeserializeSeed<'de> for Walk<'_> {
    type Value = Option<String>;
    fn deserialize<D: Deserializer<'de>>(self, from: D) -> Result<Self::Value, D::Error> {
        from.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for Walk<'_> {
    type Value = Option<String>;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("JSON")
    }
    fn visit_unit<E: Error>(self) -> Result<Self::Value, E> {
        Ok(None)
    }
    fn visit_bool<E: Error>(self, _: bool) -> Result<Self::Value, E> {
        Ok(None)
    }
    fn visit_i64<E: Error>(self, _: i64) -> Result<Self::Value, E> {
        Ok(None)
    }
    fn visit_u64<E: Error>(self, _: u64) -> Result<Self::Value, E> {
        Ok(None)
    }
    fn visit_f64<E: Error>(self, _: f64) -> Result<Self::Value, E> {
        Ok(None)
    }
    fn visit_str<E: Error>(self, _: &str) -> Result<Self::Value, E> {
        Ok(None)
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut list: A) -> Result<Self::Value, A::Error> {
        let mut found = None;
        if let Some((Nth(n), rest)) = self.0.split_first() {
            for _ in 0..*n {
                list.next_element::<IgnoredAny>()?;
            }
            found = list.next_element_seed(Walk(rest))?.flatten();
        }
        while list.next_element::<IgnoredAny>()?.is_some() {}
        Ok(found)
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
        let mut found = None;
        while let Some(key) = map.next_key::<String>()? {
            match self.0.split_first() {
                None if found.is_none() => found = map.next_value_seed(ItsText)?,
                Some((Key(name), rest)) if key == *name => {
                    found = map.next_value_seed(Walk(rest))?;
                }
                _ => drop(map.next_value::<IgnoredAny>()?),
            }
        }
        Ok(found)
    }
}

/// A value if it is a text.
struct ItsText;

impl<'de> DeserializeSeed<'de> for ItsText {
    type Value = Option<String>;
    fn deserialize<D: Deserializer<'de>>(self, from: D) -> Result<Self::Value, D::Error> {
        from.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for ItsText {
    type Value = Option<String>;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("JSON")
    }
    fn visit_unit<E: Error>(self) -> Result<Self::Value, E> {
        Ok(None)
    }
    fn visit_bool<E: Error>(self, _: bool) -> Result<Self::Value, E> {
        Ok(None)
    }
    fn visit_i64<E: Error>(self, _: i64) -> Result<Self::Value, E> {
        Ok(None)
    }
    fn visit_u64<E: Error>(self, _: u64) -> Result<Self::Value, E> {
        Ok(None)
    }
    fn visit_f64<E: Error>(self, _: f64) -> Result<Self::Value, E> {
        Ok(None)
    }
    fn visit_str<E: Error>(self, text: &str) -> Result<Self::Value, E> {
        Ok(Some(text.into()))
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut list: A) -> Result<Self::Value, A::Error> {
        while list.next_element::<IgnoredAny>()?.is_some() {}
        Ok(None)
    }
    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
        while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_text_of_an_input_is_the_first_one_written() {
        let line = r#"{"b":1,"message":{"content":[{"input":{"a":"no"}},{"input":{"n":[1,"x"],"z":"yes","a":"no"},"type":"tool_use"}]}}"#;
        let at = |n| {
            first_text(
                line,
                &[Key("message"), Key("content"), Nth(n), Key("input")],
            )
        };
        assert_eq!(at(1).as_deref(), Some("yes"));
        assert_eq!(at(2), None);
        assert_eq!(
            first_text_of(r#"{"n":{"a":"deep"},"b":null,"c":"it"}"#).as_deref(),
            Some("it")
        );
        assert_eq!(first_text_of("[]"), None);
        assert_eq!(first_text_of("{\"a"), None);
    }

    #[test]
    fn a_time_is_read() {
        let read = |text: &str| at(&text.into());
        assert_eq!(read("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(read("2026-01-05T09:01:01.000Z"), Some(1_767_603_661_000));
        assert_eq!(read("2024-02-29T23:59:59.12Z"), Some(1_709_251_199_120));
        for no in [
            "",
            "yesterday",
            "2026-01-05",
            "2026-01-05T09:01Z",
            "2026-01-05T09:01:01",
        ] {
            assert_eq!(read(no), None, "{no}");
        }
    }

    #[test]
    fn what_is_not_known_is_passed_over() {
        assert!(live("Welcome!").is_none());
        assert!(live("3").is_none());
        for line in [
            "{}",
            r#"{"type":"news"}"#,
            r#"{"type":"system","subtype":"news"}"#,
            r#"{"type":"stream_event"}"#,
            r#"{"type":"stream_event","event":{"type":"content_block_start","content_block":{}}}"#,
            r#"{"type":"user","message":{"content":"hello"}}"#,
            r#"{"type":"control_request"}"#,
            r#"{"type":"system","subtype":"informational","content":"[ede_diagnostic] x"}"#,
        ] {
            assert!(matches!(live(line), Some(Said::Nothing)), "{line}");
        }
        let line = r#"{"type":"assistant","message":{"content":[{"type":"hologram","size":3}]}}"#;
        let Some(Said::Reply(reply)) = live(line) else {
            panic!()
        };
        assert!(matches!(&reply.blocks[..], [Block::Tool { name, .. }] if name == "hologram"));
    }

    #[test]
    fn what_a_person_wrote_is_told_from_what_claude_code_writes_there() {
        let past = |content: &str| {
            let line = serde_json::json!({"type": "user", "message": {"content": content}});
            past(&line.to_string()).unwrap()
        };
        assert!(
            matches!(past("Hello"), Said::Prompt(p) if p.text == "Hello" && p.command.is_none())
        );
        let command = "<command-name>/model</command-name><command-args>opus</command-args>";
        let Said::Prompt(command) = past(command) else {
            panic!()
        };
        assert_eq!(
            (command.text.as_str(), command.command.as_deref()),
            ("/model opus", Some("/model"))
        );
        assert!(matches!(
            past("[Request interrupted by user]"),
            Said::Interrupted
        ));
        assert!(matches!(past("  "), Said::Nothing));
        assert!(matches!(
            past("<local-command-caveat>x</local-command-caveat>"),
            Said::Nothing
        ));
        let Said::Note { text, .. } = past("<local-command-stdout></local-command-stdout>") else {
            panic!()
        };
        assert_eq!(text, "(no output)");
        let over = "<task-notification><task-id>b1</task-id><status>completed</status><duration_ms>3</duration_ms><result>Fine</result></task-notification>";
        let Said::TaskOver(over) = past(over) else {
            panic!()
        };
        assert_eq!((over.summary.as_str(), over.ms), ("Fine", Some(3)));
    }
}
