//! What a chat and its agent say to each other, whichever agent it is. Each
//! language that agents speak (`agent/`) is turned into this, and only there
//! something is known of it.

use super::text::Text;
use super::tools::{Diff, Title};
use serde_json::{Number, Value};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Level {
    Info,
    Warn,
    Error,
}

/// What goes on in the background.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    Agent,
    Workflow,
    Command,
}

/// What a call is asked to do, as far as it is shown.
#[derive(Debug, Clone, PartialEq)]
pub enum Input {
    Nothing,
    Command(Text),
    /// The state of each, and what it is about.
    ToDo(Vec<(Value, String)>),
    Plan(Text),
    Diff(Diff),
    /// The background task to stop.
    Stops(String),
    /// It only looks. Nobody is shown what it found.
    Looks,
    /// No work, only what is needed for it: never shown.
    Hidden,
    Agent {
        kind: String,
        description: String,
    },
    Workflow,
}

/// A call of a tool.
#[derive(Debug, Clone, PartialEq)]
pub struct Call {
    pub id: Option<String>,
    /// As clients know it: they have a picture for some of them.
    pub name: String,
    pub title: Title,
    pub input: Input,
    /// What it does is gone when the agent is started again.
    pub lasts: bool,
}

/// A part of an answer.
#[derive(Debug)]
pub enum Block {
    Text(String),
    Thinking,
    Tool(Call),
    /// What a tool found that the maker of the model has on its own servers.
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
            Block::Tool(_) | Block::Found(_) => Sort::Tool,
        }
    }
}

/// What a tool answers.
#[derive(Debug, Default)]
pub struct Found {
    pub tool: String,
    pub text: String,
    pub error: bool,
    /// What a command printed, if that is not `text`.
    pub printed: Option<String>,
    /// What was changed, if that is known better now.
    pub patch: Option<Diff>,
    /// A subagent: it was started in the background, no more. As which task, if
    /// that is known.
    pub launched: Option<Option<String>>,
    pub run: Option<Run>,
}

/// A workflow that was started.
#[derive(Debug, Clone)]
pub struct Run {
    pub id: String,
    pub task: Option<String>,
    pub name: Option<String>,
    pub goes_on: bool,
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
    pub name: String,
    pub status: Option<String>,
    pub summary: Option<String>,
    /// What a subagent reports.
    pub report: Option<String>,
    pub ms: Option<Number>,
    /// All of it, for what `flow.rs` reads there of a workflow.
    pub said: Value,
}

/// What the process took of a model so far, and how much context that has.
#[derive(Debug)]
pub struct Used {
    pub model: String,
    /// Another name of it.
    pub also: Option<String>,
    pub input: u64,
    pub output: u64,
    /// 0: it is not known.
    pub window: u64,
}

/// The end of a turn.
#[derive(Debug, Default)]
pub struct Ended {
    pub cost: Option<Number>,
    pub ms: Option<Number>,
    pub error: bool,
    /// `None`: it went well.
    pub wrong: Option<Wrong>,
    pub used: Vec<Used>,
}

#[derive(Debug)]
pub struct Wrong {
    /// How it is when a person stops it.
    pub cut_short: bool,
    pub why: String,
}

/// The end of something in the background, as it is told to the agent.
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

/// One that the agent asks the person.
#[derive(Debug, Clone, PartialEq)]
pub struct Question {
    pub text: String,
    pub head: String,
    /// More than one answer is fine.
    pub many: bool,
    /// Each with what it means.
    pub options: Vec<(String, String)>,
}

/// The button that allows it from now on.
#[derive(Debug, Clone, PartialEq)]
pub struct Always {
    pub label: String,
    /// It is gone when the agent is started again.
    pub lasts: bool,
}

