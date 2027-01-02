//! One conversation: what the person asks for, what Claude Code says, and what
//! is to be done next. It does nothing by itself: what it wants is in `todo`,
//! and the time comes from outside.

use super::flow::OnDisk;
use super::model::{Command, Model, Offered, Picture};
use super::said::{self, Block, Said};
use super::shape;
use super::text::clip;
use super::tools::{any_text, file_name, split_attached, text};
use serde_json::{json, Value};
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;

/// How long Claude may take to go on after something in the background has
/// ended. It is about a tenth of a second.
const WAKES: u64 = 3_000;
/// Between two looks at what the agents of a workflow do.
const FLOWS: u64 = 3_000;
/// Agents of a workflow that are looked at together.
const AGENTS: usize = 16;
/// Claude Code writes the title of a conversation a moment after a turn, in a
/// terminal. Ours (`-p`) has to be asked for one. How
/// long to wait each time before looking for the first one, and for a new one.
const FIRST_TITLE: &[u64] = &[1_500, 4_000, 9_000, 15_000];
const NEXT_TITLE: &[u64] = &[3_000];
const TITLE: usize = 60;
/// What a title is made of: so much of what the person said.
const ABOUT: usize = 1_000;
/// Claude Code is ended when it had nothing to do for so long. It takes some hundred
/// MB, and goes on with the next message as if it had been there.
pub const RESTS_AFTER: u64 = 30 * 60 * 1000;
/// What these tools do is not there anymore when it is started again.
const LASTING: &[&str] = &["CronCreate", "EnterWorktree", "ScheduleWakeup"];
/// IDs of messages that are remembered.
const CIDS: usize = 200;

pub const NOT_FOUND: &str = "Claude Code was not found. Check that `claude` starts in a terminal, then send your message again (↑ brings it back).";

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Status {
    Idle,
    Working,
    /// It waits for the person.
    Blocked,
    /// A turn has just ended.
    Done,
}

impl Status {
    pub fn name(self) -> &'static str {
        match self {
            Status::Idle => "idle",
            Status::Working => "working",
            Status::Blocked => "blocked",
            Status::Done => "done",
        }
    }
}

/// A part of a line for Claude Code.
#[derive(Debug, Clone, PartialEq)]
pub enum Piece {
    Text(String),
    /// A file, in base64.
    File(PathBuf),
}

/// How Claude Code is to be started.
#[derive(Debug, Clone, PartialEq)]
pub struct Start {
    pub resume: Option<String>,
    /// A new conversation that goes on after this line of `resume`.
    pub fork_at: Option<String>,
    pub model: Option<String>,
    pub mode: Option<String>,
    pub effort: Option<String>,
}

#[derive(Debug, PartialEq)]
pub enum Do {
    Start(Start),
    Write(Vec<Piece>),
    /// End Claude Code: there is nothing to do.
    Rest,
    ReadTitle,
    ReadFlow {
        call: String,
        run: String,
        agents: Vec<String>,
    },
}

/// Something Claude may not do without the person.
#[derive(Debug)]
pub struct Ask {
    pub id: String,
    pub tool: String,
    pub input: Value,
    pub suggested: Vec<Value>,
    /// The first text of the input.
    pub first: Option<String>,
}

/// Our own requests, by what their answer is for.
enum Request {
    Begin,
    /// The mode to go back to if it is refused.
    Mode(String),
    Title,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Process {
    Off,
    Starts,
    Runs,
}

pub struct Message {
    pub text: String,
    /// In files of ours.
    pub pictures: Vec<Picture>,
    pub cid: Option<String>,
}

/// Written while Claude worked: it goes out when the turn has ended.
pub struct Queued {
    pub message: Message,
    /// It did not end well, so the person gets it back instead.
    pub held: bool,
}

#[derive(Debug, Clone)]
pub struct Fork {
    pub of: String,
    /// The last line that belongs to it.
    pub at: String,
}

pub struct Talk {
    pub chat: Model,
    pub opened: u64,
    pub error: Option<String>,
    /// Claude Code did not start, or stopped with an error.
    pub failed: bool,
    pub asks: Vec<Ask>,
    /// How the list of sessions has it.
    pub shown: Status,
    pub title: Option<String>,
    want_mode: String,
    pub want_model: Option<String>,
    /// Only one that it was opened with: it is told with a command otherwise.
    want_effort: Option<String>,
    process: Process,
    /// What it was started with.
    began: Option<Start>,
    /// Waits for Claude Code to run.
    first: Option<Vec<Piece>>,
    resume: Option<String>,
    fork: Option<Fork>,
    /// The conversation that it began as a fork of.
    pub origin: Option<String>,
    requests: HashMap<String, Request>,
    number: u32,
    queued: Option<Queued>,
    /// The newest IDs that clients gave their messages.
    cids: VecDeque<String>,
    /// Until when it is taken to go on by itself.
    waking: Option<u64>,
    /// Something in the background ended while a turn went on.
    ended_meanwhile: bool,
    flows_at: Option<u64>,
    flows_turn: usize,
    /// It came from Claude Code.
    summary: Option<String>,
    title_at: Option<u64>,
    title_waits: &'static [u64],
    /// This Claude Code makes none when it is asked.
    no_titles: bool,
    pub rests_after: u64,
    /// Since when it could be ended.
    idle: Option<u64>,
    /// It has something that would be gone with it.
    lasting: bool,
    /// Lines that were none of Claude Code.
    pub strange: usize,
    pub todo: Vec<Do>,
}

impl Talk {
    pub fn new(cwd: &str, now: u64) -> Talk {
        Talk {
            chat: Model::new(cwd),
            opened: now,
            error: None,
            failed: false,
            asks: Vec::new(),
            shown: Status::Idle,
            title: None,
            want_mode: "default".into(),
            want_model: None,
            want_effort: None,
            process: Process::Off,
            began: None,
            first: None,
            resume: None,
            fork: None,
            origin: None,
            requests: HashMap::new(),
            number: 0,
            queued: None,
            cids: VecDeque::new(),
            waking: None,
            ended_meanwhile: false,
            flows_at: None,
            flows_turn: 0,
            summary: None,
            title_at: None,
            title_waits: &[],
            no_titles: false,
            rests_after: RESTS_AFTER,
            idle: None,
            lasting: false,
            strange: 0,
            todo: Vec::new(),
        }
    }

