//! The context and the plan limits of Claude Code, from its status line.
//!
//! After each reply Claude Code hands the command for its status line a JSON
//! text, which is the only place where these numbers are. `pd-meter` goes in
//! front of the person's own command: in a terminal of the engine it puts the
//! text into a file named after the terminal, and it is read here. Nothing goes
//! over a network. It is there only once the person wants it ("Connect").

use super::epoch;
use crate::home::private_dir;
use serde_json::{json, Map, Value};
use std::fs;
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

const SCRIPT: &str = include_str!("../../shell/pd-meter");
const NAME: &str = "pd-meter";
/// It has a few KB.
const MOST: u64 = 256 * 1024;
/// Terminals that are asked for at once.
const MOST_IDS: usize = 64;

pub struct StatusLine {
    /// Where the texts are.
    folder: PathBuf,
    script: PathBuf,
    /// The settings of Claude Code.
    settings: PathBuf,
}

impl StatusLine {
    /// Without what an engine before this one has left.
    pub fn new(folder: PathBuf, script: PathBuf, settings: PathBuf) -> StatusLine {
        let _ = fs::remove_dir_all(&folder);
        if let Err(e) = private_dir(&folder) {
            crate::log::line(&format!("[meters] {}: {e}", folder.display()));
        }
        StatusLine {
            folder,
            script,
            settings,
        }
    }

    /// Where a terminal finds it, in `PLAYDOWN_METER_DIR`.
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// A terminal was closed.
    pub fn forget(&self, id: &str) {
        if is_id(id) {
            let _ = fs::remove_file(self.file(id));
        }
    }

    fn file(&self, id: &str) -> PathBuf {
        self.folder.join(format!("{id}.json"))
    }

    pub fn read(&self, id: &str) -> Option<Value> {
        let path = self.file(id);
        let meta = fs::metadata(&path).ok()?;
        if !meta.is_file() || meta.len() > MOST {
            return None;
        }
        let said = serde_json::from_slice(&fs::read(&path).ok()?).ok()?;
        Some(row(id, &said, epoch(meta.modified().ok()?)))
    }

    /// What is known of these terminals.
    pub fn of(&self, ids: &[String]) -> Value {
        let ids = ids.iter().filter(|id| is_id(id)).take(MOST_IDS);
        ids.filter_map(|id| self.read(id)).collect()
    }

    /// The newest of all that has a limit in it.
    pub fn freshest(&self) -> Option<Value> {
        let entries = fs::read_dir(&self.folder).ok()?.flatten();
        entries
            .filter_map(|entry| {
                let name = entry.file_name();
                self.read(
                    name.to_str()?
                        .strip_suffix(".json")
                        .filter(|id| is_id(id))?,
                )
            })
            .filter(|row| !row["five_hour"].is_null() || !row["seven_day"].is_null())
            .max_by_key(|row| row["updated_at"].as_u64())
    }

    /// Does the status line of Claude Code go through `pd-meter`? Also through
    /// that of the Playdown before 2.0, which does the same.
    pub fn is_connected(&self) -> bool {
        let settings = fs::read(&self.settings).ok();
        let settings = settings.and_then(|s| serde_json::from_slice::<Value>(&s).ok());
        settings.is_some_and(|s| own_command(&s["statusLine"]["command"]).is_some())
    }

    /// Put `pd-meter` in front of the person's own command, or take it away.
    pub fn connect(&self, on: bool) -> Result<(), String> {
        if on {
            let no = |e: io::Error| format!("could not write {}: {e}", self.script.display());
            keep_script(&self.script).map_err(no)?;
        }
        let no = |e: io::Error| format!("could not read {}: {e}", self.settings.display());
        let text = match fs::read_to_string(&self.settings) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
            read => read.map_err(no)?,
        };
        let script = self.script.to_str().ok_or("unsupported folder name")?;
        match edited(&text, script, on)? {
            Some(text) => replace(&self.settings, &text)
                .map_err(|e| format!("could not write {}: {e}", self.settings.display())),
            None => Ok(()),
        }
    }
}

/// Like those that terminals have. Anything else never becomes part of a path.
fn is_id(id: &str) -> bool {
    let good = |(at, byte)| match at {
        8 | 13 | 18 | 23 => byte == b'-',
        _ => u8::is_ascii_hexdigit(&byte),
    };
    id.len() == 36 && id.bytes().enumerate().all(good)
}

