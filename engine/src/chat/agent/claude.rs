//! Claude Code, spoken to in lines of JSON as the Agent SDK of Claude does it.

pub mod disk;
pub mod in_terminal;
pub mod past;
mod said;
mod tools;

use super::{Agent, Launch, Speaks, PATH_HINT};
use crate::chat::event::{Ask, Block, Change, Choice, Command, Heard, Mode, Offered, Offers};
use crate::chat::event::{Piece, Said, Start, Tell};
use crate::chat::text::clip;
use crate::chat::tools::{any_text, capital, text};
use said::{Line, Reader};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::PathBuf;

pub static CLAUDE: Agent = Agent {
    id: "claude",
    label: "Claude",
    name: "Claude Code",
    program: "claude",
    login: "claude auth login",
    goes_on: "--resume",
    mode: "default",
    has_files: true,
    forks: true,
    tells_all: true,
    hears_why: true,
    chosen_first: false,
    patience: None,
    noise: &["connectors are disabled"],
    launch,
    speaks: |cwd| Box::new(Claude::new(cwd)),
    offers,
    is_model,
    is_session: is_uuid,
    model_name: |model, _| tools::pretty_model(model),
    in_short,
};

/// `[value, name, what it does, whether it is dangerous]`
const MODES: [(&str, &str, &str, bool); 5] = [
    (
        "default",
        "Manual",
        "Asks before edits and most commands",
        false,
    ),
    (
        "acceptEdits",
        "Accept edits",
        "Edits and deletes project files without asking",
        false,
    ),
    (
        "plan",
        "Plan",
        "Explores and presents a plan before editing",
        false,
    ),
    (
        "auto",
        "Auto",
        "Runs what it judges lower-risk, blocks the rest, rarely asks",
        false,
    ),
    (
        "bypassPermissions",
        "Bypass permissions",
        "Runs even dangerous commands without asking",
        true,
    ),
];
const LEVELS: [(&str, &str); 5] = [
    ("low", "Low"),
    ("medium", "Medium"),
    ("high", "High"),
    ("xhigh", "Extra high"),
    ("max", "Max"),
];
/// Until Claude Code says which ones it has, in its own words.
const MODELS: [(&str, &str, &str); 5] = [
    ("default", "Default (recommended)", "Use the default model"),
    (
        "opus",
        "Opus",
        "Opus 5.5 · For complex work and everyday tasks",
    ),
    ("fable", "Fable", "Fable 5.2 · For your toughest challenges"),
    (
        "sonnet",
        "Sonnet",
        "Sonnet 5.5 · Most efficient for simpler tasks",
    ),
    ("haiku", "Haiku", "Haiku 5.5 · Fastest for quick answers"),
];
/// Those it takes by their full name, but does not offer.
const EARLIER: [(&str, &str); 3] = [
    ("claude-opus-4-8", "Opus 4.8"),
    ("claude-sonnet-4-6", "Sonnet 4.6"),
    ("claude-haiku-4-5", "Haiku 4.5"),
];
/// Commands that are kept.
const COMMANDS: usize = 200;

pub fn is_mode(mode: &str) -> bool {
    MODES.iter().any(|(value, ..)| *value == mode)
}

pub fn is_level(level: &str) -> bool {
    LEVELS.iter().any(|(value, _)| *value == level)
}

/// The IDs that Claude Code gives a conversation and its lines.
pub fn is_uuid(id: &str) -> bool {
    id.len() == 36 && id.bytes().all(|c| c.is_ascii_hexdigit() || c == b'-')
}

pub fn is_model(model: &str) -> bool {
    let good = |c: u8| c.is_ascii_alphanumeric() || b"_.[]-".contains(&c);
    (1..=64).contains(&model.len()) && model.bytes().all(good)
}

// ---- how it is started -----------------------------------------------------------

