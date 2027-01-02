//! Workflows: agents that Claude runs in the background, in phases.
//!
//! What a run is at comes with the messages of Claude Code: all its phases and
//! agents each time one of them begins or ends, and counts in between. What an
//! agent does right now, and how a run of an older conversation went, is in the
//! files that Claude Code keeps of it.

use super::event::{Step, Task};
use super::text::clip;
use super::tools::text;
use serde_json::{json, Map, Value};

/// Of an agent in a run.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Agent {
    index: f64,
    pub label: String,
    phase_index: Option<f64>,
    phase: Option<String>,
    pub id: Option<String>,
    kind: Option<String>,
    pub state: String,
    tokens: Option<f64>,
    calls: Option<f64>,
    ms: Option<f64>,
    started: Option<f64>,
    result: Option<String>,
    /// The newest of what it did, the last one last.
    steps: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
struct Phase {
    index: f64,
    title: String,
}

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Flow {
    pub task: Option<String>,
    pub run: Option<String>,
    pub name: Option<String>,
    /// `running`, `completed`, `failed`, `stopped`, `killed` or `unknown`.
    pub status: String,
    phases: Vec<Phase>,
    pub agents: Vec<Agent>,
    tokens: Option<f64>,
    calls: Option<f64>,
    pub started: Option<f64>,
    ended: Option<f64>,
    ms: Option<f64>,
}

/// What the files of Claude Code say of a run.
#[derive(Debug, Default)]
pub struct OnDisk {
    pub journal: Vec<Value>,
    pub about: Map<String, Value>,
    /// Written when the run has ended.
    pub summary: Option<Value>,
    /// The newest steps of the agents that were asked for.
    pub steps: Vec<(String, Vec<String>)>,
}

/// Shown of a run, the newest ones.
const AGENTS: usize = 40;

fn number(value: &Value) -> Option<f64> {
    value.as_f64()
}

fn word(value: &Value) -> Option<String> {
    let word = value.as_str().filter(|word| !word.is_empty());
    word.map(str::to_string)
}

/// As JavaScript writes a number.
pub fn plain(n: f64) -> Value {
    if n.fract() == 0.0 && n.abs() < 9e15 {
        json!(n as i64)
    } else {
        json!(n)
    }
}

/// How long ago that was, in steps of 5 seconds: so that what does not change
/// otherwise stays the same for a while. Clocks of clients differ, so they get
/// this and not a time.
pub fn since(started: f64, now: u64) -> u64 {
    let ago = (now as f64 - started).max(0.0) as u64;
    if started > 0.0 {
        ago / 5000 * 5000
    } else {
        0
    }
}

impl Agent {
    fn new(said: &Value, before: Option<&Agent>) -> Agent {
        let mut agent = before.cloned().unwrap_or_else(|| Agent {
            label: "Agent".into(),
            state: "start".into(),
            ..Agent::default()
        });
        let set = |to: &mut Option<f64>, key: &str| *to = number(&said[key]).or(*to);
        agent.index = number(&said["index"]).unwrap_or(agent.index);
        agent.label = word(&said["label"]).unwrap_or(agent.label);
        agent.state = word(&said["state"]).unwrap_or(agent.state);
        set(&mut agent.phase_index, "phaseIndex");
        set(&mut agent.tokens, "tokens");
        set(&mut agent.calls, "toolCalls");
        set(&mut agent.ms, "durationMs");
        set(&mut agent.started, "startedAt");
        agent.phase = word(&said["phaseTitle"]).or(agent.phase);
        agent.id = word(&said["agentId"]).or(agent.id);
        agent.kind = chosen(&said["agentType"]).or(agent.kind);
        let result = word(&said["resultPreview"]).map(|text| clip(&text, 300));
        agent.result = result.or(agent.result);
        agent
    }

    pub fn runs(&self) -> bool {
        !matches!(
            self.state.as_str(),
            "done"
                | "completed"
                | "failed"
                | "error"
                | "stopped"
                | "killed"
                | "cancelled"
                | "skipped"
        )
    }

