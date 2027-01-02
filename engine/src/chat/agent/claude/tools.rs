//! How the calls of Claude Code's tools read in a chat.

use crate::chat::event::{Always, Call, Input, Question};
use crate::chat::text::{clip, Limits, Text};
use crate::chat::tools::{any_text, capital, line_of, relative, text, Diff, Title, TITLE};
use serde_json::Value;

/// What these tools do is not there anymore when Claude Code is started again.
const LASTING: &[&str] = &["CronCreate", "EnterWorktree", "ScheduleWakeup"];

/// `first`: the first text among the input.
pub fn call(
    id: Option<String>,
    name: String,
    input: &Value,
    first: Option<&str>,
    cwd: &str,
    limits: &Limits,
) -> Call {
    Call {
        id,
        title: title(&name, input, cwd, first),
        input: asked(&name, input, limits),
        lasts: LASTING.contains(&name.as_str()),
        name,
    }
}

/// What it is asked to do.
fn asked(name: &str, input: &Value, limits: &Limits) -> Input {
    match name {
        "Task" | "Agent" => Input::Agent {
            kind: any_text(&input["subagent_type"]),
            description: any_text(&input["description"]),
        },
        "Bash" => Input::Command(Text::new(&any_text(&input["command"]), limits.command)),
        "ExitPlanMode" => Input::Plan(Text::new(&any_text(&input["plan"]), limits.message)),
        "TaskStop" => Input::Stops(any_text(&input["task_id"])),
        "Workflow" => Input::Workflow,
        "ToolSearch" => Input::Hidden,
        "Read" | "Grep" | "Glob" => Input::Looks,
        "TodoWrite" if input["todos"].is_array() => {
            let one = |todo: &Value| {
                let now = todo["status"] == "in_progress" && !text(&todo["activeForm"]).is_empty();
                let what = &todo[if now { "activeForm" } else { "content" }];
                (todo["status"].clone(), clip(&any_text(what), 200))
            };
            let todos = input["todos"].as_array().into_iter().flatten();
            Input::ToDo(todos.take(40).map(one).collect())
        }
        name => of_input(name, input, limits).map_or(Input::Nothing, Input::Diff),
    }
}

/// What `AskUserQuestion` asks.
pub fn questions(name: &str, input: &Value) -> Option<Vec<Question>> {
    let all = input["questions"]
        .as_array()
        .filter(|_| name == "AskUserQuestion")?;
    let cut = |value: &Value, most: usize| clip(&any_text(value), most);
    let one = |question: &Value| {
        let options = question["options"].as_array().into_iter().flatten().take(8);
        Question {
            text: cut(&question["question"], 500),
            head: cut(&question["header"], 40),
            many: question["multiSelect"] == true,
            options: options
                .map(|o| (cut(&o["label"], 120), cut(&o["description"], 300)))
                .collect(),
        }
    };
    Some(all.iter().take(4).map(one).collect())
}

/// `first` is for a tool that is not known here.
fn title(name: &str, input: &Value, cwd: &str, first: Option<&str>) -> Title {
    if let Some(mcp) = name.strip_prefix("mcp__") {
        let mut parts = mcp.split("__");
        let server = parts.next().unwrap_or_default();
        let tool = parts.next().unwrap_or_default().replace('_', " ");
        return Title {
            verb: if tool.is_empty() { name.into() } else { tool },
            detail: clip(line_of(server), TITLE),
        };
    }
    let is = |key: &str| any_text(&input[key]);
    let either = |a: &str, b: &str| Some(is(a)).filter(|a| !a.is_empty()).unwrap_or(is(b));
    let file = |key: &str| relative(text(&input[key]), cwd).to_string();
    // Without a detail: whatever text comes first.
    let (verb, detail) = match name {
        "Bash" => ("Bash", Some(either("description", "command"))),
        "BashOutput" => ("Bash output", None),
        "KillShell" => ("Stop shell", None),
        "Read" => ("Read", Some(file("file_path"))),
        "Write" => ("Write", Some(file("file_path"))),
        "Edit" | "MultiEdit" => ("Edit", Some(file("file_path"))),
        "NotebookEdit" => ("Edit notebook", Some(file("notebook_path"))),
        "Grep" => {
            let mut what = is("pattern");
            if !text(&input["path"]).is_empty() {
                what = format!("{what}  in {}", file("path"));
            }
            ("Search", Some(what))
        }
        "Glob" => ("Find files", Some(is("pattern"))),
        "WebFetch" => ("Fetch", Some(is("url"))),
        "WebSearch" => ("Web search", Some(is("query"))),
        "TodoWrite" => {
            let many = input["todos"].as_array().map(Vec::len);
            let many = many.map(|n| format!("{n} item{}", if n == 1 { "" } else { "s" }));
            ("Update todos", Some(many.unwrap_or_default()))
        }
        "Task" | "Agent" => {
            let parts = [is("subagent_type"), is("description")];
            let parts: Vec<String> = parts.into_iter().filter(|p| !p.is_empty()).collect();
            ("Agent", Some(parts.join(" · ")))
        }
        "Skill" if input["skill"].is_null() => ("Skill", Some(is("command"))),
        "Skill" => ("Skill", Some(is("skill"))),
        "ExitPlanMode" => ("Plan", None),
        "AskUserQuestion" => ("Question", None),
        _ => (name, None),
    };
    let detail = detail.unwrap_or_else(|| first.unwrap_or_default().into());
    Title {
        verb: verb.into(),
        detail: clip(line_of(&detail), TITLE),
    }
}

