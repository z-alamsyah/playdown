//! Agents that speak ACP, the Agent Client Protocol (agentclientprotocol.com), in its
//! version 1. Nothing in here is for one of them alone: which ones there are is
//! said at the top, and that is all.
//!
//! They use their own tools: they are told that they get no files and no terminal
//! from us.

mod calls;

use super::rpc::{self, Got, Rpc, Wrong as Refused};
use super::{is_word, Agent, Launch, Patience, Speaks};
use crate::chat::event::{Always, Ask, Block, Change, Command, Effort, Ended, Found, Heard};
use crate::chat::event::{Level, Mode, Offered, Offers, Past, Piece, Prompt, Reply, Said, Sort};
use crate::chat::event::{Start, Tell, Used, Wrong};
use crate::chat::ops::with_files;
use crate::chat::text::clip;
use crate::chat::tools::{at, text};
use calls::{todo, Known};
use serde_json::{json, Value};
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;

pub static OPENCODE: Agent = Agent {
    id: "opencode",
    label: "OpenCode",
    name: "OpenCode",
    program: "opencode",
    login: "opencode auth login",
    goes_on: "--session",
    // What its commands run in.
    helpers: &["opencode-pty"],
    speaks: |cwd| Box::new(Acp::new(&OPENCODE, cwd)),
    ..ANY
};

/// What holds for all of them.
const ANY: Agent = Agent {
    id: "",
    label: "",
    name: "",
    program: "",
    login: "",
    goes_on: "",
    mode: "",
    has_files: false,
    forks: false,
    tells_all: false,
    hears_why: false,
    chosen_first: true,
    patience: Some(Patience {
        starts: 30_000,
        stops: 10_000,
    }),
    helpers: &[],
    noise: &[],
    launch: |_| Launch {
        words: vec!["acp".into()],
        env: &[],
    },
    speaks: |_| unreachable!("each one says it itself"),
    offers: Offers::default,
    is_model: is_word,
    is_session,
    model_name: |model, offered| {
        let known = offered.iter().find(|one| one.value == model);
        known.map_or(model, |one| &one.name).into()
    },
    in_short: |said| said.into(),
};

const VERSION: u64 = 1;
/// The error of an agent that needs the person to sign in first.
const SIGNED_OUT: i64 = -32000;
/// Permissions that are waited for. More are not asked for.
const ASKS: usize = 32;
/// Calls that are known to run.
const CALLS: usize = 256;
const COMMANDS: usize = 200;
const MODELS: usize = 500;
const PAGE: usize = 200;
/// Blocks are told apart by their number alone.
const MESSAGE: &str = "m";
/// How an agent calls it when nobody has chosen how hard it thinks. Clients have
/// their own button for that.
const AS_IT_LIKES: &str = "default";

fn is_session(id: &str) -> bool {
    let good = |c: u8| c.is_ascii_alphanumeric() || b"_-".contains(&c);
    (1..=128).contains(&id.len()) && id.bytes().all(good)
}