/// The same words that the Agent SDK of Claude says.
fn launch(start: &Start) -> Launch {
    let mut words = vec![
        "-p",
        "--output-format",
        "stream-json",
        "--verbose",
        "--input-format",
        "stream-json",
        "--include-partial-messages",
        "--permission-prompt-tool=stdio",
        // It still starts in the mode that was asked for. Without this one it
        // refuses to change to "Bypass permissions" later.
        "--allow-dangerously-skip-permissions",
        "--append-system-prompt",
        PATH_HINT,
    ];
    let good = |id: &&String| is_uuid(id);
    if let Some(id) = start.resume.as_ref().filter(good) {
        words.extend(["--resume", id]);
        // `--resume-session-at` is not in `claude --help` (as of 2.1.355): when
        // forks fail after an update of Claude Code, look here first.
        if let Some(at) = start.fork_at.as_ref().filter(good) {
            words.extend(["--fork-session", "--resume-session-at", at]);
        }
    }
    let word = |word: &&String| is_model(word);
    if let Some(model) = start.model.as_ref().filter(word) {
        words.extend(["--model", model]);
    }
    if let Some(mode) = start.mode.as_ref().filter(word) {
        words.extend(["--permission-mode", mode]);
    }
    if let Some(effort) = start.effort.as_ref().filter(word) {
        words.extend(["--effort", effort]);
    }
    Launch {
        words: words.into_iter().map(str::to_string).collect(),
        // Without it `-p` leaves out the tools for artifacts. Not in the docs (as of
        // 2.1.358): when artifacts are missing after an update, look here first.
        env: &[("CLAUDE_CODE_ARTIFACT", "1")],
    }
}

// ---- what can be chosen ------------------------------------------------------------

fn offers() -> Offers {
    let mode = |(value, name, about, dangerous): (&str, &str, &str, bool)| Mode {
        value: value.into(),
        name: name.into(),
        about: about.into(),
        dangerous,
    };
    let level = |(value, name): (&str, &str)| (value.to_string(), name.to_string());
    let model = |(value, name, about): (&str, &str, &str)| offered(value, name, about);
    Offers {
        models: Some(with_earlier(MODELS.map(model).into())),
        levels: Some(LEVELS.map(level).into()),
        modes: Some(MODES.map(mode).into()),
        ..Offers::default()
    }
}

/// "Opus 5.5 · What it is for · Its price" is a name and the rest.
fn offered(value: &str, name: &str, about: &str) -> Offered {
    let (name, about) = match about.split_once(" · ") {
        Some((model, rest)) if value != "default" => (model, rest),
        _ => (name, about),
    };
    Offered {
        value: value.into(),
        name: name.into(),
        about: about.into(),
        earlier: false,
    }
}

fn with_earlier(mut models: Vec<Offered>) -> Vec<Offered> {
    models.extend(EARLIER.map(|(value, name)| Offered {
        value: value.into(),
        name: name.into(),
        about: "Pinned version".into(),
        earlier: true,
    }));
    models
}

fn commands(said: &Value) -> Vec<Command> {
    let all = said.as_array().into_iter().flatten().take(COMMANDS);
    let all = all.map(|command| Command {
        name: clip(text(&command["name"]), 80),
        hint: clip(text(&command["argumentHint"]), 400),
        about: clip(text(&command["description"]), 400),
    });
    all.collect()
}

fn models(said: &Value) -> Vec<Offered> {
    let all = said.as_array().into_iter().flatten().take(50);
    let all = all.map(|model| {
        offered(
            &clip(text(&model["value"]), 80),
            &clip(text(&model["displayName"]), 120),
            &clip(text(&model["description"]), 300),
        )
    });
    with_earlier(all.collect())
}

/// What Claude Code answers by itself to a command, without its model.
fn in_short(said: &str) -> String {
    let word = |text: &str| -> String {
        let good = |c: &char| c.is_ascii_alphanumeric() || *c == '_';
        text.chars().take_while(good).collect()
    };
    if let Some(model) = said.strip_prefix("Set model to ") {
        let ends = [" for this session", " ("].map(|end| model[1.min(model.len())..].find(end));
        let end = ends.into_iter().flatten().min().map(|at| at + 1);
        // One line, or only its beginning.
        let model = &model[..end.unwrap_or(model.len())];
        if !model.is_empty() && !model.contains('\n') {
            return format!("Switched to {}", tools::pretty_model(model));
        }
    }
    let levels = ["Set effort level to ", "Effort level set to "];
    let level = levels.iter().find_map(|start| said.strip_prefix(start));
    if let Some(level) = level.map(word).filter(|level| !level.is_empty()) {
        return format!("Effort: {}", capital(&level));
    }
    let on = said.strip_prefix("Ultracode ");
    if let Some(on) = on.and_then(|on| ["on", "off"].into_iter().find(|word| on.starts_with(word)))
    {
        return format!("Ultracode {on}");
    }
    said.into()
}