    /// It goes on with a conversation that is on disk.
    pub fn resume(&mut self, session: String) {
        self.resume = Some(session);
    }

    pub fn fork(&mut self, fork: Fork) {
        self.origin = Some(fork.of.clone());
        self.fork = Some(fork);
    }

    /// To begin with this one.
    pub fn with_effort(&mut self, level: String) {
        self.chat.effort = Some(level.clone());
        self.want_effort = Some(level);
    }

    /// The ID that Claude Code has for it.
    pub fn session(&self) -> Option<&str> {
        self.chat.session.as_deref().or(self.resume.as_deref())
    }

    /// Whose files there are, while it is a fork that has not begun.
    pub fn is_fork(&self) -> Option<&Fork> {
        self.fork.as_ref()
    }

    pub fn is_starting(&self) -> bool {
        self.process == Process::Starts
    }

    pub fn runs(&self) -> bool {
        self.process == Process::Runs
    }

    pub fn status(&self) -> Status {
        let works = self.chat.busy || self.is_starting() || self.chat.agents_run();
        if !self.asks.is_empty() {
            Status::Blocked
        } else if works || self.waking.is_some() {
            Status::Working
        } else {
            Status::Idle
        }
    }

    fn tell(&mut self) {
        self.shown = self.status();
    }

    fn write(&mut self, line: Value) {
        let line = vec![Piece::Text(line.to_string())];
        self.todo.push(Do::Write(line));
    }

    fn request(&mut self, request: Value, then: Option<Request>) {
        self.number += 1;
        let id = format!("pd-{}", self.number);
        self.write(json!({ "type": "control_request", "request_id": id, "request": request }));
        if let Some(then) = then {
            self.requests.insert(id, then);
        }
    }

    // ---- the person ------------------------------------------------------------

    /// Why a message cannot be sent now. One that is sent into a running turn
    /// would become a part of it.
    pub fn is_taken(&self) -> Option<&'static str> {
        if self.is_starting() {
            Some("starting")
        } else {
            self.chat.busy.then_some("busy")
        }
    }

    pub fn has_sent(&self, cid: &str) -> bool {
        self.cids.iter().any(|known| known == cid)
    }

    pub fn sends(&mut self, cid: &str) {
        if self.cids.len() == CIDS {
            self.cids.pop_front();
        }
        self.cids.push_back(cid.into());
    }

    /// It may be sent again with the same ID.
    pub fn did_not_send(&mut self, cid: &str) {
        self.cids.retain(|known| known != cid);
    }

    pub fn send(&mut self, message: Message, now: u64) {
        let words = message.text.trim();
        if words.is_empty() && message.pictures.is_empty() {
            return;
        }
        if self.title.is_none() && !words.starts_with('/') {
            let (body, files) = split_attached(words);
            // Not the paths, if there are only files.
            let title = if body.trim().is_empty() {
                let names: Vec<&str> = files.into_iter().map(file_name).collect();
                names.join(", ")
            } else {
                words.lines().next().unwrap_or_default().into()
            };
            self.title = Some(super::text::head(&title, TITLE).into());
        }
        self.follow(words);
        let line = said_line(words, &message.pictures);
        self.chat.ask(words, message.pictures, message.cid, now);
        match self.process {
            Process::Runs => self.todo.push(Do::Write(line)),
            Process::Starts => self.first = Some(line),
            Process::Off => {
                self.first = Some(line);
                self.start();
            }
        }
        self.tell();
    }

    /// Commands that change what is shown below the chat, whoever sent them.
    fn follow(&mut self, words: &str) {
        let Some((command, rest)) = words.split_once(char::is_whitespace) else {
            return;
        };
        let rest = rest.trim();
        match command {
            // Only for this process.
            "/add-dir" => self.lasting = true,
            "/model" => {
                let model = rest.split_whitespace().next();
                self.want_model = model.filter(|m| *m != "default").map(str::to_string);
            }
            "/effort" => match rest.split_whitespace().collect::<Vec<_>>()[..] {
                ["ultracode"] | ["ultracode", "on"] => self.chat.ultracode = true,
                ["ultracode", "off"] => self.chat.ultracode = false,
                ["auto"] => (self.chat.effort, self.want_effort) = (None, None),
                [level] if shape::is_level(level) => {
                    self.chat.effort = Some(level.into());
                    if let Some(want) = &mut self.want_effort {
                        *want = level.into();
                    }
                }
                _ => {}
            },
            _ => {}
        }
    }

    fn start(&mut self) {
        self.process = Process::Starts;
        self.lasting = false;
        self.error = None;
        self.failed = false;
        let start = Start {
            resume: match &self.fork {
                Some(fork) => Some(fork.of.clone()),
                None => self.session().map(str::to_string),
            },
            fork_at: self.fork.as_ref().map(|fork| fork.at.clone()),
            model: self.want_model.clone(),
            mode: Some(self.want_mode.clone()).filter(|mode| mode != "default"),
            effort: self.want_effort.clone(),
        };
        self.began = Some(start.clone());
        self.todo.push(Do::Start(start));
    }