/// What an answer is for.
enum Waits {
    Hello,
    /// It goes on with one that there is already.
    Session(bool),
    Prompt,
    Setting(What),
    Past,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum What {
    Model,
    Mode,
    Effort,
}

/// Something that can be chosen.
struct Chosen {
    what: What,
    /// `None`: a mode, as agents had them before there were other options.
    id: Option<String>,
    now: String,
    all: Vec<Offered>,
}

struct Asked {
    /// As clients know it.
    name: String,
    /// As the agent knows it.
    id: Value,
    once: Option<String>,
    always: Option<String>,
    reject: Option<String>,
}

/// What the agent says once more of an older conversation.
#[derive(PartialEq)]
enum Again {
    No,
    /// It is known here already, or nobody wants to see it.
    Skipped,
    Told,
}

pub struct Acp {
    who: &'static Agent,
    cwd: String,
    rpc: Rpc<Waits>,
    start: Start,
    session: Option<String>,
    /// What it can do: take pictures, go on with a conversation, say it again,
    /// list them.
    pictures: bool,
    resumes: bool,
    loads: bool,
    lists: bool,
    options: Vec<Chosen>,
    to_set: VecDeque<(What, String)>,
    ready: bool,
    again: Again,
    /// A part of it that is not whole yet: whose, of which message, and the text.
    part: Option<(Option<Sort>, String, String)>,
    pictures_in_part: usize,
    /// It answers a message.
    answers: bool,
    stopped: bool,
    refused: bool,
    asks: Vec<Asked>,
    asked: u64,
    /// The newest block of each message.
    blocks: HashMap<String, (Sort, u64)>,
    block: u64,
    thinks: Option<u64>,
    calls: HashMap<String, Known>,
    /// The list of what is to do, and the number of its block.
    plan: Option<(String, u64)>,
    used: (u64, u64),
}

impl Acp {
    pub fn new(who: &'static Agent, cwd: &str) -> Acp {
        Acp {
            who,
            cwd: cwd.into(),
            rpc: Rpc::new(),
            start: Start::default(),
            session: None,
            pictures: false,
            resumes: false,
            loads: false,
            lists: false,
            options: Vec::new(),
            to_set: VecDeque::new(),
            ready: false,
            again: Again::No,
            part: None,
            pictures_in_part: 0,
            answers: false,
            stopped: false,
            refused: false,
            asks: Vec::new(),
            asked: 0,
            blocks: HashMap::new(),
            block: 0,
            thinks: None,
            calls: HashMap::new(),
            plan: None,
            used: (0, 0),
        }
    }

    // ---- until it can be spoken to -------------------------------------------------

    fn answered(&mut self, what: Waits, answer: Result<Value, Refused>, heard: &mut Heard) {
        match (what, answer) {
            (Waits::Prompt, answer) => self.ended(answer, heard),
            (Waits::Setting(what), answer) => self.was_set(what, answer, heard),
            (_, Err(wrong)) => heard.said.push(Said::Fails(self.why(wrong))),
            (Waits::Hello, Ok(said)) => self.greeted(&said, heard),
            (Waits::Session(old), Ok(said)) => self.has_session(old, &said, heard),
            (Waits::Past, Ok(said)) => {
                let all = said["sessions"].as_array().into_iter().flatten();
                let all = all.filter_map(past).take(PAGE).collect();
                let next = said["nextCursor"].as_str().filter(|next| !next.is_empty());
                let next = next.map(str::to_string);
                heard.said.push(Said::Past(all, next));
            }
        }
    }

    fn why(&self, wrong: Refused) -> String {
        match wrong.code {
            SIGNED_OUT => self.who.not_signed_in(),
            _ if wrong.why.is_empty() => format!("error {}", wrong.code),
            _ => wrong.why,
        }
    }

    fn greeted(&mut self, said: &Value, heard: &mut Heard) {
        let Agent { name, .. } = self.who;
        if said["protocolVersion"] != VERSION {
            let why = format!(
                "This version of {name} speaks another language than Playdown. Update both."
            );
            return heard.said.push(Said::Fails(why));
        }
        let can = &said["agentCapabilities"];
        let sessions = &can["sessionCapabilities"];
        self.pictures = can["promptCapabilities"]["image"] == true;
        self.loads = can["loadSession"] == true;
        self.resumes = !sessions["resume"].is_null();
        self.lists = !sessions["list"].is_null();
        if let Some(page) = &self.start.lists {
            if !self.lists {
                return heard.said.push(Said::Past(Vec::new(), None));
            }
            let mut params = json!({ "cwd": self.cwd });
            if !page.is_empty() {
                params["cursor"] = page.as_str().into();
            }
            let line = self.rpc.ask("session/list", params, Waits::Past);
            return heard.write.push(line);
        }
        let mut params = json!({ "cwd": self.cwd, "mcpServers": [] });
        let (method, old) = match &self.start.resume {
            None => ("session/new", false),
            Some(id) => {
                params["sessionId"] = id.as_str().into();
                self.session = Some(id.clone());
                if self.loads && (self.start.again || !self.resumes) {
                    let told = self.start.again;
                    self.again = if told { Again::Told } else { Again::Skipped };
                    ("session/load", true)
                } else if self.resumes {
                    ("session/resume", true)
                } else {
                    let why =
                        format!("{name} cannot go on with a conversation after it has ended.");
                    return heard.said.push(Said::Fails(why));
                }
            }
        };
        if self.again == Again::Told {
            heard.said.push(Said::Reads(true));
        }
        let line = self.rpc.ask(method, params, Waits::Session(old));
        heard.write.push(line);
    }

