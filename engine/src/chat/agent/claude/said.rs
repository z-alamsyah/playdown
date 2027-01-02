//! What Claude Code says, line by line, as `claude -p` prints it and as it keeps
//! it on disk. Its format is known here and nowhere else: when it changes, this
//! is what changes. Whatever is not known is passed over, never an error.

use super::tools;
use crate::chat::event::{
    Block, Call, Ended, Found, Kind, Level, Listed, Prompt, Reply, Run, Said,
};
use crate::chat::event::{Step, Task, TaskOver, Used, Wrong};
use crate::chat::text::{Limits, ALL, LONG};
use crate::chat::tools::{any_text, text};
use crate::long::without_pictures;
use serde::de::{DeserializeSeed, Error};
use serde::de::{Deserializer, IgnoredAny, MapAccess, SeqAccess, Visitor};
use serde_json::Value;
use std::fmt;

fn kind(said: &Value) -> Kind {
    match text(said) {
        "local_agent" => Kind::Agent,
        "local_workflow" => Kind::Workflow,
        _ => Kind::Command,
    }
}

/// A line of a running session.
#[derive(Debug)]
pub enum Line {
    /// Something for the chat.
    Said(Said),
    /// The input of a call that is being written.
    InputGrows(u64, String),
    /// It wants to know something, and waits.
    Wants {
        id: String,
        what: Value,
        /// The first text of the input.
        first: Option<String>,
    },
    /// To a request of ours.
    Answers {
        id: String,
        answer: Result<Value, String>,
    },
}

/// Reads what is said in a folder.
#[derive(Clone, Copy)]
pub struct Reader<'a> {
    cwd: &'a str,
    limits: &'static Limits,
}

