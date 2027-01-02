//! What an agent does with its tools, as clients know it. It says what kind of tool
//! that is, which is enough: what it calls them differs from agent to agent.

use crate::chat::event::{Call, Found, Input};
use crate::chat::text::{clip, Text, LONG};
use crate::chat::tools::{capital, line_of, relative, text, Diff, Title, TITLE};
use serde_json::Value;

/// Where to find what a call is about, in what it was given. The first one counts.
const ABOUT: &[&str] = &[
    "description",
    "pattern",
    "query",
    "url",
    "path",
    "filePath",
    "name",
];
const TODOS: usize = 40;

/// What is known of a call so far. It comes bit by bit: what is not said again has
/// not changed.
#[derive(Default)]
pub struct Known {
    /// It has a row in the chat.
    pub shown: bool,
    name: String,
    kind: String,
    title: String,
    paths: Vec<String>,
    command: String,
    about: String,
    /// What it changes, and whether all of that is new.
    diff: Option<(Diff, bool)>,
}

/// As long as it may be for a title.
fn short(value: &Value) -> Option<String> {
    let line = line_of(text(value).trim());
    (!line.is_empty()).then(|| clip(line, TITLE))
}

impl Known {
    pub fn learn(&mut self, said: &Value) {
        let set = |to: &mut String, value: Option<String>| {
            if let Some(value) = value {
                *to = value;
            }
        };
        set(&mut self.name, short(&said["name"]));
        set(&mut self.kind, short(&said["kind"]));
        set(&mut self.title, short(&said["title"]));
        let input = &said["rawInput"];
        let about = ABOUT.iter().find_map(|key| short(&input[*key]));
        let about = about.or_else(|| {
            let mut all = input.as_object()?.values();
            short(all.next().filter(|_| all.next().is_none())?)
        });
        set(&mut self.about, about);
        let command = match &input["command"] {
            // Some have it in words.
            Value::Array(words) => words.iter().map(text).collect::<Vec<_>>().join(" "),
            command => text(command).into(),
        };
        if !command.is_empty() {
            self.command = clip(&command, LONG.command);
        }
        if let Some(places) = said["locations"].as_array().filter(|all| !all.is_empty()) {
            let paths = places.iter().filter_map(|place| short(&place["path"]));
            self.paths = paths.take(20).collect();
        }
        let changes = said["content"].as_array().into_iter().flatten();
        let changes = changes.filter(|part| part["type"] == "diff");
        let changes: Vec<&Value> = changes.collect();
        if !changes.is_empty() {
            self.changes(&changes);
        } else if let (None, "edit", Some(new)) =
            (&self.diff, self.kind.as_str(), input["content"].as_str())
        {
            // A whole file, and it does not say how that was before.
            self.diff = Some((Diff::of_new(new, &LONG), true));
        }
    }

    fn changes(&mut self, files: &[&Value]) {
        let old = |file: &Value| file["oldText"].as_str().map(str::to_string);
        let mut all = Diff::default();
        for file in files {
            let new = text(&file["newText"]);
            let diff = match old(file) {
                Some(old) => Diff::between(&old, new, &LONG),
                None => Diff::of_new(new, &LONG),
            };
            if files.len() > 1 {
                all.push('@', text(&file["path"]), &LONG);
            }
            for (sign, line) in diff.lines() {
                all.push(sign.chars().next().unwrap_or(' '), line, &LONG);
            }
        }
        let is_new = files.iter().all(|file| old(file).is_none());
        self.diff = Some((all, is_new));
    }