    fn has_session(&mut self, old: bool, said: &Value, heard: &mut Heard) {
        if let Some(id) = said["sessionId"].as_str().filter(|_| !old) {
            self.session = Some(id.into());
        }
        if std::mem::replace(&mut self.again, Again::No) == Again::Told {
            self.part_ends(heard);
            heard.said.push(Said::Reads(false));
        }
        self.calls.clear();
        heard.said.push(Said::Begun {
            session: self.session.clone().filter(|id| is_session(id)),
            model: None,
            mode: None,
        });
        self.has_options(said, heard);
        let Start {
            model,
            mode,
            effort,
            ..
        } = &self.start;
        // What it may think depends on the model.
        let wanted = [
            (What::Model, model),
            (What::Mode, mode),
            (What::Effort, effort),
        ];
        let wanted = wanted.into_iter();
        self.to_set = wanted
            .filter_map(|(what, value)| Some((what, value.clone()?)))
            .collect();
        self.sets_next(heard);
    }

    /// One after the other. It can be spoken to when none is left.
    fn sets_next(&mut self, heard: &mut Heard) {
        while let Some((what, value)) = self.to_set.pop_front() {
            let option = self.options.iter().find(|option| option.what == what);
            if option.is_some_and(|option| option.now == value) {
                continue;
            }
            if self.sets(what, &value, heard) {
                return;
            }
        }
        if !self.ready {
            self.ready = true;
            heard.said.push(Said::Ready);
        }
    }

    // ---- what can be chosen ----------------------------------------------------------

    /// `false`: there is no such thing to choose.
    fn sets(&mut self, what: What, value: &str, heard: &mut Heard) -> bool {
        let option = self.options.iter().find(|option| option.what == what);
        let Some(option) = option.filter(|option| option.all.iter().any(|one| one.value == value))
        else {
            let why = format!("{} does not have \"{}\"", self.who.name, clip(value, 80));
            self.keeps(what, why, heard);
            return false;
        };
        let mut params = json!({ "sessionId": self.session });
        let method = match &option.id {
            Some(id) => {
                (params["configId"], params["value"]) = (json!(id), json!(value));
                "session/set_config_option"
            }
            None => {
                params["modeId"] = json!(value);
                "session/set_mode"
            }
        };
        let line = self.rpc.ask(method, params, Waits::Setting(what));
        heard.write.push(line);
        true
    }

    fn was_set(&mut self, what: What, answer: Result<Value, Refused>, heard: &mut Heard) {
        match answer {
            Ok(said) => self.has_options(&said, heard),
            Err(wrong) => {
                let why = self.why(wrong);
                self.keeps(what, why, heard);
            }
        }
        if !self.ready {
            self.sets_next(heard);
        }
    }

    fn now(&self, what: What) -> Option<String> {
        let mut options = self.options.iter();
        let option = options.find(|option| option.what == what)?;
        Some(option.now.clone()).filter(|now| !now.is_empty())
    }

    fn effort(&self) -> Effort {
        self.now(What::Effort).filter(|level| level != AS_IT_LIKES)
    }

    fn keeps(&self, what: What, why: String, heard: &mut Heard) {
        let is = match what {
            What::Model => Change::Model(self.now(what)),
            What::Mode => Change::Mode(self.now(what).unwrap_or_default()),
            What::Effort => Change::Effort(self.effort()),
        };
        heard.said.push(Said::Keeps(is, why));
    }

