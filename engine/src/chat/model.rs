//! A conversation as a chat shows it: turns, each with what the person wrote and
//! rows below it (text, calls of tools, notes). What a tool answers goes to its
//! call, and what a subagent does to the call that started it.
//!
//! Only the newest part is kept in memory. No clock, no disk, no process.

use super::flow::{self, Flow, OnDisk, Over};
use super::said::{self, Block, Ended, Found, Kind, Level, Listed, Reply, Said, Sort, Step, Task};
use super::said::{Prompt, TaskOver};
use super::text::{Limits, Text, ALL, LONG};
use super::tools::{self, any_text, text, Diff, Title};
use serde_json::{Number, Value};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};

/// The newest turns that are kept.
const TURNS: usize = 100;
/// How much of a conversation is kept, and how much is left when it was more.
const MOST: usize = 8 * 1024 * 1024;
const LESS: usize = 7 * 1024 * 1024;
/// How much more may have come since it was counted what is kept.
const UNCOUNTED: usize = 256 * 1024;
const CUT: &str = "This turn is too long to show all of it. Its first part is left out.";
/// Pictures with one message that are shown.
pub const PICTURES: usize = 8;

pub struct Row {
    /// Of the row, and of its call if it is one.
    pub id: u32,
    pub what: What,
}

pub enum What {
    Text {
        text: Text,
        /// Where all of it is on disk, when it is not kept whole: the line, and
        /// which of its parts.
        whole: Option<Box<(String, usize)>>,
    },
    Thinking {
        on: bool,
        since: u64,
        ms: Option<Number>,
    },
    Note(Text, Level),
    Compact,
    Over(Over),
    Tool,
}

/// What a call is asked to do, as far as it is shown.
pub enum Input {
    Nothing,
    Command(Text),
    /// The state of each, and what it is about.
    ToDo(Vec<(Value, String)>),
    Plan(Text),
    Diff(Diff),
    /// The background task to stop.
    Stops(String),
}

/// How something that goes on in the background is.
#[derive(Default, Clone)]
pub struct Behind {
    pub status: String,
    /// What a subagent reports.
    pub result: Option<Text>,
    pub ms: Option<Number>,
}

#[derive(Default)]
pub struct Agent {
    pub kind: String,
    description: String,
    /// The turn does not wait for it.
    pub background: bool,
    /// It was started by this process, not read from disk.
    pub live: bool,
    pub rows: Vec<Row>,
}

pub struct Tool {
    pub id: String,
    pub name: String,
    turn: u64,
    pub title: Title,
    pub input: Input,
    /// The input while it is being written.
    writing: String,
    pub found: Option<Text>,
    pub error: bool,
    pub done: bool,
    pub behind: Option<Behind>,
    pub agent: Option<Box<Agent>>,
    pub flow: Option<Box<Flow>>,
}

/// Something that runs beside the turn.
#[derive(Debug, Clone)]
pub struct Running {
    id: String,
    pub kind: Kind,
    pub name: String,
    pub since: u64,
    pub tool: Option<String>,
    /// The turn waits for it after all.
    waits: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Whole {
    /// As a client sent it.
    File(PathBuf),
    /// In the files of Claude Code: the line that it is in, and its place there.
    OnDisk(String, usize),
}

pub struct Picture {
    pub mime: String,
    pub whole: Whole,
    /// Small enough for a list, as a `data:` address. Empty: there is none.
    pub small: Option<String>,
}

impl Picture {
    pub fn file(&self) -> Option<&Path> {
        match &self.whole {
            Whole::File(path) => Some(path),
            Whole::OnDisk(..) => None,
        }
    }
}

pub struct Person {
    pub text: Text,
    /// Names of files that came with it.
    pub files: Vec<String>,
    pub images: usize,
    pub pictures: Vec<Picture>,
    pub command: Option<String>,
    /// What the client called this message.
    pub cid: Option<String>,
}

#[derive(Clone)]
pub struct Outcome {
    pub cost: Option<Number>,
    pub ms: Option<Number>,
}

pub struct Turn {
    pub key: u32,
    pub person: Option<Person>,
    pub rows: Vec<Row>,
    pub done: bool,
    pub outcome: Option<Outcome>,
    /// The last line of Claude in it: where a fork can begin.
    pub last: Option<String>,
    pub at: Option<u64>,
    pub until: Option<u64>,
    /// Goes up with every change.
    pub version: u64,
    /// Its first rows are not kept, and its first one says so.
    cut: bool,
}

impl Turn {
    /// One that nothing is known of but what is shown.
    pub fn of(key: u32, rows: Vec<Row>) -> Turn {
        Turn {
            key,
            person: None,
            rows,
            done: true,
            outcome: None,
            last: None,
            at: None,
            until: None,
            version: 0,
            cut: false,
        }
    }
}

/// A turn that is not kept anymore, as far as it is not on disk.
#[derive(Clone)]
pub struct Gone {
    pub key: u32,
    pub last: Option<String>,
    pub outcome: Option<Outcome>,
    pub at: Option<u64>,
    pub until: Option<u64>,
}

pub struct Command {
    pub name: String,
    pub hint: String,
    pub about: String,
}

pub struct Offered {
    pub value: String,
    pub name: String,
    pub about: String,
}

/// Where rows go.
#[derive(Clone, Copy)]
enum Place {
    Turn(u64),
    Agent(u32),
    /// Work of a tool that shows none.
    Nowhere,
}

#[derive(Default)]
pub struct Model {
    cwd: String,
    pub turns: VecDeque<Turn>,
    pub gone: Vec<Gone>,
    pub tools: HashMap<u32, Tool>,
    /// By the names that Claude Code has for them.
    calls: HashMap<String, u32>,
    tasks: HashMap<String, u32>,
    /// Those that were said to have ended: it is told twice.
    over: HashSet<String>,
    /// The message that is being written, and the rows of its parts.
    message: Option<String>,
    parts: HashMap<(String, u64), (Place2, Sort)>,
    /// How many parts of a message came in full.
    whole: HashMap<String, u64>,
    flows: Vec<u32>,
    pub running: Vec<Running>,
    pub session: Option<String>,
    pub model: Option<String>,
    pub mode: String,
    pub commands: Vec<Command>,
    /// Goes up when `commands` change.
    pub commands_version: u64,
    pub offered: Vec<Offered>,
    pub effort: Option<String>,
    pub ultracode: bool,
    /// The person has stopped the turn: that is no error.
    pub stopping: bool,
    pub busy: bool,
    pub context: u64,
    pub cost: Option<Number>,
    /// How much context a model has, and which one.
    pub window: Option<(u64, String)>,
    pub used: (u64, u64),
    /// What came before the first turn is on disk, but was not read.
    pub truncated: bool,
    reading: bool,
    /// For a moment only: nothing in it is cut.
    all: bool,
    next: u32,
    changes: u64,
    bytes: usize,
    uncounted: usize,
}

/// A row that is being written.
#[derive(Clone, Copy)]
struct Place2(u64, u32);

impl Model {
    pub fn new(cwd: &str) -> Model {
        Model {
            cwd: cwd.into(),
            mode: "default".into(),
            ..Model::default()
        }
    }

