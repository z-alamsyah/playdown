//! A chat as the clients of protocol 12 know it (CONTRACT.md, K4.4). They depend
//! on every field: nothing here may change without a new protocol.

use super::event::{Ask, Input, Kind, Level, Question};
use super::flow::Flow;
use super::model::{Behind, Model, Person, Row, Running, Tool, Turn, What};
use super::talk::Talk;
use super::text::{clip, Limits};
use super::tools::Diff;
use serde_json::{json, Map, Value};

/// Of a subagent, the newest ones.
const ROWS_INSIDE: usize = 30;
/// Of the list that opens with "/".
const COMMANDS: usize = 200;
/// The newest rows of a turn that are looked through for a call that runs.
const LOOKED_THROUGH: usize = 50;
/// Of a message that waits, in the list of sessions.
const QUEUED: usize = 2_000;

/// Rows as they are shown: some never are.
pub fn shown<'a>(model: &'a Model, rows: &'a [Row]) -> impl DoubleEndedIterator<Item = &'a Row> {
    rows.iter().filter(|row| match row.what {
        What::Tool => (model.tools.get(&row.id)).is_some_and(|tool| tool.input != Input::Hidden),
        _ => true,
    })
}

/// Whether it looks different a while later without any news.
pub fn has_clock(model: &Model, rows: &[Row]) -> bool {
    rows.iter().any(|row| {
        let tool = model.tools.get(&row.id);
        tool.and_then(|tool| tool.flow.as_ref())
            .is_some_and(|flow| flow.runs())
    })
}

/// A turn without its rows. `false`: it shows none.
pub fn head(model: &Model, turn: &Turn, limits: &Limits) -> (Map<String, Value>, bool) {
    let mut out = Map::new();
    out.insert("d".into(), turn.done.into());
    out.insert("k".into(), key(turn.key).into());
    if let Some(at) = turn.at {
        out.insert("ts".into(), at.into());
    }
    if let Some(until) = turn.until {
        out.insert("te".into(), until.into());
    }
    if let Some(person) = &turn.person {
        said_by(person, limits, &mut out);
    }
    if let Some(line) = own_answer(model, turn) {
        out.insert("div".into(), line.into());
        return (out, false);
    }
    let outcome = turn.outcome.as_ref().filter(|_| turn.done);
    let some = |n: &serde_json::Number| n.as_f64() != Some(0.0);
    if let Some(ms) = outcome.and_then(|o| o.ms.clone()).filter(some) {
        out.insert("ms".into(), ms.into());
        if let Some(cost) = outcome.and_then(|o| o.cost.clone()).filter(some) {
            out.insert("cost".into(), cost.into());
        }
    }
    (out, true)
}

pub fn key(key: u32) -> String {
    format!("k{key}")
}

fn said_by(person: &Person, limits: &Limits, out: &mut Map<String, Value>) {
    out.insert("u".into(), person.text.cut(limits.message).into());
    if !person.files.is_empty() {
        out.insert("fl".into(), json!(person.files));
    }
    if person.images > 0 {
        out.insert("i".into(), person.images.into());
    }
    if !person.pictures.is_empty() {
        let small = person.pictures.iter().map(|p| p.small.as_deref());
        let small: Vec<&str> = small.map(Option::unwrap_or_default).collect();
        out.insert("ims".into(), json!(small));
    }
    if let Some(command) = &person.command {
        out.insert("c".into(), command.as_str().into());
    }
    if let Some(cid) = &person.cid {
        out.insert("cid".into(), cid.as_str().into());
    }
}

/// What the agent answers by itself to a command, without its model: one line
/// between two turns.
fn own_answer(model: &Model, turn: &Turn) -> Option<String> {
    turn.person.as_ref()?.command.as_ref()?;
    let took = turn.outcome.as_ref().and_then(|o| o.ms.as_ref()?.as_f64());
    if !turn.done || took.unwrap_or(0.0) >= 1000.0 {
        return None;
    }
    let of = |row: &Row| match &row.what {
        What::Text { text, .. } | What::Note(text, _) => Some(text.as_str().replace('`', "")),
        _ => None,
    };
    let said: Vec<String> = turn.rows.iter().map(of).collect::<Option<_>>()?;
    Some((model.who.in_short)(said.first()?.trim()))
}