// ---- what is said --------------------------------------------------------------------

/// Our own requests, by what their answer is for.
enum Request {
    Begin,
    /// The mode to go back to if it is refused.
    Mode(String),
    Title,
}

/// What it waits for an answer to, as it has to be given back.
struct Asked {
    id: String,
    input: Value,
    suggested: Vec<Value>,
}

/// A call whose input is being written.
struct Writing {
    id: Option<String>,
    name: String,
    input: String,
}

pub struct Claude {
    cwd: String,
    requests: HashMap<String, Request>,
    number: u32,
    asks: Vec<Asked>,
    writing: HashMap<u64, Writing>,
}

impl Claude {
    fn new(cwd: &str) -> Claude {
        Claude {
            cwd: cwd.into(),
            requests: HashMap::new(),
            number: 0,
            asks: Vec::new(),
            writing: HashMap::new(),
        }
    }

    fn request(&mut self, request: Value, then: Option<Request>) -> Vec<Piece> {
        self.number += 1;
        let id = format!("pd-{}", self.number);
        let line = json!({ "type": "control_request", "request_id": id, "request": request });
        if let Some(then) = then {
            self.requests.insert(id, then);
        }
        one(line)
    }

    fn wants(&mut self, id: String, mut what: Value, first: Option<&str>) -> Heard {
        if what["subtype"] != "can_use_tool" {
            let error = format!(
                "{} is not supported by Playdown",
                any_text(&what["subtype"])
            );
            let response = json!({ "subtype": "error", "request_id": id, "error": error });
            return writes(one(
                json!({ "type": "control_response", "response": response }),
            ));
        }
        let suggested = match what["permission_suggestions"].take() {
            Value::Array(all) => all,
            _ => Vec::new(),
        };
        let input = match what["input"].take() {
            Value::Null => json!({}),
            input => input,
        };
        let name = what["tool_name"].as_str().unwrap_or("Tool");
        let ask = Ask {
            id: id.clone(),
            call: Reader::new(&self.cwd).asks(name, &input, first),
            questions: tools::questions(name, &input),
            always: tools::always(&suggested, &self.cwd),
        };
        self.asks.push(Asked {
            id,
            input,
            suggested,
        });
        Heard::of(Said::Wants(Box::new(ask)))
    }

    fn answer(&mut self, id: &str, answer: Result<Value, String>) -> Said {
        match (self.requests.remove(id), answer) {
            (Some(Request::Begin), Ok(said)) => {
                let commands = said["commands"]
                    .is_array()
                    .then(|| commands(&said["commands"]));
                let ultracode = |all: &Vec<Command>| {
                    let has = |c: &Command| c.name == "effort" && c.hint.contains("ultracode");
                    all.iter().any(has)
                };
                Said::Offers(Offers {
                    models: said["models"].is_array().then(|| models(&said["models"])),
                    ultracode: commands.as_ref().map(ultracode),
                    commands,
                    ..Offers::default()
                })
            }
            // Without one, as at a limit, it is asked again after the next turn.
            (Some(Request::Title), Ok(said)) => {
                let title = said["title"].as_str().map(str::trim);
                let title = title.filter(|title| !title.is_empty());
                Said::Title(title.map(str::to_string))
            }
            (Some(Request::Title), Err(_)) => Said::NoTitles,
            (Some(Request::Mode(before)), Err(why)) => Said::Keeps(Change::Mode(before), why),
            _ => Said::Nothing,
        }
    }

    fn says(&mut self, said: Said) -> Heard {
        let mut all = Vec::with_capacity(1);
        match &said {
            Said::MessageBegins(_) | Said::Ended(_) => self.writing.clear(),
            Said::BlockBegins(index, Block::Tool(call)) => {
                let writing = Writing {
                    id: call.id.clone(),
                    name: call.name.clone(),
                    input: String::new(),
                };
                self.writing.insert(*index, writing);
            }
            Said::BlockEnds(index) => {
                // One that is not whole comes with the message.
                let call = self
                    .writing
                    .remove(index)
                    .and_then(|call| Reader::new(&self.cwd).call(call.id, call.name, &call.input));
                all.extend(call.map(Said::Call));
            }
            // It has them as a whole.
            Said::Reply(reply) => {
                let ids = reply.blocks.iter().filter_map(|block| match block {
                    Block::Tool(call) => Some(&call.id),
                    _ => None,
                });
                let ids: Vec<&Option<String>> = ids.collect();
                self.writing.retain(|_, call| !ids.contains(&&call.id));
            }
            _ => {}
        }
        all.push(said);
        Heard {
            said: all,
            write: Vec::new(),
        }
    }

