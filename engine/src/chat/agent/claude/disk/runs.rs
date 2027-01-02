//! What the agents of a conversation did. Each has a file of its own, beside the
//! one of the conversation:
//!
//! - `<conversation>/subagents/agent-<id>.jsonl`, and `.meta.json` with the call
//!   that began it;
//! - `<conversation>/subagents/workflows/<run>/`: the same of the agents of a
//!   workflow, and `journal.jsonl`: which of them have begun and ended;
//! - `<conversation>/workflows/<run>.json`, once the workflow has ended.

use super::super::said::Reader;
use super::{each_line, has, tail, CLAUDE};
use crate::chat::flow::OnDisk;
use crate::chat::model::Model;
use crate::chat::text::clip;
use crate::chat::tools::text;
use serde_json::{json, Map, Value};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

const JOURNAL: u64 = 2 << 20;
/// Of an agent of a workflow, for what it does now.
const NEWEST: u64 = 256 * 1024;
/// The same, for all that it did.
const ALL: u64 = 8 << 20;
/// Of a subagent.
const SUBAGENT: u64 = 8 << 20;
const ABOUT: u64 = 64 * 1024;
const SUMMARY: u64 = 4 << 20;
/// Steps that are shown of an agent that runs.
const STEPS: usize = 3;
const RESULT: usize = 300;

fn is_id(id: &str) -> bool {
    let good = |c: u8| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_');
    (1..=64).contains(&id.len()) && id.bytes().all(good)
}

fn is_run(id: &str) -> bool {
    id.strip_prefix("wf_").is_some_and(is_id)
}

fn small(path: &Path, most: u64) -> Option<Value> {
    let meta = std::fs::metadata(path).ok()?;
    let good = meta.is_file() && meta.len() <= most;
    serde_json::from_slice(&std::fs::read(path).ok().filter(|_| good)?).ok()
}

/// The agents that have a file in there, and what is said about each.
fn agents(folder: &Path) -> impl Iterator<Item = (String, Value)> {
    let files = std::fs::read_dir(folder).into_iter().flatten().flatten();
    files.filter_map(|file| {
        let name = file.file_name().into_string().ok()?;
        let id = name.strip_prefix("agent-")?.strip_suffix(".meta.json")?;
        Some((id.to_string(), small(&file.path(), ABOUT)?))
    })
}

/// Where all is that a subagent did. `file`: of the conversation.
pub fn subagent_file(file: &Path, call: &str) -> Option<PathBuf> {
    let folder = file.with_extension("").join("subagents");
    let (id, _) = agents(&folder).find(|(_, about)| about["toolUseId"] == call)?;
    Some(folder.join(format!("agent-{id}.jsonl")))
}

/// All that a subagent did, below its call: the only row. `None`: there is no file
/// of it.
pub fn subagent(file: &Path, cwd: &str, call: &str) -> Option<Model> {
    let (lines, _) = tail(&subagent_file(file, call)?, SUBAGENT)?;
    let mut model = bare_subagent(cwd, call)?;
    model.reads();
    each_line(&lines[..], |_, line| {
        let line = std::str::from_utf8(line).unwrap_or_default();
        if let Some(said) = Reader::new(cwd).past_inside(line, call) {
            model.read(said, line.len());
        }
        true
    });
    model.was_read();
    Some(model)
}

/// Only its call.
pub fn bare_subagent(cwd: &str, call: &str) -> Option<Model> {
    let mut model = Model::new(&CLAUDE, cwd);
    model.reads();
    let began = json!({ "type": "assistant", "message": { "content": [
        { "type": "tool_use", "id": call, "name": "Agent", "input": {} },
    ] } });
    model.read(Reader::new(cwd).past(&began.to_string())?, 0);
    model.was_read();
    Some(model)
}

/// The state of a workflow, and the newest steps of some of its agents.
pub fn run(file: &Path, id: &str, wanted: &[String]) -> Option<OnDisk> {
    let (folder, summary) = places(file, id)?;
    let mut disk = OnDisk::default();
    let (journal, _) = tail(&folder.join("journal.jsonl"), JOURNAL).unwrap_or_default();
    each_line(&journal[..], |_, line| {
        disk.journal.extend(entry(line));
        true
    });
    disk.about = agents(&folder).collect::<Map<_, _>>();
    disk.summary = small(&summary, SUMMARY).map(in_short);
    for id in wanted.iter().filter(|id| is_id(id)) {
        let (_, steps) = steps_in(&folder, id, NEWEST);
        let from = steps.len().saturating_sub(STEPS);
        disk.steps.push((id.clone(), steps[from..].to_vec()));
    }
    Some(disk)
}