impl<'a> Reader<'a> {
    pub fn new(cwd: &'a str) -> Reader<'a> {
        Reader { cwd, limits: &LONG }
    }

    /// One that cuts nothing.
    pub fn of_all(cwd: &'a str) -> Reader<'a> {
        Reader { cwd, limits: &ALL }
    }

    /// A line of a running session. `None`: this is no line of Claude Code.
    pub fn live(&self, line: &str) -> Option<Line> {
        let mut said = without_pictures(line)?;
        if !said.is_object() {
            return None;
        }
        Some(match text(&said["type"]) {
            "stream_event" => self.event(said, line),
            "control_request" => match said["request_id"].take() {
                Value::String(id) => Line::Wants {
                    first: first_text(line, &[Key("request"), Key("input")]),
                    what: said["request"].take(),
                    id,
                },
                _ => Line::Said(Said::Nothing),
            },
            "control_response" => {
                let response = &mut said["response"];
                let Value::String(id) = response["request_id"].take() else {
                    return Some(Line::Said(Said::Nothing));
                };
                let answer = if response["subtype"] == "success" {
                    Ok(response["response"].take())
                } else {
                    let why = some(&response["error"]);
                    Err(why.unwrap_or_else(|| "The request was refused.".into()))
                };
                Line::Answers { id, answer }
            }
            _ => Line::Said(self.read(said, line, true)),
        })
    }

    /// A line of a conversation on disk.
    pub fn past(&self, line: &str) -> Option<Said> {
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
        Some(self.read(said, line, false))
    }

    /// A line of what a subagent did, which has a file of its own. `call`: the one that
    /// began it.
    pub fn past_inside(&self, line: &str, call: &str) -> Option<Said> {
        let mut said = without_pictures(line)?;
        if !matches!(text(&said["type"]), "assistant" | "user") || said["isMeta"] == true {
            return None;
        }
        if let Some(about) = said.get_mut("toolUseResult").map(Value::take) {
            said["tool_use_result"] = about;
        }
        said["parent_tool_use_id"] = call.into();
        Some(self.read(said, line, false))
    }

    fn read(&self, said: Value, line: &str, live: bool) -> Said {
        match text(&said["type"]) {
            "system" => system(said),
            "assistant" => Said::Reply(Box::new(self.reply(said, line))),
            "user" => self.user(said, live),
            "result" => Said::Ended(Box::new(ended(said))),
            _ => Said::Nothing,
        }
    }

    /// A call as it is known once its input was written.
    pub fn call(&self, id: Option<String>, name: String, input: &str) -> Option<Call> {
        let first = first_text(input, &[]);
        let input = serde_json::from_str(input).ok()?;
        Some(tools::call(
            id,
            name,
            &input,
            first.as_deref(),
            self.cwd,
            self.limits,
        ))
    }

    pub fn asks(&self, name: &str, input: &Value, first: Option<&str>) -> Call {
        tools::call(None, name.into(), input, first, self.cwd, self.limits)
    }

    fn event(&self, mut said: Value, line: &str) -> Line {
        // Subagents come with whole messages.
        if said["parent_tool_use_id"].is_string() {
            return Line::Said(Said::Nothing);
        }
        let event = &mut said["event"];
        let index = event["index"].as_u64().unwrap_or(0);
        Line::Said(match text(&event["type"]) {
            "message_start" => Said::MessageBegins(some(&event["message"]["id"])),
            "content_block_start" => {
                let path = [Key("event"), Key("content_block")];
                match self.block(event["content_block"].take(), line, &path) {
                    Some(block) => Said::BlockBegins(index, block),
                    None => Said::Nothing,
                }
            }
            "content_block_delta" => {
                let delta = &mut event["delta"];
                let of = match text(&delta["type"]) {
                    "text_delta" => "text",
                    "input_json_delta" => "partial_json",
                    _ => return Line::Said(Said::Nothing),
                };
                match (of, delta[of].take()) {
                    ("text", Value::String(more)) => Said::TextGrows(index, more),
                    (_, Value::String(more)) => return Line::InputGrows(index, more),
                    _ => Said::Nothing,
                }
            }
            "content_block_stop" => Said::BlockEnds(index),
            _ => Said::Nothing,
        })
    }

    /// `path`: where the block is in the line.
    fn block(&self, mut block: Value, line: &str, path: &[On]) -> Option<Block> {
        let kind = block["type"].take();
        Some(match text(&kind) {
            "" => return None,
            "text" => match block["text"].take() {
                Value::String(text) => Block::Text(text),
                _ => Block::Text(String::new()),
            },
            "thinking" | "redacted_thinking" => Block::Thinking,
            answer if answer.ends_with("_tool_result") => Block::Found(found(&block)?),
            // One that is not known is shown with its name.
            kind => {
                let mut path = path.to_vec();
                path.push(Key("input"));
                let known = kind.ends_with("tool_use");
                let name = some(&block["name"]).unwrap_or_else(|| "Tool".into());
                let name = if known { name } else { kind.into() };
                let first = first_text(line, &path);
                let (id, input) = (some(&block["id"]), &block["input"]);
                Block::Tool(tools::call(
                    id,
                    name,
                    input,
                    first.as_deref(),
                    self.cwd,
                    self.limits,
                ))
            }
        })
    }

    fn reply(&self, mut said: Value, line: &str) -> Reply {
        let mut message = said["message"].take();
        let blocks = match message["content"].take() {
            Value::Array(blocks) => blocks,
            _ => Vec::new(),
        };
        let blocks = blocks.into_iter().enumerate().filter_map(|(n, one)| {
            self.block(one, line, &[Key("message"), Key("content"), Nth(n)])
        });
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

    fn user(&self, mut said: Value, live: bool) -> Said {
        let content = said["message"]["content"].take();
        let blocks = content.as_array().map(Vec::as_slice).unwrap_or_default();
        if blocks.iter().any(|block| block["type"] == "tool_result") {
            let found = blocks.iter().filter(|b| b["type"] == "tool_result");
            let about = &said["tool_use_result"];
            return Said::Found(found.filter_map(|one| self.found(one, about)).collect());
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

    /// `about`: what is said of it besides, which depends on the tool.
    fn found(&self, said: &Value, about: &Value) -> Option<Found> {
        let found = found(said)?;
        let (out, err) = (&about["stdout"], &about["stderr"]);
        let printed = (out.is_string() || err.is_string()).then(|| {
            let both = [text(out), text(err)];
            let both: Vec<&str> = both.into_iter().filter(|text| !text.is_empty()).collect();
            both.join("\n")
        });
        let run = about["runId"].as_str().map(|id| Run {
            id: id.into(),
            task: some(&about["taskId"]),
            name: some(&about["workflowName"]),
            goes_on: about["status"] == "async_launched",
        });
        Some(Found {
            printed,
            patch: tools::of_patch(&about["structuredPatch"], self.limits),
            launched: launched(&found.text),
            run,
            ..found
        })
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
                kind: kind(&task["task_type"]),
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
    let is_known = said["task_type"].is_string();
    // What is there, whatever it is.
    let there = |key: &str| Some(&said[key]).filter(|value| !value.is_null());
    let summary = there("summary").or(there("description"));
    let summary = summary.or(there("message")).and_then(some);
    let took = [&said["usage"]["duration_ms"], &said["duration_ms"]];
    let took = took.map(|ms| ms.as_number().filter(|ms| ms.as_f64() > Some(0.0)));
    let ms = took.into_iter().flatten().next().cloned();
    Said::Task(Box::new(Task {
        step,
        id: some(&said["task_id"]),
        tool: some(&said["tool_use_id"]).or_else(|| some(&said["toolUseId"])),
        inside: said["owned_by_subagent"] == true,
        kind: is_known.then(|| kind(&said["task_type"])),
        waits: said["is_backgrounded"] == false,
        name: any_text(&said["description"]),
        status: there("status").map(any_text),
        summary,
        report: some(&said["summary"]).filter(|_| said["summary_is_report"] == true),
        ms,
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

fn found(said: &Value) -> Option<Found> {
    Some(Found {
        tool: some(&said["tool_use_id"])?,
        text: text_of(&said["content"]),
        error: said["is_error"] == true,
        ..Found::default()
    })
}

/// A subagent in the background answers at once, with the ID of its task.
fn launched(text: &str) -> Option<Option<String>> {
    let text = text.strip_prefix("Async agent launched")?;
    let (_, rest) = text.split_once("agentId: ").unwrap_or_default();
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let task = rest.split(|c| !word(c)).next().unwrap_or_default();
    Some((!task.is_empty()).then(|| task.into()))
}

/// The text of what a tool answers.
fn text_of(content: &Value) -> String {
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

/// `<name>` ... `</name>` in a text.
fn tag<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    let (_, rest) = text.split_once(&format!("<{name}>"))?;
    let (inside, _) = rest.split_once(&format!("</{name}>"))?;
    Some(inside.trim())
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
        used: used(&said["modelUsage"]),
    }
}

/// For each model.
fn used(said: &Value) -> Vec<Used> {
    let count = |of: &Value, key: &str| of[key].as_f64().map_or(0, |n| n.max(0.0) as u64);
    let one = |(model, of): (&String, &Value)| {
        let cached = count(of, "cacheReadInputTokens") + count(of, "cacheCreationInputTokens");
        Used {
            model: model.clone(),
            also: some(&of["canonicalModel"]),
            input: count(of, "inputTokens") + cached,
            output: count(of, "outputTokens"),
            window: count(of, "contextWindow"),
        }
    };
    said.as_object().into_iter().flatten().map(one).collect()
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
        let of = |input| first_text(input, &[]);
        assert_eq!(
            of(r#"{"n":{"a":"deep"},"b":null,"c":"it"}"#).as_deref(),
            Some("it")
        );
        assert_eq!(of("[]"), None);
        assert_eq!(of("{\"a"), None);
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
        let live = |line: &str| Reader::new("/w").live(line);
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
            assert!(
                matches!(live(line), Some(Line::Said(Said::Nothing))),
                "{line}"
            );
        }
        let line = r#"{"type":"assistant","message":{"content":[{"type":"hologram","size":3}]}}"#;
        let Some(Line::Said(Said::Reply(reply))) = live(line) else {
            panic!()
        };
        assert!(matches!(&reply.blocks[..], [Block::Tool(call)] if call.name == "hologram"));
    }

    #[test]
    fn what_a_person_wrote_is_told_from_what_claude_code_writes_there() {
        let past = |content: &str| {
            let line = serde_json::json!({"type": "user", "message": {"content": content}});
            Reader::new("/w").past(&line.to_string()).unwrap()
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