    /// One that keeps texts as long as they are, to look something up in.
    pub fn of_all(cwd: &str) -> Model {
        Model {
            all: true,
            reading: true,
            ..Model::new(cwd)
        }
    }

    fn limits(&self) -> &'static Limits {
        if self.all {
            &ALL
        } else {
            &LONG
        }
    }

    pub fn cwd(&self) -> &str {
        &self.cwd
    }

    /// How many turns there were, with those that are not kept.
    pub fn len(&self) -> u64 {
        (self.gone.len() + self.turns.len()) as u64
    }

    pub fn turn(&self, ix: u64) -> Option<&Turn> {
        let at = usize::try_from(ix).ok()?.checked_sub(self.gone.len())?;
        self.turns.get(at)
    }

    pub fn call(&self, id: Option<&str>) -> Option<&Tool> {
        self.tools.get(self.calls.get(id?)?)
    }

    /// Calls of workflows, the oldest first.
    pub fn flows(&self) -> impl DoubleEndedIterator<Item = (&Tool, &Flow)> {
        let tools = self.flows.iter().filter_map(|id| self.tools.get(id));
        tools.filter_map(|tool| Some((tool, tool.flow.as_deref()?)))
    }

    pub fn flow_mut(&mut self, call: &str) -> Option<&mut Flow> {
        let id = *self.calls.get(call)?;
        self.touch_tool(id);
        self.tools.get_mut(&id)?.flow.as_deref_mut()
    }

    /// Agents at work, or a workflow. A command does not count: a server may run
    /// for days.
    pub fn agents_run(&self) -> bool {
        self.running.iter().any(|one| one.kind != Kind::Command)
    }

    /// The same without those that the turn waits for.
    pub fn agents_behind(&self) -> usize {
        let behind = |one: &&Running| one.kind != Kind::Command && !one.waits;
        self.running.iter().filter(behind).count()
    }

    /// The newest picture that has no small copy yet, among the turns from `from` to
    /// before `until`: its turn, and its place there.
    pub fn bare_picture(&self, from: u64, until: u64) -> Option<(u64, usize, Whole)> {
        let first = self.gone.len() as u64;
        let turns = self.turns.iter().enumerate().rev();
        let mut turns = turns.map(|(at, turn)| (first + at as u64, turn));
        turns.find_map(|(ix, turn)| {
            let pictures = &turn.person.as_ref()?.pictures;
            let nth = pictures
                .iter()
                .position(|picture| picture.small.is_none())?;
            let whole = pictures[nth].whole.clone();
            (from..until).contains(&ix).then_some((ix, nth, whole))
        })
    }

    pub fn has_small(&mut self, ix: u64, nth: usize, small: String) {
        self.uncounted += small.len();
        self.touch(ix);
        let at = ix.checked_sub(self.gone.len() as u64);
        let turn = at.and_then(|at| self.turns.get_mut(at as usize));
        let person = turn.and_then(|turn| turn.person.as_mut());
        if let Some(picture) = person.and_then(|person| person.pictures.get_mut(nth)) {
            picture.small = Some(small);
        }
    }

    /// The turn that clients know by this name: its number.
    pub fn with_key(&self, key: &str) -> Option<u64> {
        let key: u32 = key.strip_prefix('k')?.parse().ok()?;
        let gone = self.gone.iter().map(|turn| turn.key);
        let mut keys = gone.chain(self.turns.iter().map(|turn| turn.key));
        keys.position(|of| of == key).map(|ix| ix as u64)
    }

    // ---- where things are --------------------------------------------------

    fn number(&mut self) -> u32 {
        self.next += 1;
        self.next
    }

    fn touch(&mut self, ix: u64) {
        self.changes += 1;
        let at = ix.checked_sub(self.gone.len() as u64);
        if let Some(turn) = at.and_then(|at| self.turns.get_mut(at as usize)) {
            turn.version = self.changes;
        }
    }

    fn touch_tool(&mut self, id: u32) {
        if let Some(turn) = self.tools.get(&id).map(|tool| tool.turn) {
            self.touch(turn);
        }
    }

    fn begin(&mut self, person: Option<Person>, at: Option<u64>, done: bool) -> u64 {
        let key = self.number();
        self.turns.push_back(Turn {
            person,
            done,
            at,
            ..Turn::of(key, Vec::new())
        });
        let ix = self.len() - 1;
        self.touch(ix);
        self.uncounted += UNCOUNTED / 64;
        ix
    }

    fn last(&mut self) -> u64 {
        match self.turns.is_empty() {
            true => self.begin(None, None, false),
            false => self.len() - 1,
        }
    }

    fn last_turn(&mut self) -> &mut Turn {
        let ix = self.last();
        self.touch(ix);
        self.turns.back_mut().expect("there is one now")
    }

    /// For what Claude does without having been asked: a turn of its own, so that
    /// the one that has ended keeps its time and cost.
    fn own(&mut self) -> u64 {
        match self.turns.back() {
            Some(last) if !last.done || (last.person.is_none() && last.outcome.is_none()) => {
                self.len() - 1
            }
            _ => self.begin(None, None, true),
        }
    }

    /// It goes on by itself: something in the background has reported.
    fn wake(&mut self) {
        if !self.busy {
            self.busy = true;
            self.stopping = false;
            self.own();
            self.last_turn().done = false;
        }
    }

    fn place(&mut self, parent: Option<&str>) -> Place {
        match parent.and_then(|parent| self.calls.get(parent)) {
            Some(id) if self.tools.get(id).is_some_and(|t| t.agent.is_some()) => Place::Agent(*id),
            Some(_) => Place::Nowhere,
            None => Place::Turn(self.last()),
        }
    }

    fn turn_of(&self, place: Place) -> Option<u64> {
        match place {
            Place::Turn(ix) => Some(ix),
            Place::Agent(id) => Some(self.tools.get(&id)?.turn),
            Place::Nowhere => None,
        }
    }