/// How many steps an agent of a workflow has done, and what they were.
pub fn steps(file: &Path, run: &str, agent: &str) -> Option<(usize, Vec<String>)> {
    let (folder, _) = places(file, run)?;
    is_id(agent).then(|| steps_in(&folder, agent, ALL))
}

fn places(file: &Path, id: &str) -> Option<(PathBuf, PathBuf)> {
    let all = file.with_extension("");
    is_run(id).then(|| {
        let folder = all.join("subagents/workflows").join(id);
        (folder, all.join("workflows").join(format!("{id}.json")))
    })
}

fn clip_in(value: &mut Value) {
    if let Some(text) = value.as_str().map(|text| clip(text, RESULT)) {
        *value = text.into();
    }
}

fn entry(line: &[u8]) -> Option<Value> {
    let mut said: Value = serde_json::from_slice(line).ok()?;
    if said["type"] != "started" && said["type"] != "result" {
        return None;
    }
    match said.get_mut("result") {
        Some(result @ Value::String(_)) => clip_in(result),
        Some(Value::Object(result)) => {
            if let Some(summary) = result.get_mut("summary") {
                clip_in(summary);
            }
        }
        _ => {}
    }
    let known = ["type", "agentId", "label", "phase", "result"];
    said.as_object_mut()?
        .retain(|key, _| known.contains(&key.as_str()));
    Some(said)
}

/// Without what is never shown of it.
fn in_short(mut said: Value) -> Value {
    if let Some(of) = said.as_object_mut() {
        of.retain(|key, _| !matches!(key.as_str(), "script" | "args" | "logs" | "result"));
    }
    let agents = said["workflowProgress"].as_array_mut();
    for agent in agents
        .into_iter()
        .flatten()
        .filter_map(Value::as_object_mut)
    {
        agent.remove("promptPreview");
        if let Some(result) = agent.get_mut("resultPreview") {
            clip_in(result);
        }
    }
    said
}

fn steps_in(folder: &Path, agent: &str, most: u64) -> (usize, Vec<String>) {
    let file = folder.join(format!("agent-{agent}.jsonl"));
    let (lines, _) = tail(&file, most).unwrap_or_default();
    let (mut seen, mut steps) = (HashSet::new(), Vec::new());
    each_line(&lines[..], |_, line| {
        let said: Option<Value> = has(line, "\"tool_use\"")
            .then(|| serde_json::from_slice(line).ok())
            .flatten();
        let said = said.filter(|said| said["type"] == "assistant");
        let blocks = said
            .as_ref()
            .and_then(|s| s["message"]["content"].as_array());
        for block in blocks
            .into_iter()
            .flatten()
            .filter(|b| b["type"] == "tool_use")
        {
            // A message may be there in parts that have the earlier ones again.
            let id = text(&block["id"]);
            if id.is_empty() || seen.insert(id.to_string()) {
                steps.push(step(
                    block["name"].as_str().unwrap_or("Tool"),
                    &block["input"],
                ));
            }
        }
        true
    });
    (steps.len(), steps)
}

