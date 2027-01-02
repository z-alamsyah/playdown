//! The agents that a chat can be with. What is particular to one of them is said
//! here and below, and nowhere else.

pub mod acp;
pub mod claude;
mod rpc;

use super::event::{Change, Choice, Heard, Offered, Offers, Start, Tell};
use serde_json::{json, Value};

/// All that there are. The first one is meant where none is named.
pub static ALL: [&Agent; 2] = [&claude::CLAUDE, &acp::OPENCODE];

/// For the system prompt of every chat: a client turns a path in an answer into a
/// link that opens the file, which only works for a full one.
pub const PATH_HINT: &str = "When you mention a file or folder on this computer, always write its full absolute path, for example /Users/name/project/src/app.ts, never a path relative to the working directory, so the chat can open it. If the file is in a git worktree, give the worktree path.";

/// How an agent is started.
pub struct Launch {
    pub words: Vec<String>,
    /// For its environment, where a person has nothing else there.
    pub env: &'static [(&'static str, &'static str)],
}

/// How long an agent may take, in milliseconds. It is ended after that.
pub struct Patience {
    /// Until it can be spoken to.
    pub starts: u64,
    /// Until it has stopped what it does.
    pub stops: u64,
}

pub struct Agent {
    /// As clients and `state.db` know it.
    pub id: &'static str,
    /// What its chats are called that have no name yet.
    pub label: &'static str,
    pub name: &'static str,
    /// Looked for where the shell of the person finds it.
    pub program: &'static str,
    /// The command with which a person signs in, in a terminal.
    pub login: &'static str,
    /// The words with which a conversation goes on in a terminal, before its ID.
    pub goes_on: &'static str,
    /// The mode it is in when nobody has chosen one.
    pub mode: &'static str,
    /// Its conversations are files that we can read.
    pub has_files: bool,
    pub forks: bool,
    /// It says all that it has in the background. Of another one it is not known
    /// what would end with it.
    pub tells_all: bool,
    /// It can be told why something is not allowed. Another one gets that as the
    /// next message.
    pub hears_why: bool,
    /// What was chosen while it started comes before the first message.
    pub chosen_first: bool,
    /// `None`: as long as it likes.
    pub patience: Option<Patience>,
    /// Programs of its own that it starts when it needs them, and keeps.
    pub helpers: &'static [&'static str],
    /// What it complains about although nothing is wrong.
    pub noise: &'static [&'static str],
    pub launch: fn(&Start) -> Launch,
    /// For a chat in this folder.
    pub speaks: fn(&str) -> Box<dyn Speaks>,
    /// What can be chosen until it says so itself.
    pub offers: fn() -> Offers,
    /// It takes such a name, whether or not it is among `offers`.
    pub is_model: fn(&str) -> bool,
    /// It gives its conversations such an ID.
    pub is_session: fn(&str) -> bool,
    /// The name of a model for people.
    pub model_name: fn(&str, &[Offered]) -> String,
    /// What it answered by itself to a command, in one line.
    pub in_short: fn(&str) -> String,
}

impl Agent {
    pub fn with_id(id: &str) -> Option<&'static Agent> {
        ALL.into_iter().find(|agent| agent.id == id)
    }

    /// The one that is meant where none is named.
    pub fn first() -> &'static Agent {
        ALL[0]
    }

    /// Nothing is said of it where clients know no other.
    pub fn is_first(&self) -> bool {
        self.id == ALL[0].id
    }

    /// As clients are told of it.
    pub fn said(&self) -> Value {
        json!({ "id": self.id, "name": self.label })
    }

    /// Whether a chat may be opened with that. What an agent offers is not always
    /// known before it runs: it says itself what it does not take.
    pub fn takes(&self, what: Choice) -> bool {
        let Offers { levels, modes, .. } = (self.offers)();
        match what {
            Choice::Model(Some(model)) => (self.is_model)(model),
            Choice::Effort(Some(level)) => match levels {
                Some(levels) => levels.iter().any(|(value, _)| value == level),
                None => is_word(level),
            },
            Choice::Mode(mode) => match modes {
                Some(modes) => modes.iter().any(|one| one.value == mode),
                None => is_word(mode),
            },
            _ => true,
        }
    }

    /// It takes a model that it does not offer. One whose offers are only known
    /// when it runs has said all of them by then.
    pub fn is_model_of_its_own(&self, model: &str) -> bool {
        (self.offers)().models.is_some() && (self.is_model)(model)
    }

    pub fn not_signed_in(&self) -> String {
        let Agent { name, login, .. } = self;
        format!("{name} is not signed in. Run `{login}` in a terminal, then try again.")
    }

    pub fn not_found(&self) -> String {
        let Agent { name, program, .. } = self;
        format!("{name} was not found. Check that `{program}` starts in a terminal, then send your message again (↑ brings it back).")
    }
}

/// Something that an agent calls a model, a mode or the like.
pub fn is_word(text: &str) -> bool {
    (1..=200).contains(&text.len()) && !text.chars().any(char::is_control)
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

#[cfg(test)]
mod tests {
    use super::*;

    /// What all agents share must not know any of them. What one needs is said by
    /// its [`Agent`], or by an event.
    #[test]
    fn what_is_shared_knows_no_agent() {
        let shared = [
            ("event", include_str!("event.rs")),
            ("model", include_str!("model.rs")),
            ("run", include_str!("run.rs")),
            ("shape", include_str!("shape.rs")),
            ("talk", include_str!("talk.rs")),
            ("view", include_str!("view.rs")),
        ];
        let tools = ["Bash", "Edit", "Task", "TodoWrite", "ExitPlanMode"];
        let tools = tools.map(|name| format!("\"{name}\""));
        for (name, text) in shared {
            let code = text.lines().take_while(|line| *line != "#[cfg(test)]");
            for line in code.filter(|line| !line.trim_start().starts_with("//")) {
                let small = line.to_lowercase();
                let agent = ALL.iter().find(|one| small.contains(one.id));
                let tool = tools.iter().find(|tool| line.contains(*tool));
                let known = agent.map(|one| one.id).or(tool.map(String::as_str));
                assert_eq!(known, None, "{name}.rs: {line}");
            }
        }
    }
}