pub fn row(model: &Model, row: &Row, limits: &Limits, now: u64, depth: usize) -> Value {
    match &row.what {
        What::Text { text, .. } => json!({ "t": "text", "x": text.cut(limits.answer) }),
        What::Thinking { on, ms, .. } => {
            let ms = ms.clone().map_or(json!(0), Value::from);
            json!({ "t": "think", "on": on, "ms": ms })
        }
        What::Note(text, level) => {
            let level = match level {
                Level::Info => "info",
                Level::Warn => "warn",
                Level::Error => "error",
            };
            json!({ "t": "note", "l": level, "x": text.cut(2_000) })
        }
        What::Compact => json!({ "t": "compact" }),
        What::Over(over) => {
            json!({ "t": "tl", "w": over.what, "n": clip(&over.name, 300), "ok": over.ok, "e": over.how })
        }
        What::Tool => match model.tools.get(&row.id) {
            Some(tool) => self::tool(model, tool, limits, now, depth),
            None => json!({ "t": "note", "l": "info", "x": "" }),
        },
    }
}

/// How an agent in the background is.
#[derive(Clone, Copy, PartialEq)]
enum Phase {
    Runs,
    Done,
    Failed,
    Stopped,
    /// It was never heard of again.
    Unknown,
}

fn phase(behind: Option<&Behind>, live: bool) -> Phase {
    let status = behind.map_or(String::new(), |b| b.status.to_ascii_lowercase());
    let is = |words: &[&str]| words.iter().any(|word| status.starts_with(word));
    if is(&["completed", "done", "success"]) {
        Phase::Done
    } else if is(&["failed", "error"]) {
        Phase::Failed
    } else if is(&["stopped", "killed", "cancel"]) {
        Phase::Stopped
    } else if live {
        Phase::Runs
    } else {
        Phase::Unknown
    }
}

/// More may come of it.
pub fn runs(tool: &Tool) -> bool {
    match tool.agent.as_deref() {
        Some(agent) if agent.background => phase(tool.behind.as_ref(), agent.live) == Phase::Runs,
        _ => !tool.done,
    }
}

fn tool(model: &Model, tool: &Tool, limits: &Limits, now: u64, depth: usize) -> Value {
    let mut out = Map::new();
    let mut set = |key: &str, value: Value| drop(out.insert(key.into(), value));
    set("t", "tool".into());
    set("n", tool.name.as_str().into());
    set("v", tool.title.verb.as_str().into());
    set("d", tool.title.detail.as_str().into());
    let mut state = match tool {
        Tool { done: false, .. } => "run",
        Tool { error: true, .. } => "err",
        _ => "ok",
    };
    let agent = tool.agent.as_deref();
    if tool.behind.is_some() || agent.is_some() {
        set("id", tool.id.as_str().into());
    }
    if let Some(agent) = agent.filter(|agent| agent.background) {
        let (is, words) = match phase(tool.behind.as_ref(), agent.live) {
            Phase::Runs => ("run", "running"),
            Phase::Done => ("ok", "done"),
            Phase::Failed => ("err", "failed"),
            Phase::Stopped => ("off", "stopped"),
            Phase::Unknown => ("off", "no result"),
        };
        state = is;
        set("bg", words.into());
    } else if let Some(behind) = &tool.behind {
        set("bg", behind.status.as_str().into());
    }
    let found = tool.found.as_ref().filter(|found| !found.is_empty());
    if let Some(flow) = tool
        .flow
        .as_deref()
        .filter(|_| tool.input == Input::Workflow)
    {
        set("id", tool.id.as_str().into());
        set("wf", flow.shape(now));
        if flow.runs() {
            state = "run";
        }
    } else if let Some(agent) = agent {
        let ms = tool.behind.as_ref().and_then(|behind| behind.ms.clone());
        if state == "run" {
            set("now", clip(&step(model, tool), 200).into());
        } else if let Some(ms) = ms.filter(|ms| ms.as_f64() != Some(0.0)) {
            set("ms", ms.into());
        }
        let report = tool
            .behind
            .as_ref()
            .and_then(|behind| behind.result.as_ref());
        if let Some(report) = report.or(tool.found.as_ref()).filter(|r| !r.is_empty()) {
            set("res", report.cut(limits.report).into());
        }
        if depth < 2 {
            let kids: Vec<&Row> = shown(model, &agent.rows).rev().take(ROWS_INSIDE).collect();
            let kids = kids.into_iter().rev();
            let kids: Vec<Value> = kids
                .map(|kid| row(model, kid, limits, now, depth + 1))
                .collect();
            if !kids.is_empty() {
                set("kids", kids.into());
            }
        }
    } else {
        match &tool.input {
            Input::Command(command) => {
                set("cmd", command.cut(limits.command).into());
                if let Some(found) = found {
                    set("out", found.cut(limits.output).into());
                }
            }
            Input::ToDo(todos) => {
                let todos = todos.iter().map(|(status, what)| json!([status, what]));
                set("todos", todos.collect());
            }
            Input::Plan(plan) => set("plan", plan.cut(limits.message).into()),
            Input::Diff(diff) if !diff.is_empty() => set("diff", self::diff(diff, limits)),
            _ => {
                if let Some(found) = found {
                    set("out", found.cut(limits.result).into());
                }
            }
        }
    }
    set("s", state.into());
    out.into()
}

