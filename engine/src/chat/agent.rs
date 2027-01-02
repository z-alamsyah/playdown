//! The agents that a chat can be with. What is particular to one of them is said
//! here and below, and nowhere else.

pub mod claude;

use super::event::{Change, Choice, Heard, Offered, Offers, Start, Tell};

/// For the system prompt of every chat: a client turns a path in an answer into a
/// link that opens the file, which only works for a full one.
pub const PATH_HINT: &str = "When you mention a file or folder on this computer, always write its full absolute path, for example /Users/name/project/src/app.ts, never a path relative to the working directory, so the chat can open it. If the file is in a git worktree, give the worktree path.";

/// How an agent is started.
pub struct Launch {
    pub words: Vec<String>,
    /// For its environment, where a person has nothing else there.
    pub env: &'static [(&'static str, &'static str)],
}

pub struct Agent {
    pub name: &'static str,
    /// Looked for where the shell of the person finds it.
    pub program: &'static str,
    /// The mode it is in when nobody has chosen one.
    pub mode: &'static str,
    /// Its conversations are files that we can read.
    pub has_files: bool,
    pub forks: bool,
    /// What it complains about although nothing is wrong.
    pub noise: &'static [&'static str],
    pub launch: fn(&Start) -> Launch,
    /// For a chat in this folder.
    pub speaks: fn(&str) -> Box<dyn Speaks>,
    /// What can be chosen until it says so itself.
    pub offers: fn() -> Offers,
    /// It takes such a name.
    pub is_model: fn(&str) -> bool,
    /// The name of a model for people.
    pub model_name: fn(&str, &[Offered]) -> String,
    /// What it answered by itself to a command, in one line.
    pub in_short: fn(&str) -> String,
}

impl Agent {
    pub fn not_found(&self) -> String {
        let Agent { name, program, .. } = self;
        format!("{name} was not found. Check that `{program}` starts in a terminal, then send your message again (↑ brings it back).")
    }
}

/// The language of an agent. It does nothing by itself, and it does not keep what
/// was said: only what it needs to understand what comes next.
pub trait Speaks: Send {
    /// A new process runs.
    fn begins(&mut self, how: &Start) -> Heard;
    /// A line that it said. `None`: that is none of this language.
    fn heard(&mut self, line: &str) -> Option<Heard>;
    fn tell(&mut self, what: Tell) -> Heard;

    /// The command that does the same, for an agent that is told with a message.
    fn command(&self, _: Choice) -> Option<String> {
        None
    }
    /// What a message of the person changes, whoever sent it.
    fn follows(&self, _words: &str) -> Option<Change> {
        None
    }
}
