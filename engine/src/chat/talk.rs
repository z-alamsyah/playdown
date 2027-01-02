//! One conversation: what the person asks for, what the agent says, and what is
//! to be done next. It does nothing by itself: what it wants is in `todo`,
//! and the time comes from outside.

use super::agent::{Agent, Speaks};
use super::event::{Ask, Block, Change, Choice, Heard, Piece, Said, Start, Tell};
use super::flow::OnDisk;
use super::model::{Model, Picture};
use super::tools::{file_name, split_attached};
use serde_json::Value;
use std::collections::VecDeque;
use std::path::PathBuf;

/// How long an agent may take to go on after something in the background has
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
/// An agent is ended when it had nothing to do for so long. It takes some hundred MB,
/// and goes on with the next message as if it had been there.
pub const RESTS_AFTER: u64 = 30 * 60 * 1000;
/// What an agent does by itself is over when nothing was heard of it for so long.
const LINGERS: u64 = 5_000;
/// IDs of messages that are remembered.
const CIDS: usize = 200;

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

#[derive(Debug, PartialEq)]
pub enum Do {
    Start(Start),
    Write(Vec<Piece>),
    /// End the agent: there is nothing to do.
    Rest,
    /// The same if nothing of what it has started since [`Do::Knows`] still runs.
    /// The answer is [`Talk::may_end`].
    MayRest,
    /// What it has started by now belongs to it.
    Knows,
    /// End it, and say that it did not end by itself ([`Talk::ended`]).
    End,
    ReadTitle,
    ReadFlow {
        call: String,
        run: String,
        agents: Vec<String>,
    },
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

/// Written while the agent worked: it goes out when the turn has ended.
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
    agent: &'static Agent,
    speaks: Box<dyn Speaks>,
    pub opened: u64,
    pub error: Option<String>,
    /// The agent did not start, or stopped with an error.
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
    /// Waits for the agent to be ready: the text, and its pictures.
    first: Option<(String, Vec<(String, PathBuf)>)>,
    resume: Option<String>,
    fork: Option<Fork>,
    /// The conversation that it began as a fork of.
    pub origin: Option<String>,
    queued: Option<Queued>,
    /// The newest IDs that clients gave their messages.
    cids: VecDeque<String>,
    /// Until when it is taken to go on by itself.
    waking: Option<u64>,
    /// Something in the background ended while a turn went on.
    ended_meanwhile: bool,
    /// When something that it does by itself is taken to be over.
    lingers: Option<u64>,
    /// When it is not waited for any longer.
    gives_up: Option<u64>,
    gave_up: bool,
    flows_at: Option<u64>,
    flows_turn: usize,
    /// It came from the agent.
    summary: Option<String>,
    title_at: Option<u64>,
    title_waits: &'static [u64],
    /// It was asked for one, and has not answered yet.
    title_asked: bool,
    /// This one makes none when it is asked.
    no_titles: bool,
    pub rests_after: u64,
    /// Since when it could be ended.
    idle: Option<u64>,
    /// It has something that would be gone with it.
    lasting: bool,
    /// Lines that were none of the agent.
    pub strange: usize,
    pub todo: Vec<Do>,
}