    pub fn stop(&mut self) {
        if !self.runs() {
            return;
        }
        self.chat.stopping = true;
        self.hold();
        // Nobody needs an answer to those once the turn has stopped.
        for ask in std::mem::take(&mut self.asks) {
            self.write(denied(&ask.id, "Interrupted by the user.", true));
        }
        self.request(json!({ "subtype": "interrupt" }), None);
        self.tell();
    }

    pub fn set_mode(&mut self, mode: &str) {
        self.want_mode = mode.into();
        let before = std::mem::replace(&mut self.chat.mode, mode.into());
        if self.runs() {
            let request = json!({ "subtype": "set_permission_mode", "mode": mode });
            self.request(request, Some(Request::Mode(before)));
        }
    }

    pub fn set_model(&mut self, model: Option<&str>, now: u64) {
        self.want_model = model.map(str::to_string);
        if !self.runs() {
            // It is started with it.
            return;
        }
        let model = model.unwrap_or("default");
        if self.chat.busy {
            // A command would wait for the end of the turn.
            self.request(json!({ "subtype": "set_model", "model": model }), None);
        } else {
            self.send(Message::new(format!("/model {model}")), now);
        }
    }

    /// `None`: Claude Code decides.
    pub fn set_effort(&mut self, level: Option<&str>, now: u64) {
        if self.is_taken().is_none() {
            let level = level.unwrap_or("auto");
            self.send(Message::new(format!("/effort {level}")), now);
        }
    }

    pub fn set_ultracode(&mut self, on: bool, now: u64) {
        if self.is_taken().is_none() {
            let on = if on { "on" } else { "off" };
            self.send(Message::new(format!("/effort ultracode {on}")), now);
        }
    }

    fn answered(&mut self, id: &str) -> Option<Ask> {
        let at = self.asks.iter().position(|ask| ask.id == id)?;
        let ask = self.asks.remove(at);
        self.tell();
        Some(ask)
    }

    /// `false`: nothing waits under this ID anymore.
    pub fn allow(
        &mut self,
        id: &str,
        always: bool,
        mode: Option<&str>,
        answers: Option<Value>,
    ) -> bool {
        let Some(mut ask) = self.answered(id) else {
            return false;
        };
        let mut rights = if always { ask.suggested } else { Vec::new() };
        self.lasting |= rights.iter().any(|one| one["destination"] == "session");
        if let Some(mode) = mode {
            rights.push(json!({ "type": "setMode", "mode": mode, "destination": "session" }));
            self.chat.mode = mode.into();
            self.want_mode = mode.into();
        }
        if let (Some(answers), Some(input)) = (answers, ask.input.as_object_mut()) {
            input.insert("answers".into(), answers);
        }
        let mut response = json!({ "behavior": "allow", "updatedInput": ask.input });
        if !rights.is_empty() {
            response["updatedPermissions"] = rights.into();
        }
        self.write(answer(&ask.id, response));
        true
    }

    pub fn deny(&mut self, id: &str, why: &str) -> bool {
        let Some(ask) = self.answered(id) else {
            return false;
        };
        let why = match why.trim() {
            "" => "The user declined this action.".into(),
            why => format!("The user said: {why}"),
        };
        self.write(denied(&ask.id, &why, false));
        true
    }

    // ---- a message that waits ----------------------------------------------------

    /// It is sent as soon as Claude has ended what it does. One at a time.
    pub fn queue(&mut self, message: Message, now: u64) {
        self.queued = Some(Queued {
            message,
            held: false,
        });
        self.flush(now);
    }

    /// The person has it back, and may send it again.
    pub fn unqueue(&mut self) -> Option<Message> {
        let message = self.queued.take()?.message;
        if let Some(cid) = &message.cid {
            self.did_not_send(&cid.clone());
        }
        Some(message)
    }

    pub fn queued(&self) -> Option<&Queued> {
        self.queued.as_ref()
    }

    fn hold(&mut self) {
        if let Some(queued) = &mut self.queued {
            queued.held = true;
        }
    }

    fn flush(&mut self, now: u64) -> bool {
        let free = self.is_taken().is_none() && self.waking.is_none();
        let Some(queued) = self.queued.take_if(|queued| free && !queued.held) else {
            return false;
        };
        self.send(queued.message, now);
        true
    }

    // ---- Claude Code ---------------------------------------------------------------

    pub fn started(&mut self, now: u64) {
        self.process = Process::Runs;
        // The conversation has its own ID from now on.
        self.fork = None;
        self.request(json!({ "subtype": "initialize" }), Some(Request::Begin));
        if let Some(line) = self.first.take() {
            self.todo.push(Do::Write(line));
        }
        // Chosen while it was starting.
        if let Some(began) = self.began.take() {
            if began.mode.as_deref().unwrap_or("default") != self.want_mode {
                let mode = self.want_mode.clone();
                self.set_mode(&mode);
            }
            if began.model != self.want_model {
                let model = self.want_model.as_deref().unwrap_or("default");
                self.request(json!({ "subtype": "set_model", "model": model }), None);
            }
        }
        if !self.flush(now) {
            self.tell();
        }
    }

    pub fn did_not_start(&mut self, why: &str, now: u64) {
        self.process = Process::Off;
        self.error = Some(why.into());
        self.failed = true;
        self.first = None;
        self.hold();
        self.chat
            .process_ended(Some(&format!("Could not send: {why}")), now);
        self.tell();
    }