    fn failed(&self) -> bool {
        matches!(self.state.as_str(), "failed" | "error" | "killed")
    }

    /// What it does, or how it ended.
    pub fn line(&self) -> String {
        if self.runs() {
            return self.steps.last().map_or("Starting…", String::as_str).into();
        }
        let word = match self.state.as_str() {
            _ if self.failed() => "Failed",
            "stopped" | "killed" => "Stopped",
            _ => "Done",
        };
        match self.result.as_deref().and_then(|r| r.split('\n').next()) {
            Some(result) => format!("{word}: {result}"),
            None => word.into(),
        }
    }
}

/// The type of an agent, when it is not the one that they have by themselves.
fn chosen(kind: &Value) -> Option<String> {
    word(kind).filter(|kind| kind != "workflow-subagent")
}

/// Where a phase is.
#[derive(Debug, Clone, Copy, PartialEq)]
enum At {
    Done,
    Now,
    ToDo,
    Skipped,
    Failed,
    Stopped,
}

impl At {
    fn name(self) -> &'static str {
        match self {
            At::Done => "done",
            At::Now => "now",
            At::ToDo => "todo",
            At::Skipped => "skipped",
            At::Failed => "failed",
            At::Stopped => "stopped",
        }
    }
}

impl Flow {
    pub fn new(status: &str) -> Flow {
        Flow {
            status: status.into(),
            ..Flow::default()
        }
    }

    pub fn runs(&self) -> bool {
        self.status == "running"
    }

    fn begun(&mut self, now: u64) {
        self.status = "running".into();
        self.started.get_or_insert(now as f64);
    }

    fn ended(&mut self, status: &str, now: u64) {
        self.status = status.into();
        if !self.runs() {
            self.ended.get_or_insert(now as f64);
        }
    }

    /// It went away with Claude Code.
    pub fn cut_off(&mut self, now: u64) {
        self.ended("stopped", now);
        for agent in self.agents.iter_mut().filter(|agent| agent.runs()) {
            agent.state = "stopped".into();
        }
    }

    /// News of it while it runs, or of its end: then it may have something to say.
    pub fn hears(&mut self, task: &Task, now: u64) -> Option<String> {
        let said = &task.said;
        self.task = task.id.clone().or(self.task.take());
        let name = said["workflow_name"].as_str().map(str::to_string);
        self.name = name.or(self.name.take());
        if task.step == Step::Started {
            self.begun(now);
        }
        if let Some(progress) = said["workflow_progress"].as_array() {
            self.progress(progress);
        }
        if let Some(calls) = said["workflow_agent_tool_calls"].as_array() {
            self.calls(calls);
        }
        self.used(&said["usage"]);
        match task.step {
            Step::Updated => {
                if let Some(status) = said["patch"]["status"].as_str() {
                    self.ended(status, now);
                }
            }
            Step::Over => {
                self.ended(said["status"].as_str().unwrap_or("completed"), now);
                return said["summary"].as_str().map(str::to_string);
            }
            _ => {}
        }
        None
    }

    /// All phases and agents there are so far.
    fn progress(&mut self, said: &[Value]) {
        let (mut phases, mut agents) = (Vec::new(), Vec::new());
        for one in said {
            if one["type"] == "workflow_phase" {
                let nth = phases.len() + 1;
                phases.push(Phase {
                    index: number(&one["index"]).unwrap_or(nth as f64),
                    title: word(&one["title"]).unwrap_or_else(|| format!("Phase {nth}")),
                });
            } else if one["type"] == "workflow_agent" {
                let id = word(&one["agentId"]);
                let same = |agent: &&Agent| {
                    (id.is_some() && agent.id == id) || Some(agent.index) == number(&one["index"])
                };
                agents.push(Agent::new(one, self.agents.iter().find(same)));
            }
        }
        if !phases.is_empty() {
            self.phases = phases;
        }
        if !agents.is_empty() {
            self.agents = agents;
        }
    }