    fn take(&mut self, ask: &str) -> Option<Asked> {
        let at = self.asks.iter().position(|one| one.id == ask)?;
        Some(self.asks.remove(at))
    }
}

impl Speaks for Claude {
    fn begins(&mut self, _: &Start) -> Heard {
        self.requests.clear();
        self.asks.clear();
        self.writing.clear();
        let request = json!({ "subtype": "initialize" });
        Heard {
            write: vec![self.request(request, Some(Request::Begin))],
            // It reads what is written to it as soon as it can.
            said: vec![Said::Ready],
        }
    }

    fn heard(&mut self, line: &str) -> Option<Heard> {
        let line = Reader::new(&self.cwd).live(line)?;
        Some(match line {
            Line::Said(said) => self.says(said),
            Line::InputGrows(index, more) => {
                if let Some(call) = self.writing.get_mut(&index) {
                    call.input.push_str(&more);
                }
                Heard::of(Said::Nothing)
            }
            Line::Wants { id, what, first } => self.wants(id, what, first.as_deref()),
            Line::Answers { id, answer } => Heard::of(self.answer(&id, answer)),
        })
    }

    fn tell(&mut self, what: Tell) -> Heard {
        writes(match what {
            Tell::Say { text, pictures } => said_line(&text, pictures),
            Tell::Stop => {
                // Nobody needs an answer to those once the turn has stopped.
                let asks: Vec<Asked> = std::mem::take(&mut self.asks);
                let asks = asks
                    .iter()
                    .map(|ask| one(denied(&ask.id, "Interrupted by the user.", true)));
                let mut write: Vec<Vec<Piece>> = asks.collect();
                write.push(self.request(json!({ "subtype": "interrupt" }), None));
                return Heard {
                    said: Vec::new(),
                    write,
                };
            }
            Tell::Allow {
                ask,
                always,
                mode,
                answers,
            } => {
                let Some(mut ask) = self.take(ask) else {
                    return Heard::default();
                };
                let mut rights = if always { ask.suggested } else { Vec::new() };
                if let Some(mode) = mode {
                    rights
                        .push(json!({ "type": "setMode", "mode": mode, "destination": "session" }));
                }
                if let (Some(answers), Some(input)) = (answers, ask.input.as_object_mut()) {
                    input.insert("answers".into(), answers);
                }
                let mut response = json!({ "behavior": "allow", "updatedInput": ask.input });
                if !rights.is_empty() {
                    response["updatedPermissions"] = rights.into();
                }
                one(answer(&ask.id, response))
            }
            Tell::Deny { ask, why } => {
                let Some(ask) = self.take(ask) else {
                    return Heard::default();
                };
                let why = match why {
                    "" => "The user declined this action.".into(),
                    why => format!("The user said: {why}"),
                };
                one(denied(&ask.id, &why, false))
            }
            Tell::Mode { to, from } => {
                let request = json!({ "subtype": "set_permission_mode", "mode": to });
                self.request(request, Some(Request::Mode(from)))
            }
            Tell::Model(model) => {
                let model = model.unwrap_or("default");
                self.request(json!({ "subtype": "set_model", "model": model }), None)
            }
            // It is told that with a command, and says itself when a turn is over.
            Tell::Effort(_) | Tell::Over => return Heard::default(),
            Tell::Title(about) => {
                // It also keeps it in the file of the conversation: for the list of
                // past ones, and for Claude Code in a terminal.
                let request = json!({ "subtype": "generate_session_title", "description": about, "persist": true });
                self.request(request, Some(Request::Title))
            }
        })
    }

    fn command(&self, what: Choice) -> Option<String> {
        Some(match what {
            Choice::Mode(_) => return None,
            Choice::Model(model) => format!("/model {}", model.unwrap_or("default")),
            Choice::Effort(level) => format!("/effort {}", level.unwrap_or("auto")),
            Choice::Ultracode(on) => {
                format!("/effort ultracode {}", if on { "on" } else { "off" })
            }
        })
    }