    pub fn ended(&mut self, code: Option<i32>, stderr: &str, now: u64) {
        self.process = Process::Off;
        self.asks.clear();
        self.requests.clear();
        self.waking = None;
        self.hold();
        // What the shell says, one way or the other.
        let not_there = [
            "not found: claude",
            "claude: not found",
            "claude: command not found",
        ];
        let why = if code == Some(127) && not_there.iter().any(|words| stderr.contains(words)) {
            Some(NOT_FOUND.into())
        } else {
            let lines = stderr.trim().split('\n').filter(|line| !line.is_empty());
            let lines: Vec<&str> = lines
                .filter(|l| !l.contains("connectors are disabled"))
                .collect();
            let last = lines[lines.len().saturating_sub(6)..].join("\n");
            let bad = code.is_some_and(|code| code != 0);
            let code = code
                .map(|code| format!(" (exit {code})"))
                .unwrap_or_default();
            (bad || self.chat.busy && !last.is_empty()).then(|| {
                let said = if last.is_empty() {
                    last
                } else {
                    format!("\n{last}")
                };
                format!("Claude Code stopped{code}.{said}")
            })
        };
        self.failed = why.is_some();
        self.chat.process_ended(why.as_deref(), now);
        self.tell();
    }

    pub fn line(&mut self, line: &str, now: u64) {
        // Also what a person changes comes to a word of Claude Code.
        self.idle = None;
        match said::live(line) {
            // The greeting of a shell, say.
            None => self.strange += 1,
            Some(Said::Wants { id, what, first }) => self.asked(id, what, first),
            Some(Said::Answers { id, answer }) => self.answer(&id, answer),
            Some(said) => self.heard(said, line.len(), now),
        }
    }

    fn asked(&mut self, id: String, mut what: Value, first: Option<String>) {
        if what["subtype"] != "can_use_tool" {
            let error = format!(
                "{} is not supported by Playdown",
                any_text(&what["subtype"])
            );
            let response = json!({ "subtype": "error", "request_id": id, "error": error });
            return self.write(json!({ "type": "control_response", "response": response }));
        }
        let suggested = match what["permission_suggestions"].take() {
            Value::Array(all) => all,
            _ => Vec::new(),
        };
        let input = match what["input"].take() {
            Value::Null => json!({}),
            input => input,
        };
        self.asks.push(Ask {
            id,
            tool: what["tool_name"].as_str().unwrap_or("Tool").into(),
            input,
            suggested,
            first,
        });
        self.tell();
    }

    fn answer(&mut self, id: &str, answer: Result<Value, String>) {
        match (self.requests.remove(id), answer) {
            (Some(Request::Begin), Ok(said)) => {
                if said["commands"].is_array() {
                    self.chat.commands = commands(&said["commands"]);
                    self.chat.commands_version += 1;
                }
                if said["models"].is_array() {
                    self.chat.offered = models(&said["models"]);
                }
            }
            // Without one, as at a limit, it is asked again after the next turn.
            (Some(Request::Title), Ok(said)) => {
                let title = said["title"].as_str().map(str::trim);
                if let Some(title) = title.filter(|title| !title.is_empty()) {
                    self.is_called(super::text::head(title, 80).into());
                }
            }
            (Some(Request::Title), Err(_)) => self.no_titles = true,
            (Some(Request::Mode(before)), Err(why)) => {
                self.want_mode.clone_from(&before);
                self.chat.mode = before;
                self.error = Some(format!("Could not switch mode: {why}"));
            }
            _ => {}
        }
    }

    fn heard(&mut self, said: Said, size: usize, now: u64) {
        let before = self.status();
        let behind = self.chat.agents_behind();
        let (is_end, bad, cut_short) = match &said {
            Said::Ended(end) => {
                let cut_short = end.wrong.as_ref().is_some_and(|wrong| wrong.cut_short);
                (true, end.error || end.wrong.is_some(), cut_short)
            }
            _ => (false, false, false),
        };
        if matches!(&said, Said::Task(task) if !task.inside) && self.flows_at.is_none() {
            self.flows_at = Some(now + FLOWS);
        }
        if let Said::Reply(reply) = &said {
            let lasts = |block: &Block| matches!(block, Block::Tool { name, .. } if LASTING.contains(&name.as_str()));
            self.lasting |= reply.blocks.iter().any(lasts);
        }
        self.chat.take(said, size, now);
        let ended = self.chat.agents_behind() < behind;
        if self.chat.busy {
            self.waking = None;
            self.ended_meanwhile |= ended;
        } else if ended || is_end && self.ended_meanwhile {
            self.ended_meanwhile = false;
            // Nothing follows when the person has stopped it.
            self.waking = (!self.chat.stopping).then_some(now + WAKES);
        }
        if is_end {
            if bad && !(self.chat.stopping && cut_short) {
                self.hold();
            }
            if !self.flush(now) {
                self.shown = match self.status() {
                    Status::Idle => Status::Done,
                    other => other,
                };
            }
            if self.title_at.is_none() && self.session().is_some() {
                let first = self.summary.is_none();
                self.title_waits = if first { FIRST_TITLE } else { NEXT_TITLE };
                self.wait_for_title(now);
            }
        } else if !self.flush(now) && self.status() != before {
            self.tell();
        }
    }

    fn wait_for_title(&mut self, now: u64) {
        let next = self.title_waits.split_first();
        self.title_at = next.map(|(wait, _)| now + wait);
        self.title_waits = next.map_or(&[], |(_, rest)| rest);
    }