    /// Counts in between: `[{index, toolCalls}]`.
    fn calls(&mut self, said: &[Value]) {
        for one in said {
            let index = number(&one["index"]);
            let agent = self.agents.iter_mut().find(|a| Some(a.index) == index);
            if let (Some(agent), Some(calls)) = (agent, number(&one["toolCalls"])) {
                agent.calls = Some(agent.calls.unwrap_or(0.0).max(calls));
            }
        }
    }

    fn used(&mut self, usage: &Value) {
        self.tokens = number(&usage["total_tokens"]).or(self.tokens);
        self.calls = number(&usage["tool_uses"]).or(self.calls);
    }

    /// `rebuild`: what the messages said is not better than the files.
    pub fn read(&mut self, disk: &OnDisk, rebuild: bool) {
        let summary = disk.summary.as_ref();
        if rebuild || self.agents.is_empty() {
            match summary.and_then(|s| s["workflowProgress"].as_array()) {
                Some(progress) => self.progress(progress),
                None if !disk.journal.is_empty() => self.read_journal(&disk.journal),
                None => {}
            }
        }
        if let Some(said) = summary {
            self.status = word(&said["status"]).unwrap_or_else(|| self.status.clone());
            self.name = self.name.take().or_else(|| word(&said["workflowName"]));
            self.tokens = number(&said["totalTokens"]).or(self.tokens);
            self.calls = number(&said["totalToolCalls"]).or(self.calls);
            self.ms = number(&said["durationMs"]).or(self.ms);
            self.started = self.started.or_else(|| number(&said["startTime"]));
        }
        for agent in &mut self.agents {
            let about = agent.id.as_ref().and_then(|id| disk.about.get(id));
            if let Some(about) = about {
                agent.kind = agent.kind.take().or_else(|| chosen(&about["agentType"]));
                let phase = || word(&about["workflowPhase"]);
                agent.phase = agent.phase.take().or_else(phase);
            }
        }
        for (id, steps) in disk.steps.iter().filter(|(_, steps)| !steps.is_empty()) {
            let agent = self.agents.iter_mut().find(|a| a.id.as_ref() == Some(id));
            if let Some(agent) = agent {
                agent.steps.clone_from(steps);
            }
        }
    }

    fn read_journal(&mut self, journal: &[Value]) {
        let mut agents: Vec<Agent> = Vec::new();
        let mut titles: Vec<String> = Vec::new();
        for line in journal {
            let id = word(&line["agentId"]);
            if line["type"] == "started" {
                let phase = word(&line["phase"]);
                let nth = phase.as_ref().map(|phase| {
                    let known = titles.iter().position(|title| title == phase);
                    known.unwrap_or_else(|| {
                        titles.push(phase.clone());
                        titles.len() - 1
                    }) + 1
                });
                agents.push(Agent {
                    index: agents.len() as f64 + 1.0,
                    label: word(&line["label"]).unwrap_or_else(|| "Agent".into()),
                    id,
                    phase,
                    phase_index: nth.map(|nth| nth as f64),
                    state: "start".into(),
                    ..Agent::default()
                });
            } else if line["type"] == "result" {
                // The last words of the agent, or `{status, summary}`.
                let result = &line["result"];
                if let Some(agent) = agents.iter_mut().rev().find(|agent| agent.id == id) {
                    let failed = matches!(text(&result["status"]), "failed" | "error");
                    agent.state = if failed { "failed" } else { "done" }.into();
                    let said = word(result).or_else(|| word(&result["summary"]));
                    agent.result = said.map(|text| clip(&text, 300)).or(agent.result.take());
                }
            }
        }
        self.agents = agents;
        if self.phases.is_empty() {
            let titles = titles.into_iter().enumerate();
            self.phases = titles
                .map(|(n, title)| Phase {
                    index: n as f64 + 1.0,
                    title,
                })
                .collect();
        }
    }