    /// From anything that says what can be chosen, as far as it does.
    fn has_options(&mut self, said: &Value, heard: &mut Heard) {
        let value = |one: &Value, key: &str| Offered {
            value: text(&one[key]).into(),
            name: clip(text(&one["name"]), 120),
            about: clip(text(&one["description"]), 300),
            earlier: false,
        };
        if let Some(all) = said["configOptions"].as_array() {
            self.options = (all.iter().filter_map(|option| {
                let what = match text(&option["category"]) {
                    "model" => What::Model,
                    "mode" => What::Mode,
                    "thought_level" => What::Effort,
                    _ => return None,
                };
                // They may be in groups.
                let all = option["options"].as_array()?.iter();
                let all = all.flat_map(|one| match one["options"].as_array() {
                    Some(group) => group.iter().collect(),
                    None => vec![one],
                });
                let all = all.take(MODELS).map(|one| value(one, "value"));
                Some(Chosen {
                    what,
                    id: Some(text(&option["id"]).into()),
                    now: text(&option["currentValue"]).into(),
                    all: all.filter(|one| is_word(&one.value)).collect(),
                })
            }))
            .collect();
        } else if let Some(all) = said["modes"]["availableModes"].as_array() {
            self.options = vec![Chosen {
                what: What::Mode,
                id: None,
                now: text(&said["modes"]["currentModeId"]).into(),
                all: all.iter().take(50).map(|one| value(one, "id")).collect(),
            }];
        } else {
            return;
        }
        self.say_options(heard);
    }

    fn say_options(&mut self, heard: &mut Heard) {
        let all = |what: What| {
            let mut options = self.options.iter();
            let option = options.find(|option| option.what == what);
            option.map_or(&[][..], |option| &option.all)
        };
        let levels = all(What::Effort).iter();
        let levels = levels.filter(|level| level.value != AS_IT_LIKES);
        let modes = all(What::Mode).iter().cloned().map(|one| Mode {
            value: one.value,
            name: one.name,
            about: one.about,
            dangerous: false,
        });
        heard.said.push(Said::Offers(Offers {
            models: Some(all(What::Model).to_vec()),
            levels: Some(
                levels
                    .map(|one| (one.value.clone(), one.name.clone()))
                    .collect(),
            ),
            modes: Some(modes.collect()),
            ..Offers::default()
        }));
        heard.said.push(Said::Chosen {
            model: self.now(What::Model),
            mode: self.now(What::Mode),
            effort: self.effort(),
        });
    }

    // ---- what it says ------------------------------------------------------------------

    fn update(&mut self, mut update: Value, heard: &mut Heard) {
        let kind = update["sessionUpdate"].take();
        match text(&kind) {
            "config_option_update" => self.has_options(&update, heard),
            "current_mode_update" => {
                let to = text(&update["currentModeId"]).to_string();
                let mut options = self.options.iter_mut();
                if let Some(mode) = options.find(|option| option.what == What::Mode) {
                    mode.now = to;
                    self.say_options(heard);
                }
            }
            "available_commands_update" => {
                let all = update["availableCommands"].as_array();
                let all = all.into_iter().flatten().take(COMMANDS);
                let all = all.map(|one| Command {
                    name: clip(text(&one["name"]), 80),
                    hint: clip(text(&one["input"]["hint"]), 400),
                    about: clip(text(&one["description"]), 400),
                });
                heard.said.push(Said::Offers(Offers {
                    commands: Some(all.collect()),
                    ..Offers::default()
                }));
            }
            "session_info_update" => {
                let title = text(&update["title"]).trim();
                if !title.is_empty() {
                    heard.said.push(Said::Title(Some(title.into())));
                }
            }
            "usage_update" => {
                let count = |key: &str| update[key].as_u64().unwrap_or_default();
                let cost = &update["cost"];
                let cost = cost["amount"].as_number().filter(|amount| {
                    cost["currency"] == "USD" && amount.as_f64().is_some_and(|n| n > 0.0)
                });
                heard.said.push(Said::Usage {
                    context: count("used"),
                    window: count("size"),
                    cost: cost.cloned(),
                });
            }
            _ if self.again == Again::Skipped => {}
            kind => {
                let content = self.content(kind, update, heard);
                if content && self.ready && !self.answers {
                    heard.said.push(Said::Lingers);
                }
            }
        }
    }