    /// The answer to [`Do::ReadTitle`].
    pub fn has_title(&mut self, title: Option<String>, now: u64) {
        match title {
            Some(title) => {
                self.title_at = None;
                self.is_called(title);
            }
            None if self.asks_for_title() => self.title_at = None,
            None => self.wait_for_title(now),
        }
    }

    fn is_called(&mut self, title: String) {
        if self.summary.as_ref() != Some(&title) {
            self.summary = Some(title.clone());
            self.title = Some(title);
        }
    }

    /// The title that Claude gave it, as far as it is known here.
    pub fn summary(&self) -> Option<&str> {
        self.summary.as_deref()
    }

    /// `false`: none is to be had this way. A fork keeps the name it got from us.
    fn asks_for_title(&mut self) -> bool {
        if self.summary.is_some() || self.no_titles || self.origin.is_some() || !self.runs() {
            return false;
        }
        if self
            .requests
            .values()
            .any(|one| matches!(one, Request::Title))
        {
            return true;
        }
        let said = self
            .chat
            .turns
            .iter()
            .filter_map(|turn| turn.person.as_ref());
        let said = said.filter(|person| person.command.is_none());
        let said: Vec<&str> = said.map(|person| person.text.as_str()).collect();
        let about = said.join("\n\n");
        let about = super::text::head(about.trim(), ABOUT);
        if about.is_empty() {
            return false;
        }
        // It also keeps it in the file of the conversation: for the list of past
        // ones, and for Claude Code in a terminal.
        let request =
            json!({ "subtype": "generate_session_title", "description": about, "persist": true });
        self.request(request, Some(Request::Title));
        true
    }

    // ---- time --------------------------------------------------------------------

    /// When [`Talk::tick`] has something to do.
    pub fn next(&self) -> Option<u64> {
        let title = self.title_at.filter(|at| *at < u64::MAX);
        [self.waking, self.flows_at, title, self.rests_at()]
            .into_iter()
            .flatten()
            .min()
    }

    pub fn tick(&mut self, now: u64) {
        let due = |at: Option<u64>| at.is_some_and(|at| at <= now);
        if due(self.waking) {
            self.waking = None;
            if !self.flush(now) {
                self.tell();
            }
        }
        if due(self.flows_at) {
            self.look_at_flows(now);
        }
        if due(self.title_at) {
            // Until its answer is there.
            self.title_at = Some(u64::MAX);
            self.todo.push(Do::ReadTitle);
        }
        if due(self.rests_at()) && self.may_rest() {
            self.rest(now);
        }
    }

    /// To be called after everything that happens.
    pub fn settle(&mut self, now: u64) {
        self.idle = self.may_rest().then(|| self.idle.unwrap_or(now));
    }

    fn rests_at(&self) -> Option<u64> {
        Some(self.idle? + self.rests_after)
    }

    /// Nothing goes on, here or in the background, nobody is waited for, and it can
    /// be started again just as it is.
    fn may_rest(&self) -> bool {
        let quiet = self.status() == Status::Idle && self.chat.running.is_empty();
        let again = self.session().is_some() && shape::is_mode(&self.chat.mode);
        self.runs() && quiet && again && !self.lasting && !self.chat.ultracode
    }

    fn rest(&mut self, now: u64) {
        // From here on a message starts it again.
        self.process = Process::Off;
        self.requests.clear();
        // As they are by now. Claude changes the mode as well.
        self.want_mode.clone_from(&self.chat.mode);
        if self.chat.effort.is_some() {
            self.want_effort.clone_from(&self.chat.effort);
        }
        self.chat.process_ended(None, now);
        self.todo.push(Do::Rest);
    }

    fn look_at_flows(&mut self, now: u64) {
        self.flows_turn += 1;
        let mut any = false;
        for (tool, flow) in self.chat.flows().filter(|(_, flow)| flow.runs()) {
            any = true;
            let runs = flow.agents.iter().filter(|agent| agent.runs());
            let mut agents: Vec<String> = runs.filter_map(|agent| agent.id.clone()).collect();
            if agents.len() > AGENTS {
                // In turns.
                let from = self.flows_turn * AGENTS % agents.len();
                agents.rotate_left(from);
                agents.truncate(AGENTS);
            }
            if let (Some(run), false) = (&flow.run, agents.is_empty()) {
                self.todo.push(Do::ReadFlow {
                    call: tool.id.clone(),
                    run: run.clone(),
                    agents,
                });
            }
        }
        self.flows_at = any.then_some(now + FLOWS);
    }

    /// The answer to [`Do::ReadFlow`].
    pub fn has_flow(&mut self, call: &str, disk: &OnDisk) {
        self.chat.flow_read(call, disk, false);
    }

    // ---- where another one begins ----------------------------------------------------