fn row(id: &str, said: &Value, at: u64) -> Value {
    let window = |name: &str| {
        let window = &said["rate_limits"][name];
        let used = window["used_percentage"].as_f64()?;
        Some(json!({
            "used_percentage": used.clamp(0.0, 100.0),
            "resets_at": window["resets_at"].as_u64(),
        }))
    };
    let (model, context) = (&said["model"], &said["context_window"]);
    json!({
        "id": id,
        "session_id": said["session_id"].as_str(),
        "model": model["display_name"].as_str().or(model["id"].as_str()),
        "context_size": context["context_window_size"].as_u64().filter(|size| *size > 0),
        // Of the whole window. Claude Code's own percentage is of what there is
        // until it makes the conversation shorter.
        "context_used": context["total_input_tokens"].as_u64(),
        "five_hour": window("five_hour"),
        "seven_day": window("seven_day"),
        "cost_usd": said["cost"]["total_cost_usd"].as_f64(),
        "updated_at": at,
    })
}

/// One that runs at this moment never finds half of it.
fn keep_script(path: &Path) -> io::Result<()> {
    if fs::read_to_string(path).is_ok_and(|there| there == SCRIPT) {
        return Ok(());
    }
    private_dir(path.parent().unwrap_or(Path::new("/")))?;
    let new = path.with_extension("tmp");
    fs::write(&new, SCRIPT)?;
    fs::set_permissions(&new, fs::Permissions::from_mode(0o755))?;
    fs::rename(&new, path)
}

/// Write the settings anew, and keep them as they were beside it.
fn replace(path: &Path, text: &str) -> io::Result<()> {
    // A link stays one: some keep their settings elsewhere.
    let path = fs::canonicalize(path).unwrap_or(path.into());
    let new = path.with_extension("json.playdown-tmp");
    let write = || {
        fs::write(&new, text)?;
        if let Ok(meta) = fs::metadata(&path) {
            fs::set_permissions(&new, meta.permissions())?;
            fs::copy(&path, path.with_extension("json.playdown-bak"))?;
        }
        fs::rename(&new, &path)
    };
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let written = write();
    if written.is_err() {
        let _ = fs::remove_file(&new);
    }
    written
}

// ---- the command, as a shell reads it ----

fn quoted(text: &str) -> String {
    let plain = |c: char| c.is_ascii_alphanumeric() || "/._-+:@%".contains(c);
    if !text.is_empty() && text.chars().all(plain) {
        text.to_string()
    } else {
        format!("'{}'", text.replace('\'', r"'\''"))
    }
}

/// The first word of a command, and what comes after it.
fn first_word(command: &str) -> Option<(String, &str)> {
    let command = command.trim_start();
    if !command.starts_with('\'') {
        let end = command.find(char::is_whitespace).unwrap_or(command.len());
        return Some((command[..end].to_string(), command[end..].trim()));
    }
    let (mut word, mut rest) = (String::new(), &command[1..]);
    loop {
        let (part, after) = rest.split_once('\'')?;
        word += part;
        match after.strip_prefix(r"\''") {
            Some(more) => {
                word.push('\'');
                rest = more;
            }
            None => return Some((word, after.trim())),
        }
    }
}

/// The person's own command behind `pd-meter`, empty if there is none. `None`: it
/// does not begin with `pd-meter`.
fn own_command(command: &Value) -> Option<String> {
    let (program, own) = first_word(command.as_str()?)?;
    if program.rsplit('/').next() != Some(NAME) {
        return None;
    }
    let inner = own.strip_prefix("sh -c ").and_then(first_word);
    Some(match inner {
        Some((inner, "")) => inner,
        _ => own.to_string(),
    })
}

fn through(script: &str, own: &str) -> String {
    let script = quoted(script);
    let own = own.trim();
    if own.is_empty() {
        script
    } else if own.starts_with("sh -c ") || own.contains(|c| "|;&<>$`()\n*?!{}~#=".contains(c)) {
        // More than one program and its words: a shell has to read it.
        format!("{script} sh -c {}", quoted_always(own))
    } else {
        format!("{script} {own}")
    }
}