fn diff(diff: &Diff, limits: &Limits) -> Value {
    let lines = diff.lines().take(limits.diff_lines);
    lines
        .map(|(sign, line)| json!([sign, clip(line, limits.diff_line)]))
        .collect()
}

/// What an agent does: its newest call.
pub fn step(model: &Model, tool: &Tool) -> String {
    let rows = tool
        .agent
        .iter()
        .flat_map(|agent| shown(model, &agent.rows).rev());
    let mut calls = rows.filter_map(|row| model.tools.get(&row.id));
    match calls.next().map(|call| &call.title) {
        Some(title) if title.detail.is_empty() => title.verb.clone(),
        Some(title) => format!("{}: {}", title.verb, title.detail),
        None => "Starting…".into(),
    }
}

/// So many of them, with a text and what an option means no longer than that.
fn questions(all: &[Question], many: usize, longest: (usize, usize)) -> Value {
    let one = |question: &Question| {
        let options = question.options.iter();
        let options = options.map(|(l, d)| json!({ "l": l, "d": clip(d, longest.1) }));
        json!({
            "q": clip(&question.text, longest.0),
            "h": question.head,
            "m": question.many,
            "o": options.collect::<Vec<_>>(),
        })
    };
    all.iter().take(many).map(one).collect()
}

/// Something that waits for an answer of the person.
pub fn ask(ask: &Ask, limits: &Limits) -> Value {
    let call = &ask.call;
    let mut out = json!({ "r": ask.id, "n": call.name });
    if let Some(all) = &ask.questions {
        out["q"] = questions(all, 4, (500, 300));
        return out;
    }
    if let Input::Plan(plan) = &call.input {
        out["plan"] = plan.cut(limits.message).into();
        return out;
    }
    out["v"] = call.title.verb.as_str().into();
    out["d"] = call.title.detail.as_str().into();
    match &call.input {
        Input::Command(command) => out["cmd"] = command.cut(limits.command).into(),
        Input::Diff(diff) if !diff.is_empty() => out["diff"] = self::diff(diff, limits),
        _ => {}
    }
    if let Some(always) = &ask.always {
        out["always"] = always.label.as_str().into();
    }
    out
}

/// The same for the list of sessions, which everyone gets with each change.
pub fn ask_in_short(ask: &Ask) -> Value {
    let call = &ask.call;
    let mut out = json!({ "r": ask.id, "n": call.name });
    if let Some(all) = &ask.questions {
        out["q"] = questions(all, 1, (300, 160));
    } else if let Input::Plan(_) = call.input {
        out["plan"] = true.into();
    } else {
        out["v"] = call.title.verb.as_str().into();
        out["d"] = clip(&call.title.detail, 200).into();
        if let Input::Command(command) = &call.input {
            out["cmd"] = command.cut(300).into();
        }
    }
    out
}

/// The name of a model for people.
fn named(chat: &Model, model: &str) -> String {
    (chat.who.model_name)(model, &chat.offered)
}

pub fn meta(talk: &Talk, now: u64) -> Value {
    let chat = &talk.chat;
    let model = chat.model.as_deref();
    let runs = |one: &Running| {
        let tool = chat.call(one.tool.as_deref());
        let agent = tool.filter(|_| one.kind == Kind::Agent);
        let kind = agent
            .and_then(|tool| tool.agent.as_deref())
            .map(|agent| &agent.kind);
        json!({
            "id": one.tool.as_deref().unwrap_or_default(),
            "k": if one.kind == Kind::Agent { "agent" } else { "cmd" },
            "nm": clip(&one.name, 120),
            "ty": kind.map(|kind| clip(kind, 60)).unwrap_or_default(),
            "ln": agent.map(|tool| clip(&step(chat, tool), 200)).unwrap_or_default(),
            "el": super::flow::since(one.since as f64, now),
        })
    };
    let behind = chat.running.iter().filter(|one| one.kind != Kind::Workflow);
    let flows = chat.flows().filter(|(_, flow)| flow.runs());
    let models = chat.offered.iter();
    let models = models
        .map(|one| json!({ "v": one.value, "t": one.name, "s": one.about, "e": one.earlier }));
    let modes = chat.modes.iter();
    let modes = modes.map(|one| json!([one.value, one.name, one.about, one.dangerous]));
    let mut meta = json!({
        "st": talk.status().name(),
        "busy": chat.busy,
        "starting": talk.is_starting(),
        "mode": chat.mode,
        "model": talk.want_model.as_deref().or(model).unwrap_or_default(),
        "modelName": model.map_or("Default model".into(), |model| named(chat, model)),
        "effort": chat.effort,
        "ultra": chat.ultracode,
        "tok": chat.context,
        "cost": chat.cost.clone().map_or(json!(0), Value::from),
        "cwd": chat.cwd(),
        "err": talk.error,
        "fork": chat.who.forks,
        "t0": talk.opened,
        "models": models.collect::<Vec<_>>(),
        "levels": chat.levels,
        "modes": modes.collect::<Vec<_>>(),
        "ultraOk": chat.has_ultracode,
        "bg": behind.map(runs).collect::<Vec<_>>(),
        "wfs": flows.map(|(tool, flow)| flow.in_short(&tool.id)).collect::<Vec<_>>(),
    });
    if let Some(session) = talk.session() {
        meta["sid"] = session.into();
    }
    if let Some(window) = chat.context_window() {
        meta["ctx"] = window.into();
    }
    if chat.used != (0, 0) {
        meta["in"] = chat.used.0.into();
        meta["out"] = chat.used.1.into();
    }
    meta
}