impl Talk {
    pub fn new(agent: &'static Agent, cwd: &str, now: u64) -> Talk {
        Talk {
            chat: Model::new(agent, cwd),
            agent,
            speaks: (agent.speaks)(cwd),
            opened: now,
            error: None,
            failed: false,
            asks: Vec::new(),
            shown: Status::Idle,
            title: None,
            want_mode: agent.mode.into(),
            want_model: None,
            want_effort: None,
            process: Process::Off,
            began: None,
            first: None,
            resume: None,
            fork: None,
            origin: None,
            queued: None,
            cids: VecDeque::new(),
            waking: None,
            ended_meanwhile: false,
            lingers: None,
            gives_up: None,
            gave_up: false,
            flows_at: None,
            flows_turn: 0,
            summary: None,
            title_at: None,
            title_waits: &[],
            title_asked: false,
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

    /// Nothing of its conversation can be shown before the agent runs.
    fn is_unread(&self) -> bool {
        !self.agent.has_files && self.resume.is_some() && self.chat.session.is_none()
    }

    /// Someone looks at it. What an agent offers, and what was said before, is only
    /// known from itself when it has no files.
    pub fn is_seen(&mut self, now: u64) {
        let knows = self.agent.has_files || self.chat.session.is_some();
        if !knows && !self.failed && self.process == Process::Off {
            self.start(now);
            self.tell();
        }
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

    /// The ID that the agent has for it.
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

    fn says(&mut self, what: Tell, now: u64) {
        let heard = self.speaks.tell(what);
        self.hears(heard, 0, now);
    }

    fn hears(&mut self, heard: Heard, size: usize, now: u64) {
        self.todo.extend(heard.write.into_iter().map(Do::Write));
        for said in heard.said {
            self.heard(said, size, now);
        }
    }

    // ---- the person ------------------------------------------------------------

    /// Why a message cannot be sent now. One that is sent into a running turn
    /// would become a part of it.
    pub fn is_taken(&self) -> Option<&'static str> {
        // It may also have been started only to be looked at.
        if self.is_starting() && (self.first.is_some() || self.queued.is_some()) {
            Some("starting")
        } else {
            (self.chat.busy && self.lingers.is_none()).then_some("busy")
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
        if self.is_unread() {
            // It comes after all that was said before.
            self.queued = Some(Queued {
                message,
                held: false,
            });
            if self.process == Process::Off {
                self.start(now);
            }
            return self.tell();
        }
        if self.lingers.is_some() {
            self.is_over(now);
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
        if let Some(change) = self.speaks.follows(words) {
            self.follow(change);
        }
        let file = |picture: &Picture| Some((picture.mime.clone(), picture.file()?.into()));
        let pictures = message.pictures.iter().filter_map(file).collect();
        let text = words.to_string();
        self.chat.ask(words, message.pictures, message.cid, now);
        match self.process {
            Process::Runs => self.says(Tell::Say { text, pictures }, now),
            Process::Starts => self.first = Some((text, pictures)),
            Process::Off => {
                self.first = Some((text, pictures));
                self.start(now);
            }
        }
        self.tell();
    }

    /// What a command changes of what is shown below the chat, whoever sent it.
    fn follow(&mut self, change: Change) {
        match change {
            Change::Mode(mode) => {
                self.want_mode.clone_from(&mode);
                self.chat.mode = mode;
            }
            Change::Lasts => self.lasting = true,
            Change::Model(model) => self.want_model = model,
            Change::Ultracode(on) => self.chat.ultracode = on,
            Change::Effort(None) => (self.chat.effort, self.want_effort) = (None, None),
            Change::Effort(level) => {
                self.chat.effort.clone_from(&level);
                if self.want_effort.is_some() {
                    self.want_effort = level;
                }
            }
        }
    }

    fn start(&mut self, now: u64) {
        self.process = Process::Starts;
        self.gives_up = self.agent.patience.as_ref().map(|most| now + most.starts);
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
            mode: Some(self.want_mode.clone()).filter(|mode| mode != self.agent.mode),
            effort: self.want_effort.clone(),
            again: self.is_unread(),
            lists: None,
        };
        self.began = Some(start.clone());
        self.todo.push(Do::Start(start));
    }

    pub fn stop(&mut self, now: u64) {
        if !self.runs() {
            return;
        }
        self.chat.stopping = true;
        self.hold();
        self.asks.clear();
        self.says(Tell::Stop, now);
        if self.lingers.is_some() {
            // It does not say that it has stopped either.
            self.is_over(now);
        } else if self.chat.busy {
            self.gives_up = self.agent.patience.as_ref().map(|most| now + most.stops);
        }
        self.tell();
    }

    pub fn set_mode(&mut self, mode: &str, now: u64) {
        self.want_mode = mode.into();
        let from = std::mem::replace(&mut self.chat.mode, mode.into());
        if self.runs() {
            self.says(Tell::Mode { to: mode, from }, now);
        }
    }

    pub fn set_model(&mut self, model: Option<&str>, now: u64) {
        self.want_model = model.map(str::to_string);
        if !self.runs() {
            // It is started with it.
            return;
        }
        // A command would wait for the end of the turn.
        let command = self.speaks.command(Choice::Model(model));
        match command.filter(|_| !self.chat.busy) {
            Some(command) => self.send(Message::new(command), now),
            None => self.says(Tell::Model(model), now),
        }
    }

    /// `None`: the agent decides.
    pub fn set_effort(&mut self, level: Option<&str>, now: u64) {
        let what = Choice::Effort(level);
        if self.speaks.command(what).is_some() {
            return self.choose(what, now);
        }
        self.follow(Change::Effort(level.map(str::to_string)));
        self.want_effort.clone_from(&self.chat.effort);
        if self.runs() {
            self.says(Tell::Effort(level), now);
        }
    }

    pub fn set_ultracode(&mut self, on: bool, now: u64) {
        self.choose(Choice::Ultracode(on), now);
    }

    fn choose(&mut self, what: Choice, now: u64) {
        if self.is_taken().is_none() {
            if let Some(command) = self.speaks.command(what) {
                self.send(Message::new(command), now);
            }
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
        now: u64,
    ) -> bool {
        let Some(asked) = self.answered(id) else {
            return false;
        };
        self.lasting |= always && asked.always.is_some_and(|always| always.lasts);
        if let Some(mode) = mode {
            self.chat.mode = mode.into();
            self.want_mode = mode.into();
        }
        let ask = id;
        let allow = Tell::Allow {
            ask,
            always,
            mode,
            answers,
        };
        self.says(allow, now);
        true
    }

    pub fn deny(&mut self, id: &str, why: &str, now: u64) -> bool {
        if self.answered(id).is_none() {
            return false;
        }
        let (ask, why) = (id, why.trim());
        self.says(Tell::Deny { ask, why }, now);
        if !why.is_empty() && !self.agent.hears_why {
            self.adds(why, now);
        }
        true
    }

    // ---- a message that waits ----------------------------------------------------

    /// It is sent as soon as the agent has ended what it does. One at a time.
    pub fn queue(&mut self, message: Message, now: u64) {
        self.queued = Some(Queued {
            message,
            held: false,
        });
        self.flush(now);
    }

    /// It comes before what waits already.
    fn adds(&mut self, words: &str, now: u64) {
        match &mut self.queued {
            Some(queued) => queued.message.text = format!("{words}\n\n{}", queued.message.text),
            None => self.queue(Message::new(words.into()), now),
        }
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

    // ---- the agent ------------------------------------------------------------------

    /// Its process runs.
    pub fn started(&mut self, now: u64) {
        // The conversation has its own ID from now on.
        self.fork = None;
        let how = self.began.clone().unwrap_or_default();
        let heard = self.speaks.begins(&how);
        self.hears(heard, 0, now);
    }

    /// It can be spoken to.
    fn is_ready(&mut self, now: u64) {
        self.process = Process::Runs;
        self.gives_up = None;
        if !self.agent.tells_all {
            self.todo.push(Do::Knows);
        }
        if self.agent.chosen_first {
            self.choose_again(now);
        }
        if let Some((text, pictures)) = self.first.take() {
            self.says(Tell::Say { text, pictures }, now);
        }
        self.choose_again(now);
        if !self.flush(now) {
            self.tell();
        }
    }

    /// What was chosen while it was starting.
    fn choose_again(&mut self, now: u64) {
        let Some(began) = self.began.take() else {
            return;
        };
        if began.mode.as_deref().unwrap_or(self.agent.mode) != self.want_mode {
            let mode = self.want_mode.clone();
            self.set_mode(&mode, now);
        }
        if began.model != self.want_model {
            let model = self.want_model.clone();
            self.says(Tell::Model(model.as_deref()), now);
        }
        if began.effort != self.want_effort {
            let effort = self.want_effort.clone();
            self.says(Tell::Effort(effort.as_deref()), now);
        }
    }

    pub fn did_not_start(&mut self, why: &str, now: u64) {
        self.process = Process::Off;
        self.gives_up = None;
        self.error = Some(why.into());
        self.failed = true;
        self.hold();
        // With nothing to send there is no place for it in the chat.
        let said = self.first.take().is_some() || self.agent.has_files;
        let said = said.then(|| format!("Could not send: {why}"));
        self.chat.process_ended(said.as_deref(), now);
        self.tell();
    }

    pub fn ended(&mut self, code: Option<i32>, stderr: &str, now: u64) {
        let (starting, gave_up) = (self.is_starting(), std::mem::take(&mut self.gave_up));
        self.process = Process::Off;
        (self.lingers, self.gives_up) = (None, None);
        self.asks.clear();
        self.title_asked = false;
        self.waking = None;
        self.hold();
        let Agent { name, program, .. } = self.agent;
        // What the shell says, one way or the other.
        let not_there = [
            format!("not found: {program}"),
            format!("{program}: not found"),
            format!("{program}: command not found"),
        ];
        let is_there = !not_there.iter().any(|words| stderr.contains(words));
        let why = if code == Some(127) && !is_there {
            Some(self.agent.not_found())
        } else {
            let lines = stderr.trim().split('\n').filter(|line| !line.is_empty());
            let lines: Vec<&str> = lines
                .filter(|line| !self.agent.noise.iter().any(|noise| line.contains(noise)))
                .collect();
            let last = lines[lines.len().saturating_sub(6)..].join("\n");
            let bad = code.is_some_and(|code| code != 0);
            let code = code
                .map(|code| format!(" (exit {code})"))
                .unwrap_or_default();
            let bad = bad || starting || gave_up;
            (bad || self.chat.busy && !last.is_empty()).then(|| {
                let said = if last.is_empty() {
                    last
                } else {
                    format!("\n{last}")
                };
                match gave_up {
                    true if starting => format!("{name} took too long to start.{said}"),
                    true => format!("{name} did not stop, so it was ended.{said}"),
                    false => format!("{name} stopped{code}.{said}"),
                }
            })
        };
        if starting {
            return self.did_not_start(&why.unwrap_or_default(), now);
        }
        self.failed = why.is_some();
        self.chat.process_ended(why.as_deref(), now);
        self.tell();
    }

    pub fn line(&mut self, line: &str, now: u64) {
        // Also what a person changes comes to a word of the agent.
        self.idle = None;
        match self.speaks.heard(line) {
            // The greeting of a shell, say.
            None => self.strange += 1,
            Some(heard) => self.hears(heard, line.len(), now),
        }
    }

    fn heard(&mut self, said: Said, size: usize, now: u64) {
        let said = match said {
            Said::Ready => return self.is_ready(now),
            Said::Wants(ask) => {
                self.asks.push(*ask);
                return self.tell();
            }
            // Without one it is asked again after the next turn.
            Said::Title(title) => {
                self.title_asked = false;
                return title.into_iter().for_each(|title| {
                    self.is_called(super::text::head(&title, 80).into());
                });
            }
            Said::NoTitles => {
                (self.title_asked, self.no_titles) = (false, true);
                return;
            }
            Said::Keeps(what, why) => {
                let name = match &what {
                    Change::Model(_) => "model",
                    Change::Effort(_) => "effort",
                    _ => "mode",
                };
                self.error = Some(format!("Could not switch {name}: {why}"));
                self.keeps(what);
                return;
            }
            Said::Fails(why) => {
                self.did_not_start(&why, now);
                return self.todo.push(Do::Rest);
            }
            Said::Lingers => {
                if self.chat.busy {
                    self.lingers = Some(now + LINGERS);
                }
                return;
            }
            Said::Reads(true) => return self.chat.reads(),
            Said::Reads(false) => return self.chat.was_read(),
            said if self.chat.is_reading() => return self.chat.read(said, size),
            said => said,
        };
        let before = self.status();
        let behind = self.chat.agents_behind();
        let (is_end, bad, cut_short) = match &said {
            Said::Ended(end) => {
                let cut_short = end.wrong.as_ref().is_some_and(|wrong| wrong.cut_short);
                (true, end.error || end.wrong.is_some(), cut_short)
            }
            _ => (false, false, false),
        };
        // What was wanted while it started is still to be said to it.
        if let (
            true,
            Said::Chosen {
                model,
                mode,
                effort,
            },
        ) = (self.runs(), &said)
        {
            self.want_model.clone_from(model);
            self.want_mode = mode.clone().unwrap_or_default();
            self.want_effort.clone_from(effort);
        }
        if matches!(&said, Said::Task(task) if !task.inside) && self.flows_at.is_none() {
            self.flows_at = Some(now + FLOWS);
        }
        if let Said::Reply(reply) = &said {
            let lasts = |block: &Block| matches!(block, Block::Tool(call) if call.lasts);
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
            (self.lingers, self.gives_up) = (None, None);
            if bad && !(self.chat.stopping && cut_short) {
                self.hold();
            }
            if !self.flush(now) {
                self.shown = match self.status() {
                    Status::Idle => Status::Done,
                    other => other,
                };
            }
            if self.agent.has_files && self.title_at.is_none() && self.session().is_some() {
                let first = self.summary.is_none();
                self.title_waits = if first { FIRST_TITLE } else { NEXT_TITLE };
                self.wait_for_title(now);
            }
        } else if !self.flush(now) && self.status() != before {
            self.tell();
        }
    }

    /// Something else was wanted. If that was chosen while it started, and not before,
    /// it is still to be asked for.
    fn keeps(&mut self, what: Change) {
        let meanwhile = |began: &Start| match &what {
            Change::Model(_) => began.model != self.want_model,
            Change::Effort(_) => began.effort != self.want_effort,
            _ => began.mode.as_deref() != Some(&self.want_mode),
        };
        if self.began.as_ref().is_some_and(meanwhile) {
            return;
        }
        if let Some(began) = &mut self.began {
            match &what {
                Change::Model(model) => began.model.clone_from(model),
                Change::Mode(mode) => began.mode = Some(mode.clone()),
                // As `follow` has it.
                _ => began.effort = None,
            }
        }
        if matches!(what, Change::Effort(_)) {
            self.want_effort = None;
        }
        self.follow(what);
    }

    /// What it did by itself.
    fn is_over(&mut self, now: u64) {
        self.says(Tell::Over, now);
        self.heard(Said::Ended(Box::default()), 0, now);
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
            None if self.asks_for_title(now) => self.title_at = None,
            None => self.wait_for_title(now),
        }
    }

    fn is_called(&mut self, title: String) {
        if self.summary.as_ref() != Some(&title) {
            self.summary = Some(title.clone());
            self.title = Some(title);
        }
    }

    /// The title that the agent gave it, as far as it is known here.
    pub fn summary(&self) -> Option<&str> {
        self.summary.as_deref()
    }

    /// `false`: none is to be had this way. A fork keeps the name it got from us.
    fn asks_for_title(&mut self, now: u64) -> bool {
        if self.summary.is_some() || self.no_titles || self.origin.is_some() || !self.runs() {
            return false;
        }
        if self.title_asked {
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
        self.title_asked = true;
        self.says(Tell::Title(about), now);
        true
    }

    // ---- time --------------------------------------------------------------------

    /// When [`Talk::tick`] has something to do.
    pub fn next(&self) -> Option<u64> {
        let title = self.title_at.filter(|at| *at < u64::MAX);
        let waits = [self.lingers, self.gives_up, self.waking, self.flows_at];
        let waits = waits.into_iter().chain([title, self.rests_at()]);
        waits.flatten().min()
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
        if due(self.lingers) {
            if self.chat.has_call() {
                self.lingers = Some(now + LINGERS);
            } else {
                self.is_over(now);
            }
        }
        if due(self.gives_up) {
            (self.gives_up, self.gave_up) = (None, true);
            self.todo.push(Do::End);
        }
        if due(self.title_at) {
            // Until its answer is there.
            self.title_at = Some(u64::MAX);
            self.todo.push(Do::ReadTitle);
        }
        if due(self.rests_at()) && self.may_rest() {
            if self.agent.tells_all {
                self.rest(now);
                self.todo.push(Do::Rest);
            } else {
                // Not again until there is an answer.
                self.idle = Some(now);
                self.todo.push(Do::MayRest);
            }
        }
    }

    /// The answer to [`Do::MayRest`]. `false`: something would end with it. It is
    /// asked again after the same time.
    pub fn may_end(&mut self, yes: bool, now: u64) -> bool {
        self.idle = Some(now);
        let rests = yes && self.may_rest();
        if rests {
            self.rest(now);
        }
        rests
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
        let mode = &self.chat.mode;
        let again =
            self.session().is_some() && (*mode == self.agent.mode || self.chat.has_mode(mode));
        self.runs() && quiet && again && !self.lasting && !self.chat.ultracode
    }

    fn rest(&mut self, now: u64) {
        // From here on a message starts it again.
        self.process = Process::Off;
        self.title_asked = false;
        // As they are by now. The agent changes the mode as well.
        self.want_mode.clone_from(&self.chat.mode);
        if self.chat.effort.is_some() {
            self.want_effort.clone_from(&self.chat.effort);
        }
        self.chat.process_ended(None, now);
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
        if !self.agent.forks {
            return Err("unsupported");
        }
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

#[cfg(test)]
mod tests {
    use super::super::agent::claude::CLAUDE;
    use super::*;
    use crate::chat::shape;
    use serde_json::json;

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
        let mut talk = Talk::new(&CLAUDE, "/w", 0);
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
        let mut talk = Talk::new(&CLAUDE, "/w", 0);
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
        let mut talk = Talk::new(&CLAUDE, "/w", 0);
        says(&mut talk, "one");
        sent(&mut talk);
        waits(&mut talk, "two");
        talk.stop(0);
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
            let mut talk = Talk::new(&CLAUDE, "/w", 0);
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
            let mut talk = Talk::new(&CLAUDE, "/w", 0);
            says(&mut talk, "/help");
            assert_eq!(talk.title, None);
            talk.did_not_start("", 0);
            says(&mut talk, text);
            assert_eq!(talk.title.as_deref(), Some(title));
        }
    }

    #[test]
    fn what_is_chosen_while_it_starts_counts() {
        let mut talk = Talk::new(&CLAUDE, "/w", 0);
        says(&mut talk, "one");
        assert!(matches!(&talk.todo[..], [Do::Start(start)] if start.mode.is_none()));
        talk.todo.clear();
        talk.set_mode("plan", 0);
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
        let mut talk = Talk::new(&CLAUDE, "/w", 0);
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
        let mut talk = Talk::new(&CLAUDE, "/w", 0);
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
        let mut talk = Talk::new(&CLAUDE, "/w", 0);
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
        let mut talk = Talk::new(&CLAUDE, "/w", 0);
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
        talk.set_mode("plan", 0);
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
                assert!(talk.allow("r", true, None, None, 0));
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
        let mut talk = Talk::new(&CLAUDE, "/w", 0);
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