    /// `false`: that is nothing to show.
    fn content(&mut self, kind: &str, mut update: Value, heard: &mut Heard) -> bool {
        let sort = match kind {
            "agent_message_chunk" => Some(Sort::Text),
            "agent_thought_chunk" => Some(Sort::Thinking),
            "user_message_chunk" if self.again == Again::Told => None,
            "tool_call" | "tool_call_update" => {
                self.call(&update, heard);
                return true;
            }
            "plan" => {
                self.plan(&update["entries"], heard);
                return true;
            }
            _ => return false,
        };
        let message = text(&update["messageId"]).to_string();
        let content = &mut update["content"];
        let words = match content["text"].take() {
            Value::String(words) => words,
            _ => String::new(),
        };
        if self.again == Again::Told {
            let picture = content["type"] == "image";
            let same = |(of, id, _): &(Option<Sort>, String, String)| *of == sort && *id == message;
            if !self.part.as_ref().is_some_and(same) {
                self.part_ends(heard);
                self.part = Some((sort, message, String::new()));
            }
            self.pictures_in_part += usize::from(picture);
            if let Some((.., all)) = &mut self.part {
                all.push_str(&words);
            }
        } else if let Some(sort) = sort.filter(|_| !words.is_empty()) {
            self.grows(sort, message, words, heard);
        }
        true
    }

    /// A message says which one it is: one of the agent and one of a subagent may
    /// come at the same time.
    fn grows(&mut self, sort: Sort, message: String, words: String, heard: &mut Heard) {
        if let Some((known, block)) = self.blocks.get(&message) {
            if *known == sort {
                let block = *block;
                if sort == Sort::Text {
                    heard.said.push(Said::TextGrows(block, words));
                }
                return;
            }
        }
        let block = self.begins_block(
            match sort {
                Sort::Text => Block::Text(words),
                _ => Block::Thinking,
            },
            heard,
        );
        self.thinks = (sort == Sort::Thinking).then_some(block);
        self.blocks.insert(message, (sort, block));
    }

    fn begins_block(&mut self, block: Block, heard: &mut Heard) -> u64 {
        self.thought(heard);
        self.block += 1;
        heard.said.push(Said::MessageBegins(Some(MESSAGE.into())));
        heard.said.push(Said::BlockBegins(self.block, block));
        self.block
    }

    fn thought(&mut self, heard: &mut Heard) {
        heard.said.extend(self.thinks.take().map(Said::BlockEnds));
    }

    /// A part of an older conversation is whole.
    fn part_ends(&mut self, heard: &mut Heard) {
        let pictures = std::mem::take(&mut self.pictures_in_part);
        let Some((sort, _, text)) = self.part.take() else {
            return;
        };
        heard.said.push(match sort {
            None => Said::Prompt(Box::new(Prompt {
                text: text.trim().into(),
                pictures: vec![None; pictures],
                ..Prompt::default()
            })),
            Some(Sort::Text) => says(Block::Text(text)),
            Some(_) => says(Block::Thinking),
        });
    }

    fn call(&mut self, update: &Value, heard: &mut Heard) {
        let Some(id) = update["toolCallId"].as_str().filter(|id| !id.is_empty()) else {
            return;
        };
        let known = known(&mut self.calls, id);
        known.learn(update);
        let call = known.call(id, &self.cwd);
        let begins = !std::mem::replace(&mut known.shown, true);
        let found = known.found(id, update);
        if found.is_some() {
            self.calls.remove(id);
        }
        if begins && self.again == Again::Told {
            self.part_ends(heard);
            heard.said.push(says(Block::Tool(call)));
        } else if begins {
            // One without an ID goes on after it as another one.
            self.blocks.remove("");
            self.begins_block(Block::Tool(call), heard);
        } else {
            heard.said.push(Said::Call(call));
        }
        heard
            .said
            .extend(found.map(|found| Said::Found(vec![found])));
    }