    fn push(&mut self, place: Place, what: What) -> u32 {
        let id = self.number();
        let row = Row { id, what };
        let turn = self.turn_of(place);
        let gone = self.gone.len() as u64;
        match place {
            Place::Turn(ix) => {
                let at = ix.checked_sub(gone).map(|at| at as usize);
                if let Some(turn) = at.and_then(|at| self.turns.get_mut(at)) {
                    turn.rows.push(row);
                }
            }
            Place::Agent(tool) => {
                let agent = self.tools.get_mut(&tool).and_then(|t| t.agent.as_mut());
                if let Some(agent) = agent {
                    agent.rows.push(row);
                }
            }
            Place::Nowhere => {}
        }
        if let Some(turn) = turn {
            self.touch(turn);
        }
        id
    }

    /// The row that a part of the message is written to.
    fn part(&mut self, index: u64) -> Option<(u64, &mut Row)> {
        let key = (self.message.clone()?, index);
        let Place2(ix, id) = self.parts.get(&key)?.0;
        self.touch(ix);
        let at = ix.checked_sub(self.gone.len() as u64)?;
        let rows = &mut self.turns.get_mut(at as usize)?.rows;
        let row = rows.iter_mut().rev().find(|row| row.id == id)?;
        Some((ix, row))
    }

    // ---- what comes ----------------------------------------------------------