/// From what Claude Code says that it did.
pub fn of_patch(patch: &Value, limits: &Limits) -> Option<Diff> {
    let hunks = patch.as_array().filter(|hunks| !hunks.is_empty())?;
    let mut diff = Diff::default();
    for hunk in hunks {
        let n = |key: &str| any_text(&hunk[key]);
        let (old, new) = (n("oldStart"), n("newStart"));
        let (gone, come) = (n("oldLines"), n("newLines"));
        let place = format!("@@ -{old},{gone} +{new},{come} @@");
        diff.push('@', &place, limits);
        for line in hunk["lines"].as_array().into_iter().flatten() {
            let line = text(line);
            match line.chars().next() {
                Some(sign @ ('+' | '-')) => diff.push(sign, &line[1..], limits),
                Some(c) => diff.push(' ', &line[c.len_utf8()..], limits),
                None => diff.push(' ', "", limits),
            }
        }
    }
    Some(diff)
}

/// From what is asked for, before it is done.
fn of_input(name: &str, input: &Value, limits: &Limits) -> Option<Diff> {
    let mut diff = Diff::default();
    match name {
        "Edit" if input["old_string"].is_string() || input["new_string"].is_string() => {
            let (old, new) = (text(&input["old_string"]), text(&input["new_string"]));
            diff.change(old, new, limits);
        }
        "MultiEdit" => {
            for (n, edit) in input["edits"].as_array()?.iter().enumerate() {
                if n > 0 {
                    diff.push('@', "…", limits);
                }
                let (old, new) = (text(&edit["old_string"]), text(&edit["new_string"]));
                diff.change(old, new, limits);
            }
        }
        "Write" => diff.change("", input["content"].as_str()?, limits),
        _ => return None,
    }
    Some(diff)
}

/// "claude-sonnet-5-5" is "Sonnet 5.5".
pub fn pretty_model(model: &str) -> String {
    let known = |from: usize| {
        let mut parts = model[from..].splitn(4, '-').skip(1);
        let name = parts.next()?;
        let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
        let (major, minor) = (parts.next()?, parts.next()?);
        let digits = |text: &str| text.bytes().take_while(u8::is_ascii_digit).count();
        let minor = &minor[..digits(minor)];
        let good = !name.is_empty() && name.chars().all(word);
        if !good || major.is_empty() || digits(major) != major.len() || minor.is_empty() {
            return None;
        }
        Some(format!("{} {major}.{minor}", capital(name)))
    };
    let mut at = model.match_indices("claude-").map(|(at, _)| at);
    at.find_map(known).unwrap_or_else(|| model.into())
}

/// How "always allow" reads for what Claude Code suggests with a request.
fn always_label(suggested: &[Value], cwd: &str) -> Option<String> {
    if suggested.is_empty() {
        return None;
    }
    let mode = suggested.iter().find(|s| s["type"] == "setMode");
    if mode.is_some_and(|mode| mode["mode"] == "acceptEdits") {
        return Some("Yes, allow all edits this session".into());
    }
    let all = |key: &'static str| {
        let lists = suggested.iter().filter_map(move |s| s[key].as_array());
        lists.flatten().collect::<Vec<_>>()
    };
    let (rules, folders) = (all("rules"), all("directories"));
    if !rules.is_empty() {
        let rule = |rule: &&Value| {
            let (tool, what) = (any_text(&rule["toolName"]), any_text(&rule["ruleContent"]));
            if what.is_empty() {
                tool
            } else {
                format!("{tool}({what})")
            }
        };
        let rules: Vec<String> = rules.iter().map(rule).collect();
        return Some(format!("Yes, and don't ask again for {}", rules.join(", ")));
    }
    if !folders.is_empty() {
        let folder = |folder: &&Value| match relative(text(folder), cwd) {
            "" => any_text(folder),
            inside => inside.to_string(),
        };
        let folders: Vec<String> = folders.iter().map(folder).collect();
        return Some(format!("Yes, and allow access to {}", folders.join(", ")));
    }
    Some("Yes, and don't ask again".into())
}