    /// Each phase with where it is, and which one it is at.
    fn at(&self) -> (Vec<At>, Option<usize>) {
        let at = |phase: &Phase| {
            let mine: Vec<&Agent> = (self.agents.iter())
                .filter(|agent| match agent.phase_index {
                    Some(index) => index == phase.index,
                    None => agent.phase.as_deref() == Some(&phase.title),
                })
                .collect();
            let some = |what: fn(&Agent) -> bool| mine.iter().any(|agent| what(agent));
            if some(Agent::runs) {
                if self.runs() {
                    At::Now
                } else {
                    At::Failed
                }
            } else if mine.is_empty() {
                if self.runs() {
                    At::ToDo
                } else {
                    At::Skipped
                }
            } else if some(Agent::failed) {
                At::Failed
            } else if some(|agent| agent.state == "stopped") {
                At::Stopped
            } else {
                At::Done
            }
        };
        let phases: Vec<At> = self.phases.iter().map(at).collect();
        let now = phases.iter().position(|at| *at == At::Now).or_else(|| {
            let over = |at: &At| matches!(at, At::Done | At::Failed);
            phases.iter().rposition(over)
        });
        (phases, now)
    }

    /// Its card in a chat.
    pub fn shape(&self, now: u64) -> Value {
        let (at, current) = self.at();
        let next = current.filter(|_| self.runs()).and_then(|current| {
            let rest = at.iter().enumerate().skip(current + 1);
            let next = rest.into_iter().find(|(_, at)| **at == At::ToDo);
            next.map(|(n, _)| clip(&self.phases[n].title, 80))
        });
        let phases: Vec<Value> = (self.phases.iter().zip(&at))
            .map(|(phase, at)| json!([clip(&phase.title, 80), at.name()]))
            .collect();
        let more = self.agents.len().saturating_sub(AGENTS);
        let agent = |agent: &Agent| {
            let state = match agent.state.as_str() {
                _ if agent.runs() && self.runs() => "run",
                _ if agent.runs() => "stop",
                _ if agent.failed() => "err",
                "stopped" => "stop",
                _ => "ok",
            };
            let steps = &agent.steps[agent.steps.len().saturating_sub(3)..];
            json!({
                "aid": agent.id.as_deref().unwrap_or_default(),
                "l": clip(&agent.label, 120),
                "ty": clip(agent.kind.as_deref().unwrap_or_default(), 60),
                "s": state,
                "ln": clip(&agent.line(), 300),
                "st": steps.iter().map(|step| clip(step, 200)).collect::<Vec<_>>(),
                "tc": plain(agent.calls.unwrap_or(0.0)),
                "tk": plain(agent.tokens.unwrap_or(0.0)),
                "ms": plain(agent.ms.filter(|_| !agent.runs()).unwrap_or(0.0)),
                "el": agent.started.filter(|_| agent.runs()).map_or(0, |at| since(at, now)),
            })
        };
        let took = || Some(self.ended? - self.started?);
        json!({
            "st": self.status,
            "nm": clip(self.name.as_deref().unwrap_or_default(), 120),
            "tid": self.task.as_deref().unwrap_or_default(),
            "ph": phases,
            "cur": current.map_or(-1, |n| n as i64),
            "nx": next.unwrap_or_default(),
            "more": more,
            "ag": self.agents[more..].iter().map(agent).collect::<Vec<_>>(),
            "tk": plain(self.tokens.unwrap_or(0.0)),
            "tu": plain(self.calls.unwrap_or(0.0)),
            "ms": plain(self.ms.or_else(took).unwrap_or(0.0)),
            "el": self.started.filter(|_| self.runs()).map_or(0, |at| since(at, now)),
        })
    }

    /// For the bar above the message box: its name, and what its agents do.
    pub fn in_short(&self, id: &str) -> Value {
        let at_work = self.agents.iter().filter(|agent| agent.runs());
        let at_work: Vec<Value> = at_work
            .map(|agent| json!([clip(&agent.label, 120), clip(&agent.line(), 200)]))
            .collect();
        let name = self.name.as_deref().unwrap_or("Workflow");
        json!({ "id": id, "nm": clip(name, 120), "ag": at_work })
    }

