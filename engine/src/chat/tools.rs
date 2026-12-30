//! How the calls of tools read in a chat: a title, and what an edit changed.

use super::text::{clip, Limits};
use serde_json::Value;

/// The longest title that any client gets.
const TITLE: usize = 300;

/// `text || ""` of JavaScript.
pub fn text(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}

/// As JavaScript makes a text of anything. Lists and objects never get here in
/// what Claude Code says, so those are as JSON.
pub fn any_text(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

/// The path from the folder of the session on, when it is in there.
pub fn relative<'a>(path: &'a str, cwd: &str) -> &'a str {
    let cwd = cwd.strip_suffix('/').unwrap_or(cwd);
    let inside = |path: &'a str| path.strip_prefix(cwd)?.strip_prefix('/');
    // macOS says /private/tmp for /tmp.
    inside(path)
        .or_else(|| inside(path.strip_prefix("/private")?))
        .unwrap_or(path)
}

pub fn is_agent(name: &str) -> bool {
    matches!(name, "Task" | "Agent")
}

/// Not work, only what is needed for it: never shown.
pub fn is_hidden(name: &str) -> bool {
    name == "ToolSearch"
}

#[derive(Debug, Default, Clone, PartialEq)]
pub struct Title {
    pub verb: String,
    pub detail: String,
}

/// `first`: the first text among the input, for a tool that is not known here.
pub fn title(name: &str, input: &Value, cwd: &str, first: Option<&str>) -> Title {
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

fn line_of(text: &str) -> &str {
    text.split('\n').next().unwrap_or_default()
}

/// What an edit changed, as one text: a line begins with `+`, `-`, a space, or
/// `@` for the place of what follows.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Diff {
    text: String,
    lines: usize,
    /// Of the whole, or of a line.
    more: bool,
}

impl Diff {
    fn push(&mut self, sign: char, line: &str, limits: &Limits) {
        if self.lines == limits.diff_lines {
            self.more = true;
            return;
        }
        if self.lines > 0 {
            self.text.push('\n');
        }
        let kept = super::text::head(line, limits.diff_line);
        self.text.push(sign);
        self.text.push_str(kept);
        if kept.len() < line.len() {
            self.text.push('…');
            self.more = true;
        }
        self.lines += 1;
    }

    fn change(&mut self, old: &str, new: &str, limits: &Limits) {
        for (sign, text) in [('-', old), ('+', new)] {
            if !text.is_empty() {
                text.split('\n')
                    .for_each(|line| self.push(sign, line, limits));
            }
        }
    }

    /// Each line with its sign.
    pub fn lines(&self) -> impl Iterator<Item = (&str, &str)> {
        let lines = (self.lines > 0).then(|| self.text.split('\n'));
        lines.into_iter().flatten().map(|line| line.split_at(1))
    }

    pub fn as_str(&self) -> &str {
        &self.text
    }

    pub fn is_empty(&self) -> bool {
        self.lines == 0
    }

    pub fn goes_on(&self) -> bool {
        self.more
    }