pub fn always(suggested: &[Value], cwd: &str) -> Option<Always> {
    Some(Always {
        label: always_label(suggested, cwd)?,
        lasts: suggested.iter().any(|one| one["destination"] == "session"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chat::text::LONG;
    use serde_json::json;

    fn reads(name: &str, input: Value) -> (String, String) {
        let title = title(name, &input, "/work/shop", Some("the first"));
        (title.verb, title.detail)
    }

    #[test]
    fn a_call_reads_as_it_did() {
        let is = |name, input, verb: &str, detail: &str| {
            assert_eq!(reads(name, input), (verb.into(), detail.into()));
        };
        is("Bash", json!({"command": "ls\npwd"}), "Bash", "ls");
        is(
            "Bash",
            json!({"command": "ls", "description": "List"}),
            "Bash",
            "List",
        );
        is(
            "Read",
            json!({"file_path": "/work/shop/src/a.ts"}),
            "Read",
            "src/a.ts",
        );
        is(
            "Edit",
            json!({"file_path": "/private/work/shop/a.ts"}),
            "Edit",
            "a.ts",
        );
        is(
            "Write",
            json!({"file_path": "/work/shopping/a.ts"}),
            "Write",
            "/work/shopping/a.ts",
        );
        is(
            "Grep",
            json!({"pattern": "x", "path": "/work/shop/src"}),
            "Search",
            "x  in src",
        );
        is("TodoWrite", json!({"todos": [1]}), "Update todos", "1 item");
        is(
            "Agent",
            json!({"subagent_type": "qa", "description": "Test"}),
            "Agent",
            "qa · Test",
        );
        is("mcp__cal__list_events", json!({}), "list events", "cal");
        is("Skill", json!({"command": "review"}), "Skill", "review");
        is("Skill", json!({}), "Skill", "");
        is("Bash", json!({}), "Bash", "");
        is(
            "SendMessage",
            json!({"to": "a"}),
            "SendMessage",
            "the first",
        );
        is("Workflow", json!({"script": "a"}), "Workflow", "the first");
    }

    #[test]
    fn models_have_a_name_for_people() {
        for (model, name) in [
            ("claude-sonnet-5-5", "Sonnet 5.5"),
            ("claude-opus-4-6[1m]", "Opus 4.6"),
            ("us.anthropic.claude-haiku-4-5-20251001-v1:0", "Haiku 4.5"),
            ("claude-3-5-sonnet-20241022", "claude-3-5-sonnet-20241022"),
            ("opus", "opus"),
            ("claude-", "claude-"),
        ] {
            assert_eq!(pretty_model(model), name);
        }
    }

    #[test]
    fn a_diff_is_what_was_done_or_what_is_asked_for() {
        let shown = |diff: &Diff| diff.as_str().to_string();
        let edit = json!({"old_string": "a\nb", "new_string": "c"});
        assert_eq!(
            shown(&of_input("Edit", &edit, &LONG).unwrap()),
            "-a\n-b\n+c"
        );
        let many = json!({"edits": [edit, {"old_string": "", "new_string": "d"}]});
        let many = of_input("MultiEdit", &many, &LONG).unwrap();
        assert_eq!(shown(&many), "-a\n-b\n+c\n@…\n+d");
        assert_eq!(many.lines().nth(3), Some(("@", "…")));
        assert!(of_input("Read", &json!({}), &LONG).is_none());
        assert!(of_input("Write", &json!({"content": ""}), &LONG)
            .unwrap()
            .is_empty());
        let patch = json!([{"oldStart": 1, "oldLines": 2, "newStart": 1, "newLines": 1,
            "lines": [" a", "-b", "+c", "", "\\ No newline"]}]);
        let patch = of_patch(&patch, &LONG).unwrap();
        assert_eq!(
            shown(&patch),
            "@@@ -1,2 +1,1 @@\n a\n-b\n+c\n \n  No newline"
        );
        assert!(of_patch(&json!([]), &LONG).is_none());
    }

    #[test]
    fn a_huge_diff_is_kept_up_to_the_limit() {
        let content = vec!["x".repeat(3_000); 2_500].join("\n");
        let diff = of_input("Write", &json!({ "content": content }), &LONG).unwrap();
        assert!(diff.goes_on());
        assert_eq!(diff.lines().count(), 2_000);
        assert_eq!(diff.lines().next().unwrap().1.chars().count(), 2_001);
    }
}