    /// The list is whole each time. It is the same one on the screen as long as nothing
    /// came after it.
    fn plan(&mut self, entries: &Value, heard: &mut Heard) {
        if let Some((id, _)) = self.plan.as_ref().filter(|(_, block)| *block == self.block) {
            return heard.said.push(Said::Call(todo(id, entries)));
        }
        let id = format!("plan-{}", self.block + 1);
        let call = todo(&id, entries);
        let found = Found {
            tool: id.clone(),
            ..Found::default()
        };
        if self.again == Again::Told {
            self.part_ends(heard);
            self.block += 1;
            heard.said.push(says(Block::Tool(call)));
        } else {
            self.begins_block(Block::Tool(call), heard);
        }
        heard.said.push(Said::Found(vec![found]));
        self.plan = Some((id, self.block));
    }

    /// Nothing that comes now belongs to what was before.
    fn over(&mut self, heard: &mut Heard) {
        self.thought(heard);
        self.blocks.clear();
        self.plan = None;
    }

    fn ended(&mut self, answer: Result<Value, Refused>, heard: &mut Heard) {
        self.over(heard);
        self.cancel_asks(heard);
        self.answers = false;
        let wrong = |cut_short, why: &str| {
            let why = why.into();
            Some(Wrong { cut_short, why })
        };
        if self.stopped || self.refused {
            // It does not always say what became of them.
            self.calls.clear();
        }
        let mut ended = Ended::default();
        match answer {
            Err(refused) => {
                ended.error = true;
                ended.wrong = wrong(false, &self.why(refused));
            }
            Ok(said) => {
                ended.wrong = match text(&said["stopReason"]) {
                    "cancelled" if self.stopped => wrong(true, "Stopped."),
                    // It does not go on without what it has asked for.
                    "cancelled" if self.refused => {
                        heard.said.push(Said::Note {
                            text: "Stopped, because that was not allowed.".into(),
                            level: Level::Info,
                            parent: None,
                        });
                        None
                    }
                    "cancelled" => wrong(true, "The turn was cancelled."),
                    "max_tokens" => wrong(false, "The answer is longer than the model may write."),
                    "max_turn_requests" => wrong(false, "The turn took too many steps."),
                    "refusal" => wrong(false, "The model does not want to go on."),
                    _ => None,
                };
                self.uses(&said["usage"]);
                ended.used.push(Used {
                    model: self.now(What::Model).unwrap_or_default(),
                    also: None,
                    input: self.used.0,
                    output: self.used.1,
                    window: 0,
                });
            }
        }
        // When the last word was said.
        heard.said.push(Said::Reply(Box::new(reply(Vec::new()))));
        heard.said.push(Said::Ended(Box::new(ended)));
    }

    /// It says what one turn took.
    fn uses(&mut self, usage: &Value) {
        let count = |keys: &[&str]| -> u64 {
            let counts = keys.iter().filter_map(|key| usage[*key].as_u64());
            counts.fold(0, u64::saturating_add)
        };
        let input = count(&["inputTokens", "cachedReadTokens", "cachedWriteTokens"]);
        let output = count(&["outputTokens", "thoughtTokens"]);
        self.used.0 = self.used.0.saturating_add(input);
        self.used.1 = self.used.1.saturating_add(output);
    }

    // ---- what it may do ------------------------------------------------------------------