    pub fn bytes(&self) -> usize {
        self.text.capacity()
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
    pub fn of_input(name: &str, input: &Value, limits: &Limits) -> Option<Diff> {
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

pub fn capital(word: &str) -> String {
    let mut letters = word.chars();
    let first = letters.next().map(|c| c.to_uppercase().to_string());
    first.unwrap_or_default() + letters.as_str()
}

/// The files that a message names in its last line ("Attached file: /a/b.pdf"),
/// and the message without it. Those are paths of this computer.
pub fn split_attached(message: &str) -> (&str, Vec<&str>) {
    let last = message.rfind('\n').map_or(0, |at| at + 1);
    let line = &message[last..];
    let found = line.match_indices("Attached file").find_map(|(at, word)| {
        let rest = &line[at + word.len()..];
        let rest = rest.strip_prefix('s').unwrap_or(rest).strip_prefix(": ")?;
        let good = rest.chars().next().is_some_and(|c| !c.is_whitespace());
        good.then_some((at, rest))
    });
    let Some((at, paths)) = found else {
        return (message, Vec::new());
    };
    let mut paths: Vec<&str> = paths.split(", ").collect();
    let whole = |path: &&str| {
        let drive = path.as_bytes();
        path.starts_with('/')
            || matches!(drive, [d, b':', b'/' | b'\\', ..] if d.is_ascii_alphabetic())
    };
    // From a phone, before 2.0: they are in a folder of that name.
    if !paths.iter().all(whole) {
        paths.retain(|path| path.contains("/playdown-uploads/"));
    }
    if paths.is_empty() {
        return (message, paths);
    }
    let body = &message[..last + at];
    let body = if at == 0 {
        body.trim_end_matches('\n')
    } else {
        body
    };
    (body, paths)
}

pub fn file_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or_default()
}

/// How "always allow" reads for what Claude Code suggests with a request.
pub fn always_label(suggested: &[Value], cwd: &str) -> Option<String> {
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

#[cfg(test)]
mod tests {
    use super::super::text::LONG;
    use super::*;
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
    fn a_message_is_split_from_its_files() {
        let split = |text: &'static str| split_attached(text);
        assert_eq!(
            split("Fix it\n\nAttached file: /a/b.pdf"),
            ("Fix it", vec!["/a/b.pdf"])
        );
        assert_eq!(
            split("Attached files: /a/b, /c/d"),
            ("", vec!["/a/b", "/c/d"])
        );
        assert_eq!(
            split("Attached file: see below"),
            ("Attached file: see below", vec![])
        );
        assert_eq!(
            split("Attached file: /a\nmore"),
            ("Attached file: /a\nmore", vec![])
        );
        assert_eq!(split("See Attached file: /a"), ("See ", vec!["/a"]));
        let mixed = "x\nAttached files: b.txt, /u/playdown-uploads/1/c.txt";
        assert_eq!(split(mixed), ("x", vec!["/u/playdown-uploads/1/c.txt"]));
        assert_eq!(file_name("C:\\a\\b.txt"), "b.txt");
    }

    #[test]
    fn a_diff_is_what_was_done_or_what_is_asked_for() {
        let shown = |diff: &Diff| diff.as_str().to_string();
        let edit = json!({"old_string": "a\nb", "new_string": "c"});
        assert_eq!(
            shown(&Diff::of_input("Edit", &edit, &LONG).unwrap()),
            "-a\n-b\n+c"
        );
        let many = json!({"edits": [edit, {"old_string": "", "new_string": "d"}]});
        let many = Diff::of_input("MultiEdit", &many, &LONG).unwrap();
        assert_eq!(shown(&many), "-a\n-b\n+c\n@…\n+d");
        assert_eq!(many.lines().nth(3), Some(("@", "…")));
        assert!(Diff::of_input("Read", &json!({}), &LONG).is_none());
        assert!(Diff::of_input("Write", &json!({"content": ""}), &LONG)
            .unwrap()
            .is_empty());
        let patch = json!([{"oldStart": 1, "oldLines": 2, "newStart": 1, "newLines": 1,
            "lines": [" a", "-b", "+c", "", "\\ No newline"]}]);
        let patch = Diff::of_patch(&patch, &LONG).unwrap();
        assert_eq!(
            shown(&patch),
            "@@@ -1,2 +1,1 @@\n a\n-b\n+c\n \n  No newline"
        );
        assert!(Diff::of_patch(&json!([]), &LONG).is_none());
    }

    #[test]
    fn a_huge_diff_is_kept_up_to_the_limit() {
        let content = vec!["x".repeat(3_000); 2_500].join("\n");
        let diff = Diff::of_input("Write", &json!({ "content": content }), &LONG).unwrap();
        assert!(diff.goes_on());
        assert_eq!(diff.lines().count(), 2_000);
        assert_eq!(diff.lines().next().unwrap().1.chars().count(), 2_001);
    }
}