    pub fn call(&self, id: &str, cwd: &str) -> Call {
        let Known { name, title, .. } = self;
        let paths: Vec<&str> = (self.paths.iter())
            .map(|path| relative(path, cwd))
            .filter(|path| path.trim_end_matches('/') != cwd.trim_end_matches('/'))
            .collect();
        let paths = paths.join(", ");
        // Before more is known it is only what the tool is called.
        let title = Some(title.as_str()).filter(|title| !title.eq_ignore_ascii_case(name));
        let title = title.unwrap_or_default();
        let or = |one: &str, other: &str| {
            let one = if one.is_empty() { other } else { one };
            clip(line_of(one), TITLE)
        };
        let (name, verb, detail, input) = match self.kind.as_str() {
            "execute" => {
                let command = or(&self.command, title);
                let input = match command.is_empty() {
                    true => Input::Nothing,
                    false => {
                        let all = Some(&self.command).filter(|all| !all.is_empty());
                        Input::Command(Text::new(all.unwrap_or(&command), LONG.command))
                    }
                };
                ("Bash", "Bash".into(), command, input)
            }
            "edit" | "delete" | "move" => {
                let verb = match (&self.diff, self.kind.as_str()) {
                    (_, "delete") => "Delete",
                    (_, "move") => "Move",
                    (Some((_, true)), _) => "Write",
                    (None, _) if name.eq_ignore_ascii_case("write") => "Write",
                    _ => "Edit",
                };
                let input = match &self.diff {
                    Some((diff, _)) => Input::Diff(diff.clone()),
                    None => Input::Nothing,
                };
                let name = if verb == "Write" { "Write" } else { "Edit" };
                (name, verb.into(), or(&paths, title), input)
            }
            "read" => ("Read", "Read".into(), or(&paths, title), Input::Looks),
            "search" => {
                let what = or(&self.about, title);
                let what = match paths.is_empty() || what == paths {
                    true => what,
                    false => clip(&format!("{what}  in {paths}"), TITLE),
                };
                ("Grep", "Search".into(), what, Input::Looks)
            }
            "fetch" => (
                "WebFetch",
                "Fetch".into(),
                or(&self.about, title),
                Input::Nothing,
            ),
            _ => {
                let called = if name.is_empty() { "tool" } else { name };
                let verb = capital(&called.replace('_', " "));
                let about = or(&self.about, title);
                (called, verb, about, Input::Nothing)
            }
        };
        Call {
            id: Some(id.into()),
            name: name.into(),
            title: Title { verb, detail },
            input,
            lasts: false,
        }
    }

    /// `None`: it has not ended.
    pub fn found(&self, id: &str, said: &Value) -> Option<Found> {
        let error = match text(&said["status"]) {
            "completed" => false,
            "failed" => true,
            _ => return None,
        };
        let parts = said["content"].as_array().into_iter().flatten();
        let parts = parts.filter(|part| part["type"] == "content");
        let parts = parts.map(|part| match text(&part["content"]["type"]) {
            "text" => text(&part["content"]["text"]),
            "resource_link" => text(&part["content"]["uri"]),
            _ => "",
        });
        let mut all = String::new();
        for part in parts.filter(|part| !part.is_empty()) {
            if !all.is_empty() && !all.ends_with('\n') {
                all.push('\n');
            }
            all.push_str(part);
        }
        if all.is_empty() {
            let out = &said["rawOutput"];
            let places = [out, &out["output"], &out["error"], &out["message"]];
            let words = places.map(text).into_iter().find(|words| !words.is_empty());
            all.push_str(words.unwrap_or_default());
        }
        Some(Found {
            tool: id.into(),
            text: all,
            error,
            ..Found::default()
        })
    }
}

/// What it wants to do, in the form that clients have for it.
pub fn todo(id: &str, entries: &Value) -> Call {
    let entries = entries.as_array().into_iter().flatten().take(TODOS);
    let one = |entry: &Value| (entry["status"].clone(), clip(text(&entry["content"]), 200));
    let all: Vec<_> = entries.map(one).collect();
    let (many, s) = (all.len(), if all.len() == 1 { "" } else { "s" });
    Call {
        id: Some(id.into()),
        name: "TodoWrite".into(),
        title: Title {
            verb: "Update todos".into(),
            detail: format!("{many} item{s}"),
        },
        input: Input::ToDo(all),
        lasts: false,
    }
}