    /// What the person sends.
    pub fn ask(&mut self, words: &str, pictures: Vec<Picture>, cid: Option<String>, now: u64) {
        let command = words.strip_prefix('/').and_then(|rest| {
            let name = rest.split(char::is_whitespace).next()?;
            let good = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | ':' | '-');
            let known = self.commands.is_empty() || self.commands.iter().any(|c| c.name == name);
            let is = !name.is_empty() && name.chars().all(good) && known;
            is.then(|| format!("/{name}"))
        });
        self.stopping = false;
        let mut person = Person::new(words, command);
        person.images = pictures.len();
        person.pictures = pictures;
        person.pictures.truncate(PICTURES);
        person.cid = cid;
        self.begin(Some(person), Some(now), false);
        self.busy = true;
        self.fit();
    }

    pub fn take(&mut self, said: Said, size: usize, now: u64) {
        self.uncounted += size;
        match said {
            Said::Begun {
                session,
                model,
                mode,
            } => {
                self.session = session.or(self.session.take());
                self.model = model.or(self.model.take());
                self.mode = mode.unwrap_or_else(|| std::mem::take(&mut self.mode));
            }
            Said::Compacted => {
                let place = Place::Turn(self.last());
                self.push(place, What::Compact);
            }
            Said::Summary => {
                let ix = self.last();
                let rows = &self.last_turn().rows;
                if !matches!(rows.last(), Some(row) if matches!(row.what, What::Compact)) {
                    self.push(Place::Turn(ix), What::Compact);
                }
            }
            Said::Asks => self.wake(),
            Said::Background(list) => self.list(list, now),
            Said::Task(task) => self.task(*task, now),
            Said::Note {
                text,
                level,
                parent,
            } => self.note(&text, level, parent.as_deref()),
            Said::MessageBegins(id) => {
                self.wake();
                self.message = id;
            }
            Said::BlockBegins(index, block) => self.part_begins(index, block, now),
            Said::TextGrows(index, more) => {
                let most = self.limits().answer;
                if let Some((_, row)) = self.part(index) {
                    if let What::Text { text, .. } = &mut row.what {
                        text.push(&more, most);
                    }
                }
            }
            Said::InputGrows(index, more) => {
                let id = self.part(index).map(|(_, row)| row.id);
                if let Some(tool) = id.and_then(|id| self.tools.get_mut(&id)) {
                    tool.writing.push_str(&more);
                }
            }
            Said::BlockEnds(index) => self.part_ends(index, now),
            Said::Reply(reply) => self.reply(*reply, Some(now)),
            Said::Found { found, about } => self.found(found, &about),
            Said::TaskOver(over) => self.task_over(*over),
            Said::Ended(ended) => self.ended(*ended),
            Said::Prompt(prompt) => self.prompt(*prompt),
            Said::Interrupted => self.note("Stopped.", Level::Info, None),
            Said::Wants { .. } | Said::Answers { .. } | Said::Nothing => {}
        }
        self.fit();
    }

    fn part_begins(&mut self, index: u64, block: Block, now: u64) {
        let Some(message) = self.message.clone() else {
            return;
        };
        let ix = self.last();
        let sort = block.sort();
        let id = match block {
            Block::Text(text) => {
                let text = Text::new(&text, self.limits().answer);
                self.push(Place::Turn(ix), What::Text { text, whole: None })
            }
            Block::Thinking => {
                let thinking = What::Thinking {
                    on: true,
                    since: now,
                    ms: None,
                };
                self.push(Place::Turn(ix), thinking)
            }
            // The input comes after it.
            Block::Tool { id, name, .. } => {
                self.new_tool(Place::Turn(ix), id, name, &Value::Null, None)
            }
            Block::Found(found) => return self.found(vec![found], &Value::Null),
        };
        self.parts.insert((message, index), (Place2(ix, id), sort));
    }

    fn part_ends(&mut self, index: u64, now: u64) {
        let Some((_, row)) = self.part(index) else {
            return;
        };
        if let What::Thinking { on, since, ms } = &mut row.what {
            *on = false;
            *ms = Some(now.saturating_sub(*since).into());
        }
        let id = row.id;
        let (cwd, limits) = (self.cwd.clone(), self.limits());
        if let Some(tool) = self.tools.get_mut(&id) {
            // One that is not whole comes with the message.
            if let Ok(input) = serde_json::from_str(&tool.writing) {
                let first = said::first_text_of(&tool.writing);
                tool.asked(&input, first.as_deref(), &cwd, limits);
            }
        }
    }

    /// `now`: it is being said. `None`: it is read from disk.
    fn reply(&mut self, reply: Reply, now: Option<u64>) {
        let parent = reply.parent.as_deref();
        let place = self.place(parent);
        if parent.is_none() {
            let turn = self.last_turn();
            turn.last = reply.uuid.clone().or(turn.last.take());
            turn.until = reply.at.or(now).or(turn.until);
        }
        for (n, block) in reply.blocks.into_iter().enumerate() {
            let mut written = None;
            if let (Some(_), None, Some(message)) = (now, parent, &reply.message) {
                let nth = self.whole.entry(message.clone()).or_default();
                let part = self.parts.get(&(message.clone(), *nth));
                *nth += 1;
                // A part that was never written bit by bit may be among them.
                written = part.filter(|(_, sort)| *sort == block.sort());
            }
            let written = written.map(|(Place2(ix, id), _)| (*ix, *id));
            let at = reply.uuid.as_ref().map(|uuid| (uuid.clone(), n));
            self.block(block, place, written, at, now, reply.thought_ms.as_ref());
        }
        if parent.is_none() {
            if let Some(context) = reply.context.filter(|n| *n > 0) {
                self.context = context;
            }
            self.model = reply.model.or(self.model.take());
        }
    }

    /// A part of an answer in full. `written`: its row, when it is there already.
    fn block(
        &mut self,
        block: Block,
        place: Place,
        written: Option<(u64, u32)>,
        at: Option<(String, usize)>,
        now: Option<u64>,
        thought: Option<&Number>,
    ) {
        let limits = self.limits();
        let row = written.and_then(|(ix, id)| {
            let turn = ix.checked_sub(self.gone.len() as u64)?;
            let rows = &mut self.turns.get_mut(turn as usize)?.rows;
            rows.iter_mut().rev().find(|row| row.id == id)
        });
        match (block, row) {
            (Block::Text(full), row) => {
                let text = Text::new(&full, limits.answer);
                let whole = at.filter(|_| text.goes_on()).map(Box::new);
                match row {
                    Some(row) => row.what = What::Text { text, whole },
                    None if full.trim().is_empty() => return,
                    None => drop(self.push(place, What::Text { text, whole })),
                }
            }
            (Block::Thinking, Some(row)) => {
                if let What::Thinking { on, since, ms } = &mut row.what {
                    *on = false;
                    let took = || now.unwrap_or_default().saturating_sub(*since).into();
                    ms.get_or_insert_with(took);
                }
            }
            (Block::Thinking, None) => {
                let ms = thought.cloned();
                let (on, since) = (false, 0);
                self.push(place, What::Thinking { on, since, ms });
            }
            (Block::Tool { input, first, .. }, Some(row)) => {
                let id = row.id;
                if let Some(tool) = self.tools.get_mut(&id) {
                    tool.asked(&input, first.as_deref(), &self.cwd, limits);
                }
            }
            (
                Block::Tool {
                    id,
                    name,
                    input,
                    first,
                },
                None,
            ) => drop(self.new_tool(place, id, name, &input, first.as_deref())),
            (Block::Found(found), _) => self.found(vec![found], &Value::Null),
        }
        if let Some((ix, _)) = written {
            self.touch(ix);
        }
    }

    fn new_tool(
        &mut self,
        place: Place,
        id: Option<String>,
        name: String,
        input: &Value,
        first: Option<&str>,
    ) -> u32 {
        let number = self.push(place, What::Tool);
        let Some(turn) = self.turn_of(place) else {
            return number;
        };
        let id = id.unwrap_or_else(|| format!("k{number}"));
        self.calls.insert(id.clone(), number);
        let mut tool = Tool {
            agent: tools::is_agent(&name).then(Box::default),
            id,
            name,
            turn,
            title: Title::default(),
            input: Input::Nothing,
            writing: String::new(),
            found: None,
            error: false,
            done: false,
            behind: None,
            flow: None,
        };
        tool.asked(input, first, &self.cwd, self.limits());
        self.tools.insert(number, tool);
        number
    }

    fn found(&mut self, found: Vec<Found>, about: &Value) {
        let limits = self.limits();
        for found in found {
            let Some(id) = self.calls.get(&found.tool).copied() else {
                continue;
            };
            self.touch_tool(id);
            let live = !self.reading;
            let Some(tool) = self.tools.get_mut(&id) else {
                continue;
            };
            tool.answered(&found, about, limits);
            // One in the background answers that it was started, no more.
            if let Some(agent) = tool.agent.as_mut() {
                if found.text.starts_with("Async agent launched") {
                    (agent.background, agent.live) = (true, live);
                    tool.found = None;
                    let runs = || Behind {
                        status: "running".into(),
                        ..Behind::default()
                    };
                    tool.behind.get_or_insert_with(runs);
                    if let Some((_, rest)) = found.text.split_once("agentId: ") {
                        let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
                        let task = rest.split(|c| !word(c)).next().unwrap_or_default();
                        if !task.is_empty() {
                            self.tasks.insert(task.into(), id);
                        }
                    }
                }
            }
            if let (Input::Stops(task), "TaskStop", false) =
                (&tool.input, tool.name.as_str(), found.error)
            {
                // It never reports after that.
                let task = task.clone();
                self.stopped(&task);
            } else if tool.name == "Workflow" && about["runId"].is_string() {
                let live = about["status"] == "async_launched" && live;
                let some = |key: &str| about[key].as_str().map(str::to_string);
                let flow = self.flow_of(id, live);
                flow.run = some("runId");
                flow.task = some("taskId").or(flow.task.take());
                flow.name = flow.name.take().or_else(|| some("workflowName"));
            }
        }
    }

    fn stopped(&mut self, task: &str) {
        let Some(id) = self.tasks.get(task).copied() else {
            return;
        };
        self.touch_tool(id);
        if let Some(tool) = self.tools.get_mut(&id) {
            tool.cut_off();
        }
    }

    /// The run of a workflow, from when it is first heard of.
    fn flow_of(&mut self, id: u32, live: bool) -> &mut Flow {
        let tool = self.tools.get_mut(&id).expect("its call is known");
        if tool.flow.is_none() {
            self.flows.push(id);
        }
        let new = || Box::new(Flow::new(if live { "running" } else { "unknown" }));
        tool.flow.get_or_insert_with(new)
    }

    fn note(&mut self, text: &str, level: Level, parent: Option<&str>) {
        if !text.trim().is_empty() {
            let place = self.place(parent);
            self.push(place, What::Note(Text::new(text, 2_000), level));
        }
    }

    // ---- what runs beside the turn -------------------------------------------

    /// All of it, each time something changes.
    fn list(&mut self, list: Vec<Listed>, now: u64) {
        let before = std::mem::take(&mut self.running);
        let listed = |id: &str| list.iter().any(|one| one.id == id);
        let waits = before.iter().filter(|one| one.waits && !listed(&one.id));
        self.running = waits.cloned().collect();
        for one in list {
            let known = before.iter().find(|known| known.id == one.id);
            self.running.push(Running {
                kind: one.kind,
                name: one.name,
                since: known.map(|k| k.since).or(one.started).unwrap_or(now),
                tool: known.and_then(|known| known.tool.clone()),
                waits: false,
                id: one.id,
            });
        }
    }

    /// What the list does not say, and all of it for a Claude Code that sends none.
    fn track(&mut self, task: &Task, now: u64) {
        let Some(id) = &task.id else {
            return;
        };
        let at = self.running.iter().position(|one| one.id == *id);
        match (task.step, at) {
            (Step::Over, Some(at)) => drop(self.running.remove(at)),
            (Step::Started, Some(at)) => self.running[at].tool.clone_from(&task.tool),
            (Step::Started, None) => {
                let kind = task.kind.unwrap_or(Kind::Command);
                if !(task.inside || task.waits && kind == Kind::Command) {
                    self.running.push(Running {
                        id: id.clone(),
                        kind,
                        name: any_text(&task.said["description"]),
                        since: now,
                        tool: task.tool.clone(),
                        waits: task.waits,
                    });
                }
            }
            _ => {}
        }
    }

    fn task(&mut self, task: Task, now: u64) {
        self.track(&task, now);
        let id = task.tool.as_ref().and_then(|tool| self.calls.get(tool));
        let id = id.copied().filter(|id| self.tools.contains_key(id));
        // What an agent of a workflow runs is no row here.
        if task.inside && id.is_none() {
            return;
        }
        let said = &task.said;
        if let Some(id) = id {
            self.touch_tool(id);
            let tool = &self.tools[&id];
            let of_flow =
                tool.flow.is_some() || tool.name == "Workflow" || task.kind == Some(Kind::Workflow);
            if of_flow && !task.inside {
                return self.flow_task(id, &task, now);
            }
        }
        let limits = self.limits();
        let some = |key: &str| Some(&said[key]).filter(|value| !value.is_null());
        let status = some("status").map(any_text);
        let summary = some("summary").or(some("description")).or(some("message"));
        let summary = summary.and_then(Value::as_str).map(str::to_string);
        if let Some(tool) = id.and_then(|id| self.tools.get_mut(&id)) {
            let behind = tool.behind.get_or_insert_with(Behind::default);
            behind.status = status.clone().unwrap_or_else(|| {
                let step = match task.step {
                    Step::Started => "started",
                    Step::Progress => "progress",
                    Step::Updated => "updated",
                    Step::Over => "notification",
                };
                step.into()
            });
            let report = tool.agent.as_ref().is_some_and(|agent| agent.background);
            if task.step == Step::Over && report && !task.inside {
                if let (Some(report), true) =
                    (said["summary"].as_str(), said["summary_is_report"] == true)
                {
                    behind.result = Some(Text::new(report, limits.report));
                }
                let took = [&said["usage"]["duration_ms"], &said["duration_ms"]];
                let mut took = took.into_iter().filter_map(Value::as_number);
                let took = took.find(|ms| ms.as_f64() > Some(0.0));
                behind.ms = took.cloned().or(behind.ms.take());
            }
        }
        if task.step == Step::Over && !task.inside {
            let said = self.how_it_ended(id, status.as_deref(), summary);
            self.is_over(said, status.as_deref(), task.id.as_deref(), None);
        }
    }

    fn flow_task(&mut self, id: u32, task: &Task, now: u64) {
        let said = &task.said;
        let flow = self.flow_of(id, true);
        flow.task = task.id.clone().or(flow.task.take());
        flow.name = said["workflow_name"]
            .as_str()
            .map(str::to_string)
            .or(flow.name.take());
        if task.step == Step::Started {
            flow.begun(now);
        }
        if let Some(progress) = said["workflow_progress"].as_array() {
            flow.progress(progress);
        }
        if let Some(calls) = said["workflow_agent_tool_calls"].as_array() {
            flow.calls(calls);
        }
        flow.used(&said["usage"]);
        match task.step {
            Step::Updated => {
                if let Some(status) = said["patch"]["status"].as_str() {
                    flow.ended(status, now);
                }
            }
            Step::Over => {
                let status = said["status"].as_str();
                flow.ended(status.unwrap_or("completed"), now);
                let run = flow.task.clone();
                let summary = said["summary"].as_str().map(str::to_string);
                self.is_over(summary, status, run.as_deref(), None);
            }
            _ => {}
        }
    }

    /// The same as it is told to Claude, and so on disk.
    fn task_over(&mut self, over: TaskOver) {
        let limits = self.limits();
        let id = over.tool.as_ref().and_then(|tool| self.calls.get(tool));
        let id = id.copied().filter(|id| self.tools.contains_key(id));
        if let Some(id) = id {
            self.touch_tool(id);
            let tool = &self.tools[&id];
            if tool.flow.is_some() || tool.name == "Workflow" {
                let flow = self.flow_of(id, false);
                flow.status = over.status.clone().unwrap_or_else(|| flow.status.clone());
            } else if let Some(tool) = self.tools.get_mut(&id) {
                tool.behind = Some(Behind {
                    status: over.status.clone().unwrap_or_else(|| "completed".into()),
                    result: over.result.map(|text| Text::new(&text, limits.report)),
                    ms: over.ms.map(Number::from),
                });
            }
        }
        let status = over.status.as_deref();
        let said = self.how_it_ended(id, status, Some(over.summary));
        self.is_over(said, status, over.id.as_deref(), over.parent.as_deref());
    }

    /// What an agent reports is in its card. The chat only says that it ended.
    fn how_it_ended(
        &self,
        id: Option<u32>,
        status: Option<&str>,
        summary: Option<String>,
    ) -> Option<String> {
        let agent = id.and_then(|id| self.tools.get(&id)?.agent.as_deref());
        let Some(agent) = agent.filter(|agent| agent.background) else {
            return summary;
        };
        let how = match status {
            None | Some("" | "completed") => "finished",
            Some("failed") => "failed",
            Some(_) => "was stopped",
        };
        let name = Some(agent.description.as_str()).filter(|name| !name.is_empty());
        Some(format!("Agent \"{}\" {how}", name.unwrap_or("Agent")))
    }

    fn is_over(
        &mut self,
        said: Option<String>,
        status: Option<&str>,
        task: Option<&str>,
        parent: Option<&str>,
    ) {
        let Some(said) = said.filter(|said| !said.trim().is_empty()) else {
            return;
        };
        if task.is_some_and(|task| !self.over.insert(task.into())) {
            return;
        }
        let place = match parent.is_some() || self.busy || self.reading {
            true => self.place(parent),
            false => Place::Turn(self.own()),
        };
        self.push(place, What::Over(flow::over(&said, status)));
    }

    // ---- the end -------------------------------------------------------------

    /// What still seemed to run was cut off.
    fn settle(&mut self) {
        let cut: Vec<u32> = (self.tools.iter().filter(|(_, tool)| !tool.done))
            .map(|(id, _)| *id)
            .collect();
        for id in cut {
            self.touch_tool(id);
            if let Some(tool) = self.tools.get_mut(&id) {
                tool.done = true;
                tool.writing = String::new();
            }
        }
        for (Place2(ix, id), _) in std::mem::take(&mut self.parts).into_values() {
            let at = ix.checked_sub(self.gone.len() as u64);
            let turn = at.and_then(|at| self.turns.get_mut(at as usize));
            let rows = turn.into_iter().flat_map(|turn| turn.rows.iter_mut());
            for row in rows.filter(|row| row.id == id) {
                if let What::Thinking { on, .. } = &mut row.what {
                    *on = false;
                }
            }
            self.touch(ix);
        }
        self.whole.clear();
        self.message = None;
    }

    fn ended(&mut self, ended: Ended) {
        self.busy = false;
        self.settle();
        self.running.retain(|one| !one.waits);
        let turn = self.last_turn();
        turn.done = true;
        turn.outcome = Some(Outcome {
            cost: ended.cost.clone(),
            ms: ended.ms,
        });
        self.cost = ended.cost.or(self.cost.take());
        self.usage(&ended.usage);
        if let Some(wrong) = ended.wrong {
            if self.stopping && wrong.cut_short {
                self.note("Stopped.", Level::Info, None);
            } else {
                self.note(&wrong.why, Level::Error, None);
            }
        }
    }

    /// The process has ended, and what it had in the background with it.
    pub fn process_ended(&mut self, why: Option<&str>, now: u64) {
        self.busy = false;
        self.settle();
        self.running.clear();
        let ids: Vec<u32> = self.tools.keys().copied().collect();
        for id in ids {
            let Some(tool) = self.tools.get_mut(&id) else {
                continue;
            };
            let flow = tool.flow.as_mut().filter(|flow| flow.runs());
            let agent = tool.agent.as_ref();
            if let Some(flow) = flow {
                flow.cut_off(now);
            } else if agent.is_some_and(|agent| agent.background && agent.live) {
                tool.cut_off();
            } else {
                continue;
            }
            self.touch_tool(id);
        }
        if let Some(why) = why {
            self.note(why, Level::Error, None);
        }
    }

    /// `modelUsage`: for each model what the process took so far, and how much
    /// context it has.
    fn usage(&mut self, usage: &Value) {
        let Some(usage) = usage.as_object() else {
            return;
        };
        let count = |of: &Value, key: &str| of[key].as_f64().map_or(0, |n| n.max(0.0) as u64);
        let (mut input, mut output) = (0, 0);
        for of in usage.values() {
            let cached = count(of, "cacheReadInputTokens") + count(of, "cacheCreationInputTokens");
            input += count(of, "inputTokens") + cached;
            output += count(of, "outputTokens");
        }
        if input + output == 0 {
            // Of a run that crashed.
            return;
        }
        self.used = (input, output);
        let current = self.model.as_deref();
        let mine = current.and_then(|current| {
            let plain = bare(current);
            let is = |(name, of): &(&String, &Value)| {
                bare(name) == plain || of["canonicalModel"] == *plain
            };
            usage.iter().find(is)
        });
        // Never a guess among several.
        let only = || usage.iter().next().filter(|_| usage.len() == 1);
        if let Some((name, of)) = mine.or_else(only) {
            let window = count(of, "contextWindow");
            if window > 0 {
                self.window = Some((window, current.unwrap_or(name).into()));
            }
        }
    }

    /// The context of the model, as far as it is that of the current one.
    pub fn context_window(&self) -> Option<u64> {
        let (window, of) = self.window.as_ref()?;
        let now = self.model.as_deref();
        now.is_none_or(|now| bare(now) == bare(of))
            .then_some(*window)
    }

    // ---- from disk -------------------------------------------------------------

    /// What follows is of a conversation on disk, up to [`Model::was_read`].
    pub fn reads(&mut self) {
        self.reading = true;
    }

    pub fn read(&mut self, said: Said, size: usize) {
        self.uncounted += size;
        match said {
            Said::Reply(reply) => self.reply(*reply, None),
            said => return self.take(said, 0, 0),
        }
        self.fit();
    }

    pub fn was_read(&mut self) {
        self.reading = false;
        for turn in &mut self.turns {
            turn.done = true;
        }
        for tool in self.tools.values_mut() {
            tool.done = true;
        }
        self.whole.clear();
    }

    fn prompt(&mut self, prompt: Prompt) {
        let mut person = Person::new(&prompt.text, prompt.command);
        person.images = prompt.pictures.len();
        let line = prompt.line.unwrap_or_default();
        let here = prompt.pictures.into_iter().enumerate();
        let here = here.filter_map(|(at, mime)| Some((at, mime?)));
        person.pictures = here
            .take(PICTURES)
            .map(|(at, mime)| Picture {
                mime,
                whole: Whole::OnDisk(line.clone(), at),
                small: None,
            })
            .collect();
        self.begin(Some(person), prompt.at, true);
    }

    /// From the files of a workflow's run.
    pub fn flow_read(&mut self, call: &str, disk: &OnDisk, rebuild: bool) {
        if let Some(flow) = self.flow_mut(call) {
            flow.read(disk, rebuild);
        }
    }

    // ---- how much is kept --------------------------------------------------------

    pub fn bytes(&self) -> usize {
        self.bytes + self.uncounted
    }

    fn fit(&mut self) {
        if self.all {
            return;
        }
        while self.turns.len() > TURNS {
            self.forget_first();
        }
        if self.uncounted > UNCOUNTED {
            self.count();
        }
        if self.bytes() > MOST {
            self.keep_within(LESS);
        }
    }

    fn count(&mut self) {
        let turns = self.turns.iter();
        let sizes = turns.map(|turn| self.size(&turn.rows, turn.person.as_ref()));
        self.bytes = sizes.sum::<usize>() + self.gone.len() * std::mem::size_of::<Gone>();
        self.uncounted = 0;
    }

    /// No more than this is kept. The oldest turns go first; of a last one that is
    /// too long by itself its oldest rows.
    fn keep_within(&mut self, most: usize) {
        self.count();
        while self.bytes > most {
            if self.turns.len() > 1 {
                self.forget_first();
            } else if self.cut_last() {
                self.count();
            } else {
                return;
            }
        }
    }

    /// Nobody looks at it now. Whole turns go, which are on disk, but never the last
    /// one.
    pub fn shrink(&mut self, most: usize) {
        if self.turns.len() < 2 || self.bytes() <= most {
            return;
        }
        self.count();
        while self.bytes > most && self.turns.len() > 1 {
            self.forget_first();
        }
        self.tools.shrink_to_fit();
        self.calls.shrink_to_fit();
        self.turns.shrink_to_fit();
    }

    /// `false`: there is nothing to leave out.
    fn cut_last(&mut self) -> bool {
        let note = self.number();
        let Some(turn) = self.turns.back_mut() else {
            return false;
        };
        let from = usize::from(turn.cut);
        // Never the last one: it is being written.
        let half = (turn.rows.len() - from) / 2;
        if half == 0 {
            let id = turn.rows.last().map(|row| row.id);
            if !id.is_some_and(|id| self.halve(id)) {
                return false;
            }
        } else {
            let old: Vec<Row> = turn.rows.drain(from..from + half).collect();
            if !std::mem::replace(&mut turn.cut, true) {
                let what = What::Note(Text::new(CUT, 2_000), Level::Info);
                turn.rows.insert(0, Row { id: note, what });
            }
            self.drop_rows(old);
        }
        let ix = self.len() - 1;
        self.touch(ix);
        true
    }

    /// The older half of what a subagent did.
    fn halve(&mut self, id: u32) -> bool {
        let agent = self.tools.get_mut(&id).and_then(|tool| tool.agent.as_mut());
        let Some(agent) = agent.filter(|agent| agent.rows.len() > 1) else {
            return false;
        };
        let half = agent.rows.len() / 2;
        let old: Vec<Row> = agent.rows.drain(..half).collect();
        self.drop_rows(old);
        true
    }

    fn forget_first(&mut self) {
        let Some(turn) = self.turns.pop_front() else {
            return;
        };
        let size = self.size(&turn.rows, turn.person.as_ref());
        self.bytes = self.bytes.saturating_sub(size);
        self.gone.push(Gone {
            key: turn.key,
            last: turn.last,
            outcome: turn.outcome,
            at: turn.at,
            until: turn.until,
        });
        self.drop_rows(turn.rows);
        self.changes += 1;
    }

    fn drop_rows(&mut self, rows: Vec<Row>) {
        for row in rows {
            let Some(tool) = self.tools.remove(&row.id) else {
                continue;
            };
            if self.calls.get(&tool.id) == Some(&row.id) {
                self.calls.remove(&tool.id);
            }
            self.flows.retain(|id| *id != row.id);
            if let Some(agent) = tool.agent {
                self.drop_rows(agent.rows);
            }
        }
    }

    fn size(&self, rows: &[Row], person: Option<&Person>) -> usize {
        let rows = rows.iter().map(|row| {
            let of = match &row.what {
                What::Text { text, .. } | What::Note(text, _) => text.bytes(),
                What::Over(over) => over.name.len(),
                What::Tool => self.tools.get(&row.id).map_or(0, |tool| {
                    let agent = tool.agent.as_ref();
                    tool.bytes() + agent.map_or(0, |agent| self.size(&agent.rows, None))
                }),
                _ => 0,
            };
            std::mem::size_of::<Row>() + of
        });
        let person = person.map_or(0, |person| {
            let pictures = person
                .pictures
                .iter()
                .map(|picture| picture.small.as_ref().map_or(0, String::len));
            person.text.bytes() + pictures.sum::<usize>()
        });
        std::mem::size_of::<Turn>() + rows.sum::<usize>() + person
    }
}