    /// A fork with what came before the turn `key`. `Ok(None)`: that is nothing.
    pub fn fork_from(&self, key: Option<&str>) -> Result<Option<Fork>, &'static str> {
        match key {
            Some(key) => self.fork_before(key),
            None => self.fork_whole(),
        }
    }

    pub fn fork_before(&self, key: &str) -> Result<Option<Fork>, &'static str> {
        let number = |key: &str| key.strip_prefix('k')?.parse::<u32>().ok();
        let is = number(key).ok_or("gone")?;
        let kept = self.chat.turns.iter().position(|turn| turn.key == is);
        let gone = || self.chat.gone.iter().position(|turn| turn.key == is);
        let is_said = kept.is_some_and(|at| self.chat.turns[at].person.is_some());
        let ix = match (kept, is_said) {
            (Some(at), true) => self.chat.gone.len() + at,
            (Some(_), false) => return Err("gone"),
            (None, _) => gone().ok_or("gone")?,
        };
        self.fork_at(ix)
    }

    /// With all of it.
    pub fn fork_whole(&self) -> Result<Option<Fork>, &'static str> {
        self.fork_at(self.chat.gone.len() + self.chat.turns.len())
    }

    fn fork_at(&self, end: usize) -> Result<Option<Fork>, &'static str> {
        let lasts = self.chat.gone.iter().map(|turn| turn.last.as_ref());
        let lasts = lasts.chain(self.chat.turns.iter().map(|turn| turn.last.as_ref()));
        match lasts.take(end).flatten().last() {
            // One that has not begun has the lines of the one it comes from.
            Some(at) => match self.session().or(self.origin.as_deref()) {
                Some(of) => Ok(Some(Fork {
                    of: of.into(),
                    at: at.clone(),
                })),
                None => Err("empty"),
            },
            None if self.chat.truncated => Err("unloaded"),
            None => Ok(None),
        }
    }
}