/// For the list that opens with "/".
pub fn commands(chat: &Model) -> Value {
    let first = chat.commands.iter().take(COMMANDS);
    first
        .map(|c| {
            json!([
                clip(&c.name, 80),
                clip(if c.hint.is_empty() { &c.about } else { &c.hint }, 100)
            ])
        })
        .collect()
}

/// What can be said of a chat in a list besides its row (`session_info`).
pub fn info(talk: &Talk) -> Value {
    let chat = &talk.chat;
    let mut info = json!({});
    if !chat.who.is_first() {
        info["agent"] = chat.who.said();
    }
    let turn = chat.turns.back().filter(|turn| !turn.done && chat.busy);
    let rows = turn.iter().flat_map(|turn| shown(chat, &turn.rows).rev());
    let mut calls = rows
        .take(LOOKED_THROUGH)
        .filter_map(|row| chat.tools.get(&row.id));
    if let Some(call) = calls.find(|call| !call.done) {
        info["now"] = json!({
            "n": call.name, "v": call.title.verb, "d": clip(&call.title.detail, 200),
        });
    }
    if let Some(model) = chat.model.as_ref().or(talk.want_model.as_ref()) {
        info["model"] = named(chat, model).into();
    }
    if let Some(left) = context_left(Some(chat.context), chat.context_window()) {
        info["context_left"] = left;
    }
    if talk.failed {
        info["failed"] = true.into();
    }
    if let Some(queued) = talk.queued() {
        let message = &queued.message;
        info["queued"] = json!({ "text": clip(&message.text, QUEUED) });
        if let Some(cid) = &message.cid {
            info["queued"]["cid"] = json!(cid);
        }
        if queued.held {
            info["queued"]["held"] = true.into();
        }
    }
    info
}

/// From 1 (nothing is used) to 0.
pub fn context_left(used: Option<u64>, size: Option<u64>) -> Option<Value> {
    let size = size.filter(|size| *size > 0)?;
    let left = 1.0 - used? as f64 / size as f64;
    Some(json!((left.clamp(0.0, 1.0) * 1000.0).round() / 1000.0))
}

/// The conversation of a chat in `session_detail`.
pub fn about(talk: &Talk) -> Option<Value> {
    let chat = &talk.chat;
    let mut about = json!({ "session_id": talk.session()? });
    if !chat.mode.is_empty() {
        about["mode"] = chat.mode.as_str().into();
    }
    let (input, output) = chat.used;
    let some = |count: u64| (count > 0).then(|| json!(count));
    let known = [
        (
            "model",
            chat.model.as_deref().map(|model| named(chat, model).into()),
        ),
        ("context_used", some(chat.context)),
        ("context_size", chat.context_window().and_then(some)),
        ("input", some(input)),
        ("output", some(output)),
        ("cost_usd", chat.cost.clone().map(Value::Number)),
    ];
    for (key, value) in known {
        if let Some(value) = value {
            about[key] = value;
        }
    }
    Some(about)
}

/// How long the workflow in a row runs already, instead of when it began.
pub fn with_clock(mut flow: Value, now: u64) -> Value {
    if let Some(began) = flow["t0"].take().as_f64() {
        flow["el"] = super::flow::since(began, now).into();
    }
    if let Some(flow) = flow.as_object_mut() {
        flow.remove("t0");
    }
    flow
}

/// The workflow that runs, for the list of sessions: the newest one.
pub fn flow_in_short(chat: &Model) -> Option<Value> {
    let mut flows = chat.flows().rev().map(|(_, flow)| flow);
    flows.find(|flow| flow.runs()).map(Flow::for_row)
}