    /// For the list of sessions: phase `cur` of `of`. `t0` is when it began.
    pub fn for_row(&self) -> Value {
        let (at, current) = self.at();
        let name = self.name.as_deref().filter(|name| !name.is_empty());
        let mut row = json!({
            "nm": clip(name.unwrap_or("Workflow"), 120),
            "cur": current.map_or(0, |n| n + 1),
            "of": at.len(),
        });
        if let Some(started) = self.started.filter(|at| *at > 0.0) {
            row["t0"] = plain(started);
        }
        row
    }

    pub fn bytes(&self) -> usize {
        let texts = |agent: &Agent| {
            let steps: usize = agent.steps.iter().map(String::len).sum();
            steps + agent.label.len() + agent.result.as_ref().map_or(0, String::len)
        };
        std::mem::size_of::<Flow>()
            + self.agents.len() * std::mem::size_of::<Agent>()
            + self.agents.iter().map(texts).sum::<usize>()
    }
}

/// Something in the background has ended, as one line.
#[derive(Debug, PartialEq)]
pub struct Over {
    pub what: &'static str,
    pub name: String,
    pub ok: bool,
    pub how: String,
}

/// `said`: how Claude Code puts it.
pub fn over(said: &str, status: Option<&str>) -> Over {
    let said = said.trim();
    let line = |what, name: &str, ok, how: &str| Over {
        what,
        name: name.into(),
        ok,
        how: how.into(),
    };
    let code = |code: &str| code.bytes().all(|b| b.is_ascii_digit()) && !code.is_empty();
    if let Some(rest) = said.strip_prefix("Background command \"") {
        if let Some(name) = rest.strip_suffix("\" completed").filter(|n| !n.is_empty()) {
            return line("Command", name, true, "finished");
        }
        let ended = |how: &str, end: &str| {
            let (name, n) = rest.strip_suffix(end)?.rsplit_once(how)?;
            (code(n) && !name.is_empty()).then(|| (name.to_string(), n.to_string()))
        };
        if let Some((name, n)) = ended("\" completed (exit code ", ")") {
            let ok = n == "0";
            let how = if ok {
                "finished".into()
            } else {
                format!("Exit code {n}")
            };
            return line("Command", &name, ok, &how);
        }
        if let Some((name, n)) = ended("\" failed with exit code ", "") {
            return line("Command", &name, false, &format!("Exit code {n}"));
        }
    }
    // The name, and the word after it.
    let named = |begin: &str, words: &[&'static str]| {
        let rest = said.strip_prefix(begin)?;
        rest.rmatch_indices("\" ").find_map(|(at, _)| {
            let word = words
                .iter()
                .find(|word| rest[at + 2..].starts_with(**word))?;
            (at > 0).then(|| (rest[..at].to_string(), *word))
        })
    };
    let words = [
        "completed",
        "failed",
        "was stopped",
        "stopped",
        "was killed",
    ];
    if let Some((name, word)) = named("Dynamic workflow \"", &words) {
        let how = word.trim_start_matches("was ");
        return line("Workflow", &name, word == "completed", how);
    }
    let words = ["finished", "completed", "failed", "was stopped", "stopped"];
    if let Some((name, word)) = named("Agent \"", &words) {
        let ok = matches!(word, "finished" | "completed");
        let how = if ok {
            "finished"
        } else {
            word.trim_start_matches("was ")
        };
        return line("Agent", &name, ok, how);
    }
    let ok = status.is_none_or(|status| status.is_empty() || status == "completed");
    line(
        "Task",
        said,
        ok,
        if ok { "" } else { status.unwrap_or_default() },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_ended_is_one_line() {
        let is = |said: &str, what: &str, name: &str, ok: bool, how: &str| {
            let over = over(said, Some("failed"));
            let got = (over.what, over.name.as_str(), over.ok, over.how.as_str());
            assert_eq!(got, (what, name, ok, how));
        };
        is(
            r#"Background command "go test" completed"#,
            "Command",
            "go test",
            true,
            "finished",
        );
        is(
            r#"Background command "echo "a" completed" completed (exit code 0)"#,
            "Command",
            r#"echo "a" completed"#,
            true,
            "finished",
        );
        is(
            r#"Background command "x" completed (exit code 2)"#,
            "Command",
            "x",
            false,
            "Exit code 2",
        );
        is(
            r#"Background command "x" failed with exit code 1"#,
            "Command",
            "x",
            false,
            "Exit code 1",
        );
        is(
            r#"Dynamic workflow "review" was killed"#,
            "Workflow",
            "review",
            false,
            "killed",
        );
        is(
            r#"Dynamic workflow "a "b" c" completed in 3 s"#,
            "Workflow",
            r#"a "b" c"#,
            true,
            "completed",
        );
        is(
            r#"Agent "Look" finished"#,
            "Agent",
            "Look",
            true,
            "finished",
        );
        is(
            r#"Agent "Look" was stopped"#,
            "Agent",
            "Look",
            false,
            "stopped",
        );
        is("Something else", "Task", "Something else", false, "failed");
        assert_eq!(over("Something else", None).how, "");
    }

    #[test]
    fn a_run_goes_from_phase_to_phase() {
        let mut flow = Flow::new("running");
        let phases = |a: &str, b: &str| {
            [
                json!({"type": "workflow_phase", "index": 1, "title": "Find"}),
                json!({"type": "workflow_phase", "index": 2, "title": "Check"}),
                json!({"type": "workflow_agent", "index": 1, "label": "one", "phaseIndex": 1, "state": a}),
                json!({"type": "workflow_agent", "index": 2, "label": "two", "phaseTitle": "Check", "state": b}),
            ]
        };
        flow.progress(&phases("progress", "")[..3]);
        assert_eq!(
            flow.shape(0)["ph"],
            json!([["Find", "now"], ["Check", "todo"]])
        );
        assert_eq!(
            (&flow.shape(0)["cur"], &flow.shape(0)["nx"]),
            (&json!(0), &json!("Check"))
        );
        flow.progress(&phases("done", "start"));
        assert_eq!(flow.for_row(), json!({"nm": "Workflow", "cur": 2, "of": 2}));
        flow.calls(&[
            json!({"index": 2, "toolCalls": 4}),
            json!({"index": 9, "toolCalls": 4}),
        ]);
        flow.calls(&[json!({"index": 2, "toolCalls": 3})]);
        assert_eq!(flow.shape(0)["ag"][1]["tc"], 4, "a count never goes back");
        flow.cut_off(9);
        assert_eq!(
            flow.shape(0)["ph"],
            json!([["Find", "done"], ["Check", "stopped"]])
        );
        assert_eq!(flow.shape(0)["ag"][1]["ln"], "Stopped");
    }

    #[test]
    fn a_run_is_read_back_from_its_files() {
        let mut flow = Flow::new("unknown");
        let mut disk = OnDisk {
            journal: vec![
                json!({"type": "started", "agentId": "a", "label": "one", "phase": "Find"}),
                json!({"type": "started", "agentId": "b", "phase": "Check"}),
                json!({"type": "result", "agentId": "a", "result": "It works\nwell"}),
                json!({"type": "result", "agentId": "b", "result": {"status": "failed", "summary": "No"}}),
            ],
            ..OnDisk::default()
        };
        disk.about.insert("a".into(), json!({"agentType": "qa"}));
        disk.steps.push(("b".into(), vec!["Read a.ts".into()]));
        flow.read(&disk, true);
        let shape = flow.shape(0);
        assert_eq!(shape["ph"], json!([["Find", "done"], ["Check", "failed"]]));
        assert_eq!(
            (&shape["ag"][0]["ln"], &shape["ag"][0]["ty"]),
            (&json!("Done: It works"), &json!("qa"))
        );
        assert_eq!(
            (&shape["ag"][1]["ln"], &shape["ag"][1]["st"]),
            (&json!("Failed: No"), &json!(["Read a.ts"]))
        );
        disk.summary = Some(
            json!({"status": "completed", "workflowName": "review", "durationMs": 12, "startTime": 5}),
        );
        flow.read(&disk, false);
        assert_eq!(
            (flow.status.as_str(), flow.name.as_deref()),
            ("completed", Some("review"))
        );
        assert_eq!(flow.shape(0)["ms"], 12);
    }
}