    fn wants(&mut self, id: Value, params: &Value, heard: &mut Heard) {
        let call = &params["toolCall"];
        let option = |kind: &str| {
            let mut all = params["options"].as_array().into_iter().flatten();
            all.find(|option| option["kind"] == kind)
        };
        let named = |kind: &str| Some(option(kind)?["optionId"].as_str()?.to_string());
        let (once, always) = (named("allow_once"), named("allow_always"));
        let none = once.is_none() && always.is_none();
        if none || self.asks.len() == ASKS {
            let why = match none {
                true => "asked for something that Playdown does not know, so it was refused.",
                false => "asked for too many things at the same time, so one was refused.",
            };
            heard.said.push(Said::Note {
                text: format!("{} {why}", self.who.name),
                level: Level::Warn,
                parent: None,
            });
            return heard.write.push(rpc::answer(&id, cancelled()));
        }
        let tool = text(&call["toolCallId"]);
        // What it says of the call here is not said again.
        let known = known(&mut self.calls, tool);
        known.learn(call);
        let mut call = known.call(tool, &self.cwd);
        if known.shown {
            heard.said.push(Said::Call(call.clone()));
        }
        let label = option("allow_always").map(|option| clip(text(&option["name"]), 120));
        let label = label.filter(|label| !label.is_empty());
        let label = label.unwrap_or_else(|| "Always allow".into());
        if once.is_none() {
            // The only way to allow it: nobody may take that for this one time.
            let detail = &mut call.title.detail;
            *detail = format!("{detail} ({label})").trim().into();
        }
        self.asked += 1;
        let name = format!("acp-{}", self.asked);
        heard.said.push(Said::Wants(Box::new(Ask {
            id: name.clone(),
            call,
            questions: None,
            always: (always.is_some() && once.is_some()).then_some(Always {
                label,
                // It is the agent's own affair how long it keeps it.
                lasts: false,
            }),
        })));
        self.asks.push(Asked {
            name,
            id,
            once,
            always,
            reject: named("reject_once"),
        });
    }

    fn take(&mut self, name: &str) -> Option<Asked> {
        let at = self.asks.iter().position(|ask| ask.name == name)?;
        Some(self.asks.remove(at))
    }

    fn cancel_asks(&mut self, heard: &mut Heard) {
        let asks = self.asks.drain(..);
        let lines = asks.map(|ask| rpc::answer(&ask.id, cancelled()));
        heard.write.extend(lines);
    }
}

fn known<'a>(calls: &'a mut HashMap<String, Known>, id: &str) -> &'a mut Known {
    if calls.len() == CALLS && !calls.contains_key(id) {
        // Of those nothing was ever heard again.
        calls.clear();
    }
    calls.entry(id.into()).or_default()
}

fn cancelled() -> Value {
    json!({ "outcome": { "outcome": "cancelled" } })
}

fn selected(option: &str) -> Value {
    json!({ "outcome": { "outcome": "selected", "optionId": option } })
}

fn reply(blocks: Vec<Block>) -> Reply {
    Reply {
        uuid: None,
        at: None,
        parent: None,
        message: None,
        model: None,
        blocks,
        context: None,
        thought_ms: None,
    }
}

/// A part of an older answer.
fn says(block: Block) -> Said {
    Said::Reply(Box::new(reply(vec![block])))
}

fn past(said: &Value) -> Option<Past> {
    let title = text(&said["title"]).trim();
    Some(Past {
        id: said["sessionId"]
            .as_str()
            .filter(|id| is_session(id))?
            .into(),
        title: (!title.is_empty()).then(|| clip(title, 200)),
        at: at(&said["updatedAt"]),
        cwd: text(&said["cwd"]).into(),
    })
}

impl Speaks for Acp {
    fn begins(&mut self, how: &Start) -> Heard {
        // Of the process before it nothing holds, but the names of what it asked.
        *self = Acp {
            start: how.clone(),
            asked: self.asked,
            ..Acp::new(self.who, &self.cwd)
        };
        let params = json!({
            "protocolVersion": VERSION,
            "clientCapabilities": {
                "fs": { "readTextFile": false, "writeTextFile": false },
                "terminal": false,
            },
            "clientInfo": {
                "name": "playdown", "title": "Playdown", "version": env!("CARGO_PKG_VERSION"),
            },
        });
        Heard {
            said: Vec::new(),
            write: vec![self.rpc.ask("initialize", params, Waits::Hello)],
        }
    }