/// "claude-opus-4-6[1m]" is the same model as "claude-opus-4-6".
fn bare(model: &str) -> &str {
    match model.strip_suffix(']').and_then(|m| m.rsplit_once('[')) {
        Some((name, _)) => name,
        None => model,
    }
}

impl Person {
    fn new(words: &str, command: Option<String>) -> Person {
        let (body, files) = tools::split_attached(words);
        Person {
            text: Text::new(body, LONG.message),
            files: files
                .into_iter()
                .map(|path| tools::file_name(path).into())
                .collect(),
            images: 0,
            pictures: Vec::new(),
            command,
            cid: None,
        }
    }
}

impl Tool {
    /// What it is asked to do is known.
    fn asked(&mut self, input: &Value, first: Option<&str>, cwd: &str, limits: &Limits) {
        self.writing = String::new();
        let input = if input.is_null() {
            &Value::Object(Default::default())
        } else {
            input
        };
        self.title = tools::title(&self.name, input, cwd, first);
        if let Some(agent) = &mut self.agent {
            agent.kind = any_text(&input["subagent_type"]);
            agent.description = any_text(&input["description"]);
            return;
        }
        self.input = match self.name.as_str() {
            "Bash" => Input::Command(Text::new(&any_text(&input["command"]), limits.command)),
            "ExitPlanMode" => Input::Plan(Text::new(&any_text(&input["plan"]), limits.message)),
            "TaskStop" => Input::Stops(any_text(&input["task_id"])),
            "Workflow" => Input::Nothing,
            "TodoWrite" if input["todos"].is_array() => {
                let one = |todo: &Value| {
                    let now =
                        todo["status"] == "in_progress" && !text(&todo["activeForm"]).is_empty();
                    let what = &todo[if now { "activeForm" } else { "content" }];
                    let what = super::text::clip(&any_text(what), 200);
                    (todo["status"].clone(), what)
                };
                let todos = input["todos"].as_array().into_iter().flatten();
                Input::ToDo(todos.take(40).map(one).collect())
            }
            name => Diff::of_input(name, input, limits).map_or(Input::Nothing, Input::Diff),
        };
    }