/// What a call does, in a few words.
fn step(name: &str, input: &Value) -> String {
    let some = |key: &str| Some(text(&input[key]).trim()).filter(|text| !text.is_empty());
    let words = some("description")
        .map(str::to_string)
        .or_else(|| match name {
            "Bash" => some("command").map(|c| c.lines().next().unwrap_or_default().into()),
            "Read" | "Write" | "Edit" | "MultiEdit" | "NotebookEdit" => some("file_path")
                .map(|path| format!("{name} {}", path.rsplit('/').next().unwrap_or(path))),
            "Grep" | "Glob" => some("pattern").map(|pattern| format!("{name} {pattern}")),
            "WebFetch" => some("url").map(|url| format!("Fetch {url}")),
            "WebSearch" => some("query").map(|query| format!("Search {query}")),
            "StructuredOutput" => Some("Report the result".into()),
            _ => None,
        });
    clip(&words.unwrap_or_else(|| name.into()), 200)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(path: &Path, lines: &[Value]) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let lines: Vec<String> = lines.iter().map(Value::to_string).collect();
        std::fs::write(path, lines.join("\n") + "\n").unwrap();
    }

    fn uses(id: &str, name: &str, input: Value) -> Value {
        json!({ "type": "assistant", "message": { "id": format!("m{id}"), "content": [
            { "type": "tool_use", "id": id, "name": name, "input": input },
        ] } })
    }

    #[test]
    fn a_workflow_is_read_from_its_files() {
        let folder = crate::home::of_a_test("chat-runs");
        let file = folder.join("c.jsonl");
        let runs = folder.join("c/subagents/workflows/wf_1");
        let long = "x".repeat(400);
        put(
            &runs.join("journal.jsonl"),
            &[
                json!({ "type": "started", "agentId": "a", "label": "look", "secret": 1 }),
                json!({ "type": "other" }),
                json!({ "type": "result", "agentId": "a", "result": { "summary": long } }),
            ],
        );
        put(
            &runs.join("agent-a.meta.json"),
            &[json!({ "agentType": "explorer" })],
        );
        put(
            &runs.join("agent-a.jsonl"),
            &[
                uses("1", "Bash", json!({ "command": "ls -l\npwd" })),
                uses("2", "Read", json!({ "file_path": "/a/b.rs" })),
                uses("2", "Read", json!({ "file_path": "/a/b.rs" })),
                uses(
                    "3",
                    "Grep",
                    json!({ "pattern": "x", "description": " Look for x " }),
                ),
                uses("4", "Odd", json!({})),
            ],
        );
        put(
            &folder.join("c/workflows/wf_1.json"),
            &[json!({ "status": "completed", "script": "secret",
                "workflowProgress": [{ "type": "workflow_agent", "promptPreview": "p", "resultPreview": long }] })],
        );
        let disk = run(&file, "wf_1", &["a".into(), "../a".into()]).unwrap();
        assert_eq!(disk.journal.len(), 2);
        assert_eq!(
            disk.journal[0],
            json!({ "type": "started", "agentId": "a", "label": "look" })
        );
        let summary = disk.journal[1]["result"]["summary"].as_str().unwrap();
        assert_eq!(summary.chars().count(), 301);
        assert_eq!(disk.about["a"]["agentType"], "explorer");
        let summary = disk.summary.unwrap();
        assert!(summary.get("script").is_none() && summary["status"] == "completed");
        assert!(summary["workflowProgress"][0]
            .get("promptPreview")
            .is_none());
        let newest = ["Read b.rs", "Look for x", "Odd"].map(String::from);
        assert_eq!(disk.steps, [("a".to_string(), newest.to_vec())]);
        let (count, all) = steps(&file, "wf_1", "a").unwrap();
        assert_eq!((count, all[0].as_str()), (4, "ls -l"));
        assert!(steps(&file, "../wf_1", "a").is_none() && steps(&file, "wf_1", "/etc").is_none());
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_subagent_has_all_its_rows() {
        let folder = crate::home::of_a_test("chat-subagent");
        let file = folder.join("c.jsonl");
        let own = folder.join("c/subagents");
        put(
            &own.join("agent-7.meta.json"),
            &[json!({ "toolUseId": "call" })],
        );
        let mut lines = vec![json!({ "type": "user", "message": { "content": "Look at it" } })];
        for n in 0..40 {
            let id = format!("t{n}");
            lines.push(uses(&id, "Bash", json!({ "command": format!("echo {n}") })));
            lines.push(json!({ "type": "user", "message": { "content": [
                { "type": "tool_result", "tool_use_id": id, "content": format!("{n}") },
            ] } }));
        }
        put(&own.join("agent-7.jsonl"), &lines);
        let model = subagent(&file, "/w", "call").unwrap();
        let tool = model.call(Some("call")).unwrap();
        assert_eq!(tool.agent.as_ref().unwrap().rows.len(), 40);
        assert!(subagent(&file, "/w", "other").is_none());
        std::fs::remove_dir_all(folder).unwrap();
    }
}