impl Message {
    pub fn new(text: String) -> Message {
        Message {
            text,
            pictures: Vec::new(),
            cid: None,
        }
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
fn said_line(words: &str, pictures: &[Picture]) -> Vec<Piece> {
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
    for picture in pictures {
        let mime = Value::from(picture.mime.as_str());
        content += &format!(
            r#"{{"type":"image","source":{{"type":"base64","media_type":{mime},"data":"{HERE}"}}}},"#
        );
    }
    content += &format!(r#"{{"type":"text","text":{words}}}]"#);
    // JSON has no such character in it.
    let line = line(&content);
    let mut texts = line.split(HERE);
    let mut pieces = vec![Piece::Text(texts.next().unwrap_or_default().into())];
    for (text, picture) in texts.zip(pictures) {
        if let Some(file) = picture.file() {
            pieces.push(Piece::File(file.into()));
        }
        pieces.push(Piece::Text(text.into()));
    }
    pieces
}

fn commands(said: &Value) -> Vec<Command> {
    let all = said.as_array().into_iter().flatten().take(shape::COMMANDS);
    let all = all.map(|command| Command {
        name: clip(text(&command["name"]), 80),
        hint: clip(text(&command["argumentHint"]), 400),
        about: clip(text(&command["description"]), 400),
    });
    all.collect()
}

fn models(said: &Value) -> Vec<Offered> {
    let all = said.as_array().into_iter().flatten().take(50);
    let all = all.map(|model| Offered {
        value: clip(text(&model["value"]), 80),
        name: clip(text(&model["displayName"]), 120),
        about: clip(text(&model["description"]), 300),
    });
    all.collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const DONE: &str = r#"{"type":"result","subtype":"success","is_error":false}"#;
    const FAILED: &str = r#"{"type":"result","subtype":"success","is_error":true}"#;
    const STOPPED: &str = r#"{"type":"result","subtype":"error_during_execution","is_error":true}"#;

    /// What the person says to Claude, of all there is to do.
    fn sent(talk: &mut Talk) -> Vec<String> {
        let mut sent = Vec::new();
        loop {
            let todo = std::mem::take(&mut talk.todo);
            if todo.is_empty() {
                return sent;
            }
            for one in todo {
                match one {
                    Do::Start(_) => talk.started(0),
                    Do::Write(pieces) => {
                        let [Piece::Text(line)] = &pieces[..] else {
                            panic!("no files here");
                        };
                        let line: Value = serde_json::from_str(line).unwrap();
                        if line["type"] == "user" {
                            sent.push(line["message"]["content"].as_str().unwrap().into());
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    fn says(talk: &mut Talk, text: &str) {
        talk.send(Message::new(text.into()), 0);
    }

    fn waits(talk: &mut Talk, text: &str) {
        talk.queue(Message::new(text.into()), 0);
    }

    fn queued(talk: &Talk) -> Option<&'static str> {
        let held = talk.queued()?.held;
        Some(if held { "held" } else { "waits" })
    }

    #[test]
    fn a_message_waits_for_the_end_of_the_turn() {
        let mut talk = Talk::new("/w", 0);
        says(&mut talk, "one");
        assert_eq!(sent(&mut talk), ["one"]);
        waits(&mut talk, "two");
        assert_eq!((queued(&talk), sent(&mut talk).len()), (Some("waits"), 0));
        talk.line(DONE, 0);
        assert_eq!(sent(&mut talk), ["two"]);
        // Nobody is told of an end in between.
        assert_eq!((queued(&talk), talk.shown), (None, Status::Working));
        talk.line(DONE, 0);
        assert_eq!(talk.shown, Status::Done);
        // With nothing to wait for it goes at once.
        waits(&mut talk, "three");
        assert_eq!(sent(&mut talk), ["three"]);
    }

    #[test]
    fn a_message_waits_for_claude_code_to_start() {
        let mut talk = Talk::new("/w", 0);
        says(&mut talk, "one");
        waits(&mut talk, "two");
        assert_eq!(talk.is_taken(), Some("starting"));
        talk.did_not_start("no claude", 0);
        assert_eq!(queued(&talk), Some("held"));
        assert_eq!(talk.unqueue().unwrap().text, "two");
        assert_eq!(queued(&talk), None);
        assert_eq!(talk.shown, Status::Idle);
    }

    #[test]
    fn a_stop_gives_back_what_waited() {
        let mut talk = Talk::new("/w", 0);
        says(&mut talk, "one");
        sent(&mut talk);
        waits(&mut talk, "two");
        talk.stop();
        assert_eq!(queued(&talk), Some("held"));
        talk.unqueue();
        // What is written after the stop is what comes next.
        waits(&mut talk, "do this instead");
        talk.line(STOPPED, 0);
        assert_eq!(sent(&mut talk), ["do this instead"]);
    }

    #[test]
    fn a_bad_end_gives_back_what_waited() {
        let ends: [fn(&mut Talk); 3] = [
            |talk| talk.line(STOPPED, 0),
            |talk| talk.line(FAILED, 0),
            |talk| talk.ended(Some(1), "", 0),
        ];
        for end in ends {
            let mut talk = Talk::new("/w", 0);
            says(&mut talk, "one");
            sent(&mut talk);
            waits(&mut talk, "two");
            end(&mut talk);
            assert_eq!((queued(&talk), sent(&mut talk).len()), (Some("held"), 0));
        }
    }

    #[test]
    fn the_first_message_is_the_title() {
        for (text, title) in [
            ("Fix it\nplease\n\nAttached file: /a/b.pdf", "Fix it"),
            ("Attached files: /a/b.pdf, /a/c.csv", "b.pdf, c.csv"),
            ("Attached file: see below", "Attached file: see below"),
        ] {
            let mut talk = Talk::new("/w", 0);
            says(&mut talk, "/help");
            assert_eq!(talk.title, None);
            talk.did_not_start("", 0);
            says(&mut talk, text);
            assert_eq!(talk.title.as_deref(), Some(title));
        }
    }

    #[test]
    fn what_is_chosen_while_it_starts_counts() {
        let mut talk = Talk::new("/w", 0);
        says(&mut talk, "one");
        assert!(matches!(&talk.todo[..], [Do::Start(start)] if start.mode.is_none()));
        talk.todo.clear();
        talk.set_mode("plan");
        talk.set_model(Some("opus"), 0);
        talk.started(0);
        let all = format!("{:?}", talk.todo);
        assert!(all.contains("set_permission_mode") && all.contains("set_model"));
        // Those that it was started with are not said again.
        talk.ended(Some(0), "", 0);
        says(&mut talk, "two");
        assert!(
            matches!(&talk.todo.last(), Some(Do::Start(start)) if start.mode.as_deref() == Some("plan"))
        );
        talk.todo.clear();
        talk.started(0);
        assert_eq!(talk.todo.len(), 2);
    }

    #[test]
    fn a_title_is_asked_for_until_it_is_there() {
        let mut talk = Talk::new("/w", 0);
        talk.resume("s".into());
        talk.no_titles = true;
        says(&mut talk, "one");
        sent(&mut talk);
        talk.line(DONE, 0);
        assert_eq!(talk.next(), Some(1_500));
        talk.tick(1_500);
        assert_eq!(talk.todo, [Do::ReadTitle]);
        assert_eq!(talk.next(), None);
        talk.has_title(None, 1_600);
        assert_eq!(talk.next(), Some(5_600));
        talk.tick(5_600);
        talk.has_title(Some("Sums".into()), 5_600);
        assert_eq!((talk.title.as_deref(), talk.next()), (Some("Sums"), None));
        // Later once, for a newer one.
        says(&mut talk, "two");
        talk.line(DONE, 10_000);
        assert_eq!(talk.next(), Some(13_000));
        talk.tick(13_000);
        talk.has_title(None, 13_000);
        assert_eq!((talk.title.as_deref(), talk.next()), (Some("Sums"), None));
    }

    #[test]
    fn claude_is_asked_for_a_title_when_the_file_has_none() {
        let asked = |talk: &mut Talk| {
            let todo = std::mem::take(&mut talk.todo);
            todo.into_iter().find_map(|one| {
                let Do::Write(pieces) = one else { return None };
                let [Piece::Text(line)] = &pieces[..] else {
                    return None;
                };
                let line: Value = serde_json::from_str(line).unwrap();
                let is = line["request"]["subtype"] == "generate_session_title";
                is.then(|| {
                    (
                        line["request_id"].as_str().unwrap().to_string(),
                        line["request"].clone(),
                    )
                })
            })
        };
        let says_title = |talk: &mut Talk, id: &str, title: Value| {
            let response =
                json!({ "subtype": "success", "request_id": id, "response": { "title": title } });
            talk.line(
                &json!({ "type": "control_response", "response": response }).to_string(),
                0,
            );
        };
        let turn = |talk: &mut Talk, text: &str| {
            says(talk, text);
            sent(talk);
            talk.line(r#"{"type":"system","subtype":"init","session_id":"s1"}"#, 0);
            talk.line(DONE, 0);
            talk.tick(1_500.max(talk.next().unwrap_or(0)));
            talk.todo.clear();
            talk.has_title(None, 1_500);
        };
        let mut talk = Talk::new("/w", 0);
        turn(&mut talk, "pls fix the login thing");
        let (id, request) = asked(&mut talk).unwrap();
        assert_eq!(request["description"], "pls fix the login thing");
        assert_eq!(request["persist"], true);
        // At a limit there is none: again after the next turn, not before.
        says_title(&mut talk, &id, Value::Null);
        assert_eq!(talk.title.as_deref(), Some("pls fix the login thing"));
        assert_eq!(asked(&mut talk), None);
        turn(&mut talk, "and the logout");
        let (id, request) = asked(&mut talk).unwrap();
        assert_eq!(
            request["description"],
            "pls fix the login thing\n\nand the logout"
        );
        says_title(&mut talk, &id, "Fix login and logout".into());
        assert_eq!(talk.title.as_deref(), Some("Fix login and logout"));
        // It has one now.
        turn(&mut talk, "thanks");
        assert_eq!(asked(&mut talk), None);
        assert_eq!(talk.title.as_deref(), Some("Fix login and logout"));

        // An older Claude Code does not know the question.
        let mut talk = Talk::new("/w", 0);
        turn(&mut talk, "one");
        let (id, _) = asked(&mut talk).unwrap();
        let response = json!({ "subtype": "error", "request_id": id, "error": "Unsupported" });
        talk.line(
            &json!({ "type": "control_response", "response": response }).to_string(),
            0,
        );
        turn(&mut talk, "two");
        assert_eq!(
            (asked(&mut talk), talk.title.as_deref()),
            (None, Some("one"))
        );
    }

    /// One that has answered, at 0.
    fn answered() -> Talk {
        let mut talk = Talk::new("/w", 0);
        talk.rests_after = 1_000;
        says(&mut talk, "one");
        sent(&mut talk);
        talk.line(r#"{"type":"system","subtype":"init","session_id":"s1"}"#, 0);
        talk.line(DONE, 0);
        talk.has_title(Some("One".into()), 0);
        talk.settle(0);
        talk
    }

    #[test]
    fn without_anything_to_do_claude_code_ends() {
        let mut talk = answered();
        assert_eq!(talk.next(), Some(1_000));
        // With every word of Claude Code the time begins anew.
        talk.set_mode("plan");
        talk.set_effort(Some("high"), 400);
        talk.line(DONE, 500);
        talk.has_title(None, 500);
        talk.settle(500);
        talk.tick(1_000);
        assert!(talk.runs());
        talk.todo.clear();
        talk.tick(1_500);
        assert_eq!(
            (&talk.todo[..], talk.shown),
            (&[Do::Rest][..], Status::Done)
        );
        talk.settle(1_500);
        assert_eq!((talk.runs(), talk.next()), (false, None));
        assert_eq!(talk.error, None);
        // And goes on as it was.
        talk.todo.clear();
        says(&mut talk, "two");
        let [Do::Start(start)] = &talk.todo[..] else {
            panic!("{:?}", talk.todo);
        };
        assert_eq!(start.resume.as_deref(), Some("s1"));
        assert_eq!(start.mode.as_deref(), Some("plan"));
        assert_eq!(start.effort.as_deref(), Some("high"));
        assert_eq!(sent(&mut talk), ["two"]);
        assert_eq!(talk.shown, Status::Working);
    }

    #[test]
    fn claude_code_does_not_end_while_there_is_something() {
        let command = r#"{"type":"system","subtype":"background_tasks_changed","tasks":[{"task_id":"b1","task_type":"local_bash","description":"npm run dev"}]}"#;
        let tool = |name: &str| {
            format!(
                r#"{{"type":"assistant","message":{{"id":"m","content":[{{"type":"tool_use","id":"t","name":"{name}","input":{{}}}}]}}}}"#
            )
        };
        let asks = |to: &str| {
            format!(
                r#"{{"type":"control_request","request_id":"r","request":{{"subtype":"can_use_tool","tool_name":"Bash","input":{{}},"permission_suggestions":[{{"type":"addRules","destination":"{to}"}}]}}}}"#
            )
        };
        let rests = |change: &dyn Fn(&mut Talk)| {
            let mut talk = answered();
            change(&mut talk);
            talk.settle(0);
            talk.tick(900);
            talk.settle(900);
            talk.tick(5_000);
            !talk.runs()
        };
        assert!(rests(&|_| {}));
        assert!(!rests(&|talk| says(talk, "two")), "a turn");
        assert!(!rests(&|talk| talk.line(command, 0)), "a command");
        assert!(!rests(&|talk| talk.line(&asks("session"), 0)), "a question");
        for (to, ends) in [("session", false), ("localSettings", true)] {
            let allow = |talk: &mut Talk| {
                talk.line(&asks(to), 0);
                assert!(talk.allow("r", true, None, None));
            };
            assert_eq!(rests(&allow), ends, "{to}");
        }
        for (name, ends) in [
            ("ScheduleWakeup", false),
            ("CronCreate", false),
            ("Read", true),
        ] {
            assert_eq!(rests(&|talk| talk.line(&tool(name), 0)), ends, "{name}");
        }
        for text in ["/add-dir /other", "/effort ultracode"] {
            let done = |talk: &mut Talk| {
                says(talk, text);
                talk.line(DONE, 0);
                talk.has_title(None, 0);
            };
            assert!(!rests(&done), "{text}");
        }
    }

    #[test]
    fn a_fork_begins_after_the_last_answer() {
        let mut talk = Talk::new("/w", 0);
        assert!(matches!(talk.fork_whole(), Ok(None)));
        says(&mut talk, "one");
        sent(&mut talk);
        talk.line(
            r#"{"type":"assistant","uuid":"u1","message":{"content":[]}}"#,
            0,
        );
        assert!(matches!(talk.fork_whole(), Err("empty")));
        talk.line(r#"{"type":"system","subtype":"init","session_id":"s1"}"#, 0);
        talk.line(DONE, 0);
        says(&mut talk, "two");
        let keys: Vec<String> = talk.chat.turns.iter().map(|t| shape::key(t.key)).collect();
        let fork = talk.fork_before(&keys[1]).unwrap().unwrap();
        assert_eq!((fork.of.as_str(), fork.at.as_str()), ("s1", "u1"));
        assert!(matches!(talk.fork_before(&keys[0]), Ok(None)));
        assert!(matches!(talk.fork_before("k99"), Err("gone")));
        assert!(matches!(talk.fork_before("x"), Err("gone")));
    }
}