    fn follows(&self, words: &str) -> Option<Change> {
        let (command, rest) = words.split_once(char::is_whitespace)?;
        let rest = rest.trim();
        match command {
            // Only for this process.
            "/add-dir" => Some(Change::Lasts),
            "/model" => {
                let model = rest.split_whitespace().next();
                let model = model.filter(|model| *model != "default");
                Some(Change::Model(model.map(str::to_string)))
            }
            "/effort" => match rest.split_whitespace().collect::<Vec<_>>()[..] {
                ["ultracode"] | ["ultracode", "on"] => Some(Change::Ultracode(true)),
                ["ultracode", "off"] => Some(Change::Ultracode(false)),
                ["auto"] => Some(Change::Effort(None)),
                [level] if is_level(level) => Some(Change::Effort(Some(level.into()))),
                _ => None,
            },
            _ => None,
        }
    }
}

fn one(line: Value) -> Vec<Piece> {
    vec![Piece::Text(line.to_string())]
}

fn writes(line: Vec<Piece>) -> Heard {
    Heard {
        said: Vec::new(),
        write: vec![line],
    }
}

fn answer(id: &str, response: Value) -> Value {
    let response = json!({ "subtype": "success", "request_id": id, "response": response });
    json!({ "type": "control_response", "response": response })
}

fn denied(id: &str, why: &str, stops: bool) -> Value {
    answer(
        id,
        json!({ "behavior": "deny", "message": why, "interrupt": stops }),
    )
}

/// What the person says, as Claude Code reads it. Pictures are read when it is
/// written: they are as large as they are.
fn said_line(words: &str, pictures: Vec<(String, PathBuf)>) -> Vec<Piece> {
    let line = |content: &str| {
        let message = format!(r#"{{"role":"user","content":{content}}}"#);
        format!(
            r#"{{"type":"user","message":{message},"parent_tool_use_id":null,"session_id":""}}"#
        )
    };
    let words = Value::from(words).to_string();
    if pictures.is_empty() {
        return vec![Piece::Text(line(&words))];
    }
    const HERE: &str = "\u{0}";
    let mut content = String::from("[");
    for (mime, _) in &pictures {
        let mime = Value::from(mime.as_str());
        content += &format!(
            r#"{{"type":"image","source":{{"type":"base64","media_type":{mime},"data":"{HERE}"}}}},"#
        );
    }
    content += &format!(r#"{{"type":"text","text":{words}}}]"#);
    // JSON has no such character in it.
    let line = line(&content);
    let mut texts = line.split(HERE);
    let mut pieces = vec![Piece::Text(texts.next().unwrap_or_default().into())];
    for (text, (_, file)) in texts.zip(pictures) {
        pieces.push(Piece::File(file));
        pieces.push(Piece::Text(text.into()));
    }
    pieces
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "de9012c2-dbee-439e-b96c-52bf6e7efaf6";
    const AT: &str = "f3260f77-33f5-4cde-88d7-0612fa243d6b";

    fn words(resume: &str, fork_at: Option<&str>, model: &str, mode: &str) -> Vec<String> {
        let some = |text: &str| Some(text.to_string());
        let start = Start {
            resume: some(resume),
            fork_at: fork_at.map(str::to_string),
            model: some(model),
            mode: some(mode),
            effort: some("high"),
            ..Start::default()
        };
        launch(&start).words
    }

    #[test]
    fn it_is_started_with_good_words_only() {
        let all = words(ID, Some(AT), "opus", "plan").join(" ");
        for part in [
            &format!("--resume {ID} --fork-session --resume-session-at {AT}"),
            "--model opus",
            "--permission-mode plan",
            "--effort high",
            "--permission-prompt-tool=stdio",
            "--allow-dangerously-skip-permissions",
        ] {
            assert!(all.contains(part), "{part}");
        }
        assert!(!all.contains("--dangerously-skip-permissions"));
        let bad = words("x; ls", Some(AT), "opus; ls", "$(id)");
        assert_eq!(bad.len(), 13, "only the effort, which is good");
        let bad = words(ID, Some("--help"), "opus", "plan");
        assert!(!bad.iter().any(|word| word == "--fork-session"));
    }
}