    fn answered(&mut self, found: &Found, about: &Value, limits: &Limits) {
        self.done = true;
        self.error = found.error;
        let (out, err) = (&about["stdout"], &about["stderr"]);
        self.found = match self.name.as_str() {
            "Bash" => {
                let both = [text(out), text(err)];
                let both: Vec<&str> = both.into_iter().filter(|text| !text.is_empty()).collect();
                let both = both.join("\n");
                let said = out.is_string() || err.is_string();
                let all = if said { &both } else { &found.text };
                Some(Text::new(all.trim_end_matches('\n'), limits.output))
            }
            // Nobody is shown what they found.
            "Read" | "Grep" | "Glob" if !found.error => None,
            _ if self.agent.is_some() => Some(Text::new(&found.text, limits.report)),
            _ => Some(Text::new(&found.text, limits.result)),
        };
        if let (Input::Nothing | Input::Diff(_), None) = (&self.input, &self.agent) {
            if let Some(diff) = Diff::of_patch(&about["structuredPatch"], limits) {
                self.input = Input::Diff(diff);
            }
        }
    }

    /// It is in the background, and will not be heard of again.
    fn cut_off(&mut self) {
        let behind = self.behind.get_or_insert_with(Behind::default);
        let status = behind.status.to_ascii_lowercase();
        let runs = ["", "running", "started", "progress", "updated"];
        if runs.contains(&status.as_str()) {
            behind.status = "stopped".into();
        }
    }