fn quoted_always(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

// ---- the settings, changed as a text, so that the rest stays as it was written ----

/// The settings with `pd-meter`, or without. `None`: they are like that already.
fn edited(text: &str, script: &str, on: bool) -> Result<Option<String>, String> {
    let text = if text.trim().is_empty() { "{}\n" } else { text };
    let before = serde_json::from_str::<Map<String, Value>>(text)
        .map_err(|e| format!("Claude Code's settings.json cannot be read ({e}): not changed"))?;
    let line = before.get("statusLine");
    let command = line.map_or(&Value::Null, |line| &line["command"]);
    let own = own_command(command);
    if own.is_none() && !on {
        return Ok(None);
    }
    let own = own.unwrap_or_else(|| command.as_str().unwrap_or_default().to_string());
    let command = if on { through(script, &own) } else { own };
    let line = (!command.is_empty()).then(|| {
        let mut line = line.and_then(Value::as_object).cloned().unwrap_or_default();
        line.insert("type".into(), "command".into());
        line.insert("command".into(), command.into());
        Value::Object(line)
    });
    if line.as_ref() == before.get("statusLine") {
        return Ok(None);
    }
    let changed = with_status_line(text, line.as_ref());
    // Whatever was in them is in them still, or nothing is written.
    let mut wanted = before;
    match line {
        Some(line) => wanted.insert("statusLine".into(), line),
        None => wanted.remove("statusLine"),
    };
    changed
        .filter(|text| serde_json::from_str::<Map<_, _>>(text).is_ok_and(|now| now == wanted))
        .map(Some)
        .ok_or("Claude Code's settings.json is written in an unusual way: not changed".into())
}

/// `None`: it could not be made out.
fn with_status_line(text: &str, line: Option<&Value>) -> Option<String> {
    let there = member(text, "statusLine");
    let Some(line) = line else {
        let (name, _, end) = there?;
        let after = blank(text, end);
        if text[after..].starts_with(',') {
            // With its comma, up to the next one.
            let next = blank(text, after + 1);
            return Some(format!("{}{}", &text[..name], &text[next..]));
        }
        // The last one: the comma before it goes.
        let before = text[..name].trim_end();
        let before = before.strip_suffix(',').unwrap_or(before);
        return Some(format!("{before}{}", &text[end..]));
    };
    let pretty = |indent: &str| {
        let pretty = serde_json::to_string_pretty(line).unwrap_or_default();
        pretty.replace('\n', &format!("\n{indent}"))
    };
    if let Some((name, value, end)) = there {
        let begin = text[..name].rfind('\n').map_or(0, |at| at + 1);
        let indent = &text[begin..name];
        let indent = &indent[..blank(indent, 0)];
        return Some(format!(
            "{}{}{}",
            &text[..value],
            pretty(indent),
            &text[end..]
        ));
    }
    let open = text.find('{')? + 1;
    let line = pretty("  ");
    let first = blank(text, open);
    Some(if text[first..].starts_with('}') {
        format!(
            "{}\n  \"statusLine\": {line}\n{}",
            &text[..open],
            &text[first..]
        )
    } else {
        format!(
            "{}\n  \"statusLine\": {line},{}",
            &text[..open],
            &text[open..]
        )
    })
}

/// Where a member of the outermost object is: the beginning of its name, and the
/// beginning and end of its value.
fn member(text: &str, wanted: &str) -> Option<(usize, usize, usize)> {
    let mut at = blank(text, 0);
    let mut next = '{';
    loop {
        if !text[at..].starts_with(next) {
            return None;
        }
        let name = blank(text, at + 1);
        let name_end = value_end(text, name)?;
        let colon = blank(text, name_end);
        if !text[colon..].starts_with(':') {
            return None;
        }
        let value = blank(text, colon + 1);
        let end = value_end(text, value)?;
        if text[name..name_end] == format!("\"{wanted}\"") {
            return Some((name, value, end));
        }
        (at, next) = (blank(text, end), ',');
    }
}

/// After the spaces from `at` on.
fn blank(text: &str, at: usize) -> usize {
    text.len() - text[at..].trim_start().len()
}

/// Where the value that begins at `at` ends.
fn value_end(text: &str, at: usize) -> Option<usize> {
    let mut values = serde_json::Deserializer::from_str(&text[at..]).into_iter::<Value>();
    values.next()?.ok()?;
    Some(at + values.byte_offset())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::{Command, Stdio};

    const ID: &str = "0b5c3a7e-1d2f-4a6b-9c8d-7e6f5a4b3c2d";
    const OURS: &str = "/home/me/.playdown-next/bin/pd-meter";

    #[test]
    fn a_terminal_has_an_id_and_no_path() {
        assert!(is_id(ID));
        for bad in ["", "../../etc/passwd", &ID[1..], &ID.replacen('-', "/", 1)] {
            assert!(!is_id(bad), "{bad}");
        }
    }

    #[test]
    fn what_claude_code_says_is_read_as_far_as_it_says_it() {
        let said = json!({
            "session_id": "s1",
            "model": { "id": "claude-x", "display_name": "Fable" },
            "context_window": { "total_input_tokens": 250_000, "context_window_size": 1_000_000 },
            "rate_limits": {
                "five_hour": { "used_percentage": 48, "resets_at": 1_797_358_200 },
                "seven_day": { "used_percentage": 8.5 },
            },
            "cost": { "total_cost_usd": 1.25 },
        });
        let known = json!({
            "id": ID,
            "session_id": "s1",
            "model": "Fable",
            "context_size": 1_000_000,
            "context_used": 250_000,
            "five_hour": { "used_percentage": 48.0, "resets_at": 1_797_358_200 },
            "seven_day": { "used_percentage": 8.5, "resets_at": null },
            "cost_usd": 1.25,
            "updated_at": 7,
        });
        assert_eq!(row(ID, &said, 7), known);
        let little = json!({
            "model": { "id": "x" },
            "context_window": { "context_window_size": 0 },
            "rate_limits": { "five_hour": { "used_percentage": null } },
        });
        let known = row(ID, &little, 0);
        assert_eq!(known["model"], "x");
        for name in [
            "context_size",
            "five_hour",
            "seven_day",
            "cost_usd",
            "session_id",
        ] {
            assert!(known[name].is_null(), "{name}");
        }
    }

    #[test]
    fn a_command_goes_through_the_script_and_comes_back_as_it_was() {
        let same = |own: &str, through_it: &str| {
            assert_eq!(through(OURS, own), format!("{OURS}{through_it}"));
            assert_eq!(
                own_command(&through(OURS, own).into()).as_deref(),
                Some(own)
            );
        };
        same("", "");
        let plain = r#"bash "/home/me/.claude/status line.sh""#;
        same(plain, &format!(" {plain}"));
        same(
            "cat | jq -r '.model.id'",
            r#" sh -c 'cat | jq -r '\''.model.id'\'''"#,
        );
        same("sh -c 'echo hi'", r#" sh -c 'sh -c '\''echo hi'\'''"#);
        // A folder with a space, and that of the Playdown before 2.0.
        let odd = through("/Users/it's me/pd-meter", "x y");
        assert_eq!(odd, r#"'/Users/it'\''s me/pd-meter' x y"#);
        assert_eq!(own_command(&odd.into()).as_deref(), Some("x y"));
        let old = "/home/me/.playdown/bin/pd-meter bash x.sh";
        assert_eq!(own_command(&old.into()).as_deref(), Some("bash x.sh"));
        for other in [
            "",
            "bash x.sh",
            "cat pd-meter",
            "'pd-meter",
            "/x/my-pd-meter",
        ] {
            assert_eq!(own_command(&other.into()), None, "{other}");
        }
    }

    #[test]
    fn the_rest_of_the_settings_stays_as_it_was_written() {
        let on = |text: &str| edited(text, OURS, true).unwrap().unwrap();
        let off = |text: &str| edited(text, OURS, false).unwrap().unwrap();
        let line = format!("{{\n    \"command\": \"{OURS}\",\n    \"type\": \"command\"\n  }}");
        assert_eq!(on(""), format!("{{\n  \"statusLine\": {line}\n}}\n"));
        assert_eq!(off(&on("")), "{\n}\n");

        let odd = "{ \"b\" : [1,  2],\n\t\"a\": {\"statusLine\": 7} }\n";
        let with = on(odd);
        assert!(with.ends_with(&odd[1..]), "{with}");
        assert_eq!(edited(&with, OURS, true).unwrap(), None);
        let without = off(&with);
        assert_eq!(
            without.replace(char::is_whitespace, ""),
            odd.replace(char::is_whitespace, "")
        );

        // One of the person's own, first, between others, and last.
        let own = r#""statusLine": {"type": "command", "command": "bash x.sh", "padding": 0}"#;
        for text in [
            format!("{{\n  {own},\n  \"z\": 1\n}}\n"),
            format!("{{\n  \"a\": 1,\n  {own},\n  \"z\": 1\n}}\n"),
            format!("{{\n  \"a\": 1,\n  {own}\n}}\n"),
        ] {
            let with = on(&text);
            let now: Value = serde_json::from_str(&with).unwrap();
            assert_eq!(now["statusLine"]["command"], format!("{OURS} bash x.sh"));
            assert_eq!(now["statusLine"]["padding"], 0);
            let back = off(&with);
            let read = |text: &str| serde_json::from_str::<Value>(text).unwrap();
            assert_eq!(read(&back), read(&text));
            assert_eq!(edited(&text, OURS, false).unwrap(), None);
        }
        let alone = format!("{{\"a\": 1, \"statusLine\": {{\"command\": \"{OURS}\"}}}}");
        assert_eq!(off(&alone), "{\"a\": 1}");

        // That of the Playdown before 2.0 is replaced by this one.
        let old =
            r#"{"statusLine": {"type": "command", "command": "/x/.playdown/bin/pd-meter y"}}"#;
        assert!(on(old).contains(&format!("{OURS} y")));
        for bad in ["{", "[]", "{\"a\": 1,}", "// no\n{}"] {
            assert!(edited(bad, OURS, true).is_err(), "{bad}");
        }
    }

    #[test]
    fn it_is_connected_and_a_terminal_leaves_nothing_behind() {
        let home = crate::home::of_a_test("line");
        let claude = home.join("claude");
        let before = "{\n  \"model\": \"x\"\n}\n";
        fs::create_dir(&claude).unwrap();
        // Kept elsewhere, for this person only.
        let (kept, settings) = (home.join("kept.json"), claude.join("settings.json"));
        fs::write(&kept, before).unwrap();
        fs::set_permissions(&kept, fs::Permissions::from_mode(0o600)).unwrap();
        std::os::unix::fs::symlink(&kept, &settings).unwrap();
        let line = StatusLine::new(
            home.join("meters"),
            home.join("bin/pd-meter"),
            settings.clone(),
        );
        assert!(!line.is_connected());
        line.connect(true).unwrap();
        assert!(line.is_connected());
        assert!(fs::symlink_metadata(&settings).unwrap().is_symlink());
        let meta = fs::metadata(&kept).unwrap();
        assert_eq!(meta.permissions().mode() & 0o777, 0o600);
        let backup = fs::read_to_string(kept.with_extension("json.playdown-bak"));
        assert_eq!(backup.unwrap(), before);

        // As Claude Code runs it, in a terminal of the engine and elsewhere.
        let says = |id: &str, own: &[&str]| {
            let mut command = Command::new(home.join("bin/pd-meter"));
            command.args(own).env("PLAYDOWN_TERM_ID", id);
            command.env("PLAYDOWN_METER_DIR", line.folder());
            let command = command.stdin(Stdio::piped()).stdout(Stdio::piped());
            let mut runs = command.spawn().unwrap();
            let said = br#"{"session_id":"z","rate_limits":{"seven_day":{"used_percentage":3}}}"#;
            io::Write::write_all(&mut runs.stdin.take().unwrap(), said).unwrap();
            let out = runs.wait_with_output().unwrap();
            assert!(out.status.success());
            (out.stdout == said, out.stdout.is_empty())
        };
        assert_eq!(says(ID, &["cat"]), (true, false));
        assert_eq!(says("../evil", &[]), (false, true));
        assert_eq!(says("", &[]), (false, true));
        assert_eq!(fs::read_dir(line.folder()).unwrap().count(), 1);
        let rows = line.of(&[ID.into(), "../x".into(), ID.replace('0', "1")]);
        assert_eq!(rows.as_array().unwrap().len(), 1);
        assert_eq!(rows[0]["session_id"], "z");
        assert_eq!(line.freshest(), Some(rows[0].clone()));
        fs::write(line.file(ID), vec![b' '; MOST as usize + 1]).unwrap();
        assert_eq!(line.of(&[ID.into()]), json!([]));
        line.forget(ID);
        assert_eq!(fs::read_dir(line.folder()).unwrap().count(), 0);

        line.connect(false).unwrap();
        assert!(!line.is_connected());
        assert_eq!(fs::read_to_string(&kept).unwrap(), before);
    }
}