/// Something the agent may not do without the person.
#[derive(Debug)]
pub struct Ask {
    pub id: String,
    pub call: Call,
    /// It wants to know something instead.
    pub questions: Option<Vec<Question>>,
    pub always: Option<Always>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Command {
    pub name: String,
    pub hint: String,
    pub about: String,
}

/// A model that can be chosen, as it is shown.
#[derive(Debug, Clone, PartialEq)]
pub struct Offered {
    pub value: String,
    pub name: String,
    pub about: String,
    /// The agent takes it, but does not offer it.
    pub earlier: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Mode {
    pub value: String,
    pub name: String,
    pub about: String,
    /// Clients ask whether that is really meant.
    pub dangerous: bool,
}

/// What can be chosen in a chat. `None`: that is as it was.
#[derive(Debug, Default)]
pub struct Offers {
    pub models: Option<Vec<Offered>>,
    /// How hard it may think: the value, and its name.
    pub levels: Option<Vec<(String, String)>>,
    pub modes: Option<Vec<Mode>>,
    pub commands: Option<Vec<Command>>,
    pub ultracode: Option<bool>,
}

#[derive(Debug)]
pub enum Said {
    /// It can be spoken to now.
    Ready,
    Offers(Offers),
    Begun {
        session: Option<String>,
        model: Option<String>,
        mode: Option<String>,
    },
    /// What is chosen now, by the names that it offers. It may also be the one who
    /// changed that.
    Chosen {
        model: Option<String>,
        mode: Option<String>,
        effort: Effort,
    },
    /// How much of its context it has used, how much that is, and what the
    /// conversation has cost so far.
    Usage {
        context: u64,
        window: u64,
        cost: Option<Number>,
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
    BlockEnds(u64),
    /// More is known now of a call that has begun.
    Call(Call),
    Reply(Box<Reply>),
    Found(Vec<Found>),
    TaskOver(Box<TaskOver>),
    Prompt(Box<Prompt>),
    Interrupted,
    Ended(Box<Ended>),
    /// It wants to know something, and waits.
    Wants(Box<Ask>),
    /// The answer to [`Tell::Title`]. `None`: there is none yet.
    Title(Option<String>),
    /// It makes none.
    NoTitles,
    /// What was to be changed is still that, and why.
    Keeps(Change, String),
    /// It cannot be used, and why.
    Fails(String),
    /// It does something that nobody has asked for, and will not say when that is
    /// over.
    Lingers,
    /// What follows was said before, until `false`.
    Reads(bool),
    /// The answer to [`Start::lists`].
    Past(Vec<Past>, Option<String>),
    /// Nothing for a chat.
    Nothing,
}

/// How hard it thinks. `None`: as it likes.
pub type Effort = Option<String>;

/// A conversation that is over, or not open here.
#[derive(Debug, Clone, PartialEq)]
pub struct Past {
    pub id: String,
    pub title: Option<String>,
    pub at: Option<u64>,
    pub cwd: String,
}

/// A part of a line for an agent.
#[derive(Debug, Clone, PartialEq)]
pub enum Piece {
    Text(String),
    /// A file, in base64.
    File(PathBuf),
}

/// What comes of something that the agent said, or that it is told.
#[derive(Debug, Default)]
pub struct Heard {
    pub said: Vec<Said>,
    /// Lines for the agent.
    pub write: Vec<Vec<Piece>>,
}

impl Heard {
    pub fn of(said: Said) -> Heard {
        Heard {
            said: vec![said],
            write: Vec::new(),
        }
    }
}

/// What the person wants of an agent.
#[derive(Debug)]
pub enum Tell<'a> {
    Say {
        text: String,
        /// The kind of each, and its file.
        pictures: Vec<(String, PathBuf)>,
    },
    /// Nobody waits for an answer to what it asked either.
    Stop,
    Allow {
        ask: &'a str,
        always: bool,
        mode: Option<&'a str>,
        answers: Option<Value>,
    },
    Deny {
        ask: &'a str,
        /// In the words of the person. Empty: they did not say.
        why: &'a str,
    },
    Mode {
        to: &'a str,
        /// To go back to if it is refused.
        from: String,
    },
    /// `None`: the agent decides.
    Model(Option<&'a str>),
    Effort(Option<&'a str>),
    /// What it did by itself ([`Said::Lingers`]) is taken to be over.
    Over,
    /// For a conversation about this.
    Title(&'a str),
}

/// How an agent is to be started.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Start {
    pub resume: Option<String>,
    /// A new conversation that goes on after this line of `resume`.
    pub fork_at: Option<String>,
    pub model: Option<String>,
    pub mode: Option<String>,
    pub effort: Option<String>,
    /// To say all of `resume` once more: nothing of it is known here.
    pub again: bool,
    /// Only to say which conversations there are, from this page on. Empty: from
    /// the first.
    pub lists: Option<String>,
}

/// What a person chooses for a chat.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Choice<'a> {
    Mode(&'a str),
    Model(Option<&'a str>),
    Effort(Option<&'a str>),
    Ultracode(bool),
}

/// What changes with a command that the person has written, or did not change.
#[derive(Debug, Clone, PartialEq)]
pub enum Change {
    Mode(String),
    Model(Option<String>),
    Effort(Effort),
    Ultracode(bool),
    /// Something that is gone when the agent is started again.
    Lasts,
}