    fn bytes(&self) -> usize {
        let input = match &self.input {
            Input::Command(text) | Input::Plan(text) => text.bytes(),
            Input::Diff(diff) => diff.bytes(),
            Input::ToDo(todos) => todos.iter().map(|(_, what)| what.len() + 64).sum(),
            _ => 0,
        };
        let found = self.found.as_ref().map_or(0, Text::bytes);
        let report = self.behind.as_ref().and_then(|b| b.result.as_ref());
        std::mem::size_of::<Tool>()
            + self.title.detail.len()
            + self.writing.len()
            + input
            + found
            + report.map_or(0, Text::bytes)
            + self.flow.as_ref().map_or(0, |flow| flow.bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn of_one_that_nobody_looks_at_the_last_turns_stay() {
        let mut model = Model::new("/w");
        for n in 0..20 {
            model.ask(&format!("{n} {}", "x".repeat(10_000)), Vec::new(), None, 0);
            model.process_ended(None, 0);
        }
        let last = model.turns.back().unwrap().key;
        model.shrink(1 << 20);
        assert_eq!(model.turns.len(), 20, "it is small enough");
        model.shrink(50_000);
        assert!(
            (2..=5).contains(&model.turns.len()),
            "{}",
            model.turns.len()
        );
        assert_eq!(model.len(), 20);
        assert!(model.bytes() <= 50_000);
        model.shrink(1);
        assert_eq!((model.turns.len(), model.turns[0].key), (1, last));
        assert_eq!(model.gone.len(), 19);
    }
    use serde_json::json;

    fn says(chat: &mut Model, line: Value) {
        let line = line.to_string();
        chat.take(said::live(&line).unwrap(), line.len(), 1_000);
    }

    fn turn(chat: &mut Model, n: usize, text: &str) {
        chat.ask(&format!("{n}"), Vec::new(), None, 1_000);
        let content = json!([{ "type": "text", "text": text }]);
        let message = json!({ "id": format!("m{n}"), "content": content });
        says(
            chat,
            json!({ "type": "assistant", "uuid": format!("u{n}"), "message": message }),
        );
        says(
            chat,
            json!({ "type": "result", "subtype": "success", "duration_ms": 5 }),
        );
    }

    #[test]
    fn a_hundred_turns_are_kept() {
        let mut chat = Model::new("/w");
        (0..250).for_each(|n| turn(&mut chat, n, "fine"));
        assert_eq!(
            (chat.turns.len(), chat.gone.len(), chat.len()),
            (100, 150, 250)
        );
        assert_eq!(chat.gone[149].last.as_deref(), Some("u149"));
        // They keep their place.
        assert!(chat.turn(149).is_none());
        assert_eq!(chat.turn(150).unwrap().last.as_deref(), Some("u150"));
        assert_eq!(chat.turn(249).unwrap().last.as_deref(), Some("u249"));
        assert!(chat.turn(250).is_none());
    }

    #[test]
    fn a_conversation_takes_no_more_than_its_share() {
        let mut chat = Model::new("/w");
        // 200 KB each.
        let text = "x".repeat(300_000);
        for n in 0..90 {
            turn(&mut chat, n, &text);
            chat.count();
            assert!(chat.bytes() <= MOST, "{} after {n}", chat.bytes());
        }
        assert!(chat.turns.len() > 30 && chat.len() == 90);
        let whole = match &chat.turns[0].rows[0].what {
            What::Text { text, whole } => (text.goes_on(), whole.clone()),
            _ => panic!("it is a text"),
        };
        let first = chat.gone.len();
        assert_eq!(whole, (true, Some(Box::new((format!("u{first}"), 0)))));
    }

    #[test]
    fn a_turn_that_is_too_long_loses_its_first_part() {
        let mut chat = Model::new("/w");
        chat.ask("go", Vec::new(), None, 0);
        let output = "y".repeat(16_000);
        let tools = 2_000;
        for n in 0..tools {
            let id = format!("t{n}");
            let input = json!({ "command": "ls" });
            let call = json!({ "type": "tool_use", "id": id, "name": "Bash", "input": input });
            says(
                &mut chat,
                json!({ "type": "assistant", "message": { "content": [call] } }),
            );
            let found = json!({ "type": "tool_result", "tool_use_id": id, "content": output });
            says(
                &mut chat,
                json!({ "type": "user", "message": { "content": [found] } }),
            );
        }
        chat.count();
        assert!(chat.bytes() <= MOST);
        let rows = &chat.turns[0].rows;
        assert!((200..600).contains(&rows.len()), "{}", rows.len());
        assert!(matches!(&rows[0].what, What::Note(text, _) if text.as_str() == CUT));
        let notes = rows.iter().filter(|row| matches!(row.what, What::Note(..)));
        assert_eq!(notes.count(), 1);
        // And nothing else is kept of those.
        assert_eq!(
            (chat.tools.len(), chat.calls.len()),
            (rows.len() - 1, rows.len() - 1)
        );
        assert!(chat.call(Some("t1999")).unwrap().done);
    }

    #[test]
    fn an_agent_that_does_too_much_loses_its_first_part() {
        let mut chat = Model::new("/w");
        chat.ask("go", Vec::new(), None, 0);
        let call = json!({ "type": "tool_use", "id": "a", "name": "Task", "input": {} });
        says(
            &mut chat,
            json!({ "type": "assistant", "message": { "content": [call] } }),
        );
        for _ in 0..100 {
            let content = json!([{ "type": "text", "text": "z".repeat(190_000) }]);
            says(
                &mut chat,
                json!({ "type": "assistant", "parent_tool_use_id": "a", "message": { "content": content } }),
            );
        }
        chat.count();
        assert!(chat.bytes() <= MOST);
        let rows = &chat.call(Some("a")).unwrap().agent.as_ref().unwrap().rows;
        assert!((15..60).contains(&rows.len()), "{}", rows.len());
    }
}