    fn heard(&mut self, line: &str) -> Option<Heard> {
        let mut heard = Heard::default();
        match self.rpc.read(line)? {
            Got::Answer(what, answer) => self.answered(what, answer, &mut heard),
            Got::Asks { id, method, params } => match method.as_str() {
                "session/request_permission" => self.wants(id, &params, &mut heard),
                method => {
                    let why = format!("{} is not supported by Playdown", clip(method, 80));
                    let line = rpc::refuse(&id, rpc::UNKNOWN_METHOD, &why);
                    heard.write.push(line);
                }
            },
            Got::Tells { method, mut params } if method == "session/update" => {
                let of = params["sessionId"].as_str();
                if self.session.is_none() || self.session.as_deref() == of {
                    self.update(params["update"].take(), &mut heard);
                }
            }
            Got::Tells { .. } | Got::Nothing => {}
        }
        Some(heard)
    }

    fn tell(&mut self, what: Tell) -> Heard {
        let mut heard = Heard::default();
        match what {
            Tell::Say { text, pictures } => {
                // What it did by itself is over with that.
                self.over(&mut heard);
                (self.answers, self.stopped, self.refused) = (true, false, false);
                let params = self.prompt(&text, pictures);
                let line = self
                    .rpc
                    .ask_in_pieces("session/prompt", params, Waits::Prompt);
                heard.write.push(line);
            }
            Tell::Stop => {
                self.stopped = true;
                let params = json!({ "sessionId": self.session });
                heard.write.push(rpc::tell("session/cancel", params));
                self.cancel_asks(&mut heard);
            }
            Tell::Allow { ask, always, .. } => {
                if let Some(ask) = self.take(ask) {
                    let first = if always { &ask.always } else { &ask.once };
                    let option = first.as_ref().or(ask.once.as_ref()).or(ask.always.as_ref());
                    let answer = option.map_or_else(cancelled, |option| selected(option));
                    heard.write.push(rpc::answer(&ask.id, answer));
                }
            }
            Tell::Deny { ask, .. } => {
                if let Some(ask) = self.take(ask) {
                    self.refused = true;
                    let answer = ask.reject.as_deref().map_or_else(cancelled, selected);
                    heard.write.push(rpc::answer(&ask.id, answer));
                }
            }
            Tell::Mode { to, .. } => drop(self.sets(What::Mode, to, &mut heard)),
            // Without a model there is none to change to.
            Tell::Model(model) => {
                if let Some(model) = model {
                    self.sets(What::Model, model, &mut heard);
                }
            }
            Tell::Effort(level) => {
                let mut options = self.options.iter().filter(|one| one.what == What::Effort);
                let as_it_likes = |one: &Chosen| one.all.iter().any(|one| one.value == AS_IT_LIKES);
                let can = level.is_some() || options.any(as_it_likes);
                if can {
                    self.sets(What::Effort, level.unwrap_or(AS_IT_LIKES), &mut heard);
                }
            }
            Tell::Over => self.over(&mut heard),
            Tell::Title(_) => {}
        }
        heard
    }
}

impl Acp {
    /// The `params` of a message. Pictures are read when it is written.
    fn prompt(&self, words: &str, pictures: Vec<(String, PathBuf)>) -> Vec<Piece> {
        let session = json!(self.session);
        let start = format!(r#"{{"sessionId":{session},"prompt":["#);
        let part = |words: &str| json!({ "type": "text", "text": words }).to_string();
        if !self.pictures {
            // It can look at them where they are, as at any other file.
            let paths = pictures.iter().map(|(_, path)| path.display().to_string());
            let words = with_files(words, &paths.collect::<Vec<_>>());
            return vec![Piece::Text(format!("{start}{}]}}", part(&words)))];
        }
        let mut text = start;
        let mut pieces = Vec::new();
        for (nth, (mime, path)) in pictures.into_iter().enumerate() {
            let (comma, mime) = (if nth > 0 { "," } else { "" }, Value::from(mime));
            text += &format!(r#"{comma}{{"type":"image","mimeType":{mime},"data":""#);
            pieces.push(Piece::Text(std::mem::take(&mut text)));
            pieces.push(Piece::File(path));
            text += r#""}"#;
        }
        if !words.is_empty() {
            let comma = if pieces.is_empty() { "" } else { "," };
            text += &format!("{comma}{}", part(words));
        }
        text += "]}";
        pieces.push(Piece::Text(text));
        pieces
    }
}

#[cfg(test)]
mod tests;
