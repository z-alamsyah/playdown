//! Past Claude Code sessions of a folder, read from Claude Code's own files
//! (`~/.claude/projects/<folder slug>/<session id>.jsonl`). Read-only.
//!
//! The list reads only the ends of each file (titles and the last prompt are
//! appended there), so it stays quick for transcripts of tens of MB. A
//! transcript opened in the chat UI is read from its tail, capped.

use serde::Serialize;
use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::UNIX_EPOCH;

const TAIL_SCAN: u64 = 256 * 1024;
const HEAD_SCAN: u64 = 128 * 1024;
const DEFAULT_READ: u64 = 6 * 1024 * 1024;
const MAX_LIST: usize = 200;

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct HistSession {
    pub id: String,
    pub title: String,
    pub last_prompt: String,
    /// Seconds since the epoch.
    pub modified: u64,
    pub size: u64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Transcript {
    /// JSON lines, starting at a line boundary.
    pub text: String,
    /// The start of the file was left out.
    pub truncated: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SubagentInfo {
    pub agent_id: String,
    pub tool_use_id: Option<String>,
    pub agent_type: Option<String>,
    pub description: Option<String>,
}

/// Folders Claude Code may have filed this working folder under: it uses the
/// resolved path (/tmp → /private/tmp on macOS), so try both spellings.
fn project_dirs(cwd: &str) -> Vec<PathBuf> {
    let Some(base) = crate::agent_usage::claude_dir().map(|d| d.join("projects")) else {
        return vec![];
    };
    let mut names = vec![crate::agent_usage::slug(cwd)];
    if let Ok(real) = std::fs::canonicalize(cwd) {
        let s = crate::agent_usage::slug(&real.to_string_lossy());
        if !names.contains(&s) {
            names.push(s);
        }
    }
    names
        .into_iter()
        .map(|n| base.join(n))
        .filter(|p| p.is_dir())
        .collect()
}

fn is_session_id(s: &str) -> bool {
    s.len() == 36 && s.chars().all(|c| c.is_ascii_hexdigit() || c == '-')
}

fn is_agent_id(s: &str) -> bool {
    !s.is_empty() && s.len() <= 64 && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn session_file(cwd: &str, id: &str) -> Option<PathBuf> {
    if !is_session_id(id) {
        return None;
    }
    project_dirs(cwd)
        .into_iter()
        .map(|d| d.join(format!("{id}.jsonl")))
        .find(|p| p.is_file())
}

/// Read `len` bytes at `from` (lossy UTF-8).
fn read_range(f: &mut File, from: u64, len: u64) -> String {
    let mut buf = Vec::with_capacity(len as usize);
    if f.seek(SeekFrom::Start(from)).is_ok() {
        let _ = f.take(len).read_to_end(&mut buf);
    }
    String::from_utf8_lossy(&buf).into_owned()
}

/// Title and last prompt from the lines of one chunk; later lines win
/// (Claude Code appends a fresh title as the session goes on).
fn scan(text: &str, title: &mut Option<String>, custom: &mut Option<String>, prompt: &mut Option<String>) {
    for line in text.lines() {
        // Cheap prefilter before parsing.
        if !(line.contains("\"ai-title\"") || line.contains("\"custom-title\"") || line.contains("\"last-prompt\"")) {
            continue;
        }
        let Ok(v) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        let s = |k: &str| v.get(k).and_then(|x| x.as_str()).map(|x| x.to_string());
        match v.get("type").and_then(|t| t.as_str()) {
            Some("ai-title") => *title = s("aiTitle").or(title.take()),
            Some("custom-title") => *custom = s("customTitle").or(custom.take()),
            Some("last-prompt") => *prompt = s("lastPrompt").or(prompt.take()),
            _ => {}
        }
    }
}

/// The start of a long transcript may hold titles the tail lacks. Anything the
/// tail already gave is newer, so the head only fills what is still empty.
fn fill_from_head(
    head: &str,
    title: &mut Option<String>,
    custom: &mut Option<String>,
    prompt: &mut Option<String>,
) {
    let (mut t, mut c, mut p) = (None, None, None);
    scan(head, &mut t, &mut c, &mut p);
    *title = title.take().or(t);
    *custom = custom.take().or(c);
    *prompt = prompt.take().or(p);
}

/// The text of a user line, if it is something the person typed: not a meta
/// line, not a command's markup (`<command-name>`, `<local-command-stdout>`…)
/// and not Claude Code's "[Request interrupted…]" marker.
fn typed_prompt(v: &serde_json::Value) -> Option<String> {
    if v.get("isMeta").and_then(|b| b.as_bool()) == Some(true) {
        return None;
    }
    let t = match v.pointer("/message/content") {
        Some(serde_json::Value::String(s)) => Some(s.clone()),
        Some(serde_json::Value::Array(a)) => a.iter().find_map(|b| {
            (b.get("type")?.as_str()? == "text").then(|| b.get("text")?.as_str().map(|s| s.to_string()))?
        }),
        _ => None,
    };
    t.filter(|t| !t.trim().is_empty() && !t.starts_with('<') && !t.starts_with("[Request interrupted"))
}

/// First real user prompt, for sessions that never got a title.
fn first_prompt(text: &str) -> Option<String> {
    for line in text.lines() {
        if !line.contains("\"type\":\"user\"") {
            continue;
        }
        let Ok(v) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        if let Some(t) = typed_prompt(&v) {
            return Some(t);
        }
    }
    None
}

fn one_line(s: &str, max: usize) -> String {
    let flat: String = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= max {
        flat
    } else {
        flat.chars().take(max).collect::<String>() + "…"
    }
}

type Key = (PathBuf, u64, u64);
fn cache() -> &'static Mutex<HashMap<Key, HistSession>> {
    static C: OnceLock<Mutex<HashMap<Key, HistSession>>> = OnceLock::new();
    C.get_or_init(Default::default)
}

fn summarize(path: &Path, id: &str, size: u64, modified: u64) -> Option<HistSession> {
    let key = (path.to_path_buf(), size, modified);
    if let Some(h) = cache().lock().unwrap().get(&key) {
        return Some(h.clone());
    }
    let mut f = File::open(path).ok()?;
    let (mut title, mut custom, mut prompt) = (None, None, None);
    let from = size.saturating_sub(TAIL_SCAN);
    scan(&read_range(&mut f, from, size - from), &mut title, &mut custom, &mut prompt);
    let mut head = None;
    if title.is_none() && custom.is_none() || prompt.is_none() {
        let h = read_range(&mut f, 0, HEAD_SCAN.min(size));
        if from > 0 {
            fill_from_head(&h, &mut title, &mut custom, &mut prompt);
        }
        head = Some(h);
    }
    let first = head.as_deref().and_then(first_prompt);
    let last_prompt = prompt.or(first.clone()).unwrap_or_default();
    let title = custom.or(title).or(first).unwrap_or_else(|| "Untitled session".into());
    let h = HistSession {
        id: id.to_string(),
        title: one_line(&title, 120),
        last_prompt: one_line(&last_prompt, 160),
        modified,
        size,
    };
    let mut c = cache().lock().unwrap();
    if c.len() > 2000 {
        c.clear();
    }
    c.insert(key, h.clone());
    Some(h)
}

/// The title Claude Code gave a session (its own summary, or one the user set),
/// read from the end of the transcript. None until the CLI has written one: it does
/// that a moment after the first turn, so the caller asks again a little later.
fn title_of(path: &Path) -> Option<String> {
    let mut f = File::open(path).ok()?;
    let size = f.metadata().ok()?.len();
    let from = size.saturating_sub(TAIL_SCAN);
    let (mut title, mut custom, mut prompt) = (None, None, None);
    scan(&read_range(&mut f, from, size - from), &mut title, &mut custom, &mut prompt);
    if from > 0 && title.is_none() && custom.is_none() {
        let head = read_range(&mut f, 0, HEAD_SCAN.min(size));
        fill_from_head(&head, &mut title, &mut custom, &mut prompt);
    }
    custom.or(title).map(|t| one_line(&t, 80)).filter(|t| !t.is_empty())
}

#[tauri::command]
pub async fn claude_session_title(cwd: String, id: String) -> Option<String> {
    tauri::async_runtime::spawn_blocking(move || title_of(&session_file(&cwd, &id)?))
        .await
        .ok()
        .flatten()
}

/// Sessions of this folder, newest first.
#[tauri::command]
pub async fn claude_history_list(cwd: String) -> Vec<HistSession> {
    tauri::async_runtime::spawn_blocking(move || {
        let mut files: Vec<(PathBuf, String, u64, u64)> = vec![];
        for dir in project_dirs(&cwd) {
            let Ok(rd) = std::fs::read_dir(&dir) else { continue };
            for e in rd.flatten() {
                let p = e.path();
                let Some(stem) = p.file_stem().and_then(|s| s.to_str()) else { continue };
                if p.extension().and_then(|x| x.to_str()) != Some("jsonl") || !is_session_id(stem) {
                    continue;
                }
                let Ok(m) = e.metadata() else { continue };
                let modified = m
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                if m.len() == 0 {
                    continue;
                }
                files.push((p.clone(), stem.to_string(), m.len(), modified));
            }
        }
        files.sort_by_key(|f| std::cmp::Reverse(f.3));
        files.truncate(MAX_LIST);
        files
            .into_iter()
            .filter_map(|(p, id, size, modified)| summarize(&p, &id, size, modified))
            .collect()
    })
    .await
    .unwrap_or_default()
}

// ---- the list a device pages through (bridge `ui_history`) --------------------
// Beyond the desktop picker's fields, a device shows the first prompt, how many
// messages the person sent and the git branch, can search the messages, and
// pages past the first 60. Counting needs the whole transcript, so it is read
// once and then only what was appended since (a transcript only grows).

/// What a whole read of a transcript gives, up to `upto` bytes.
#[derive(Clone, Default)]
struct Detail {
    upto: u64,
    first: Option<String>,
    count: u64,
    branch: Option<String>,
}

fn details() -> &'static Mutex<HashMap<PathBuf, Detail>> {
    static C: OnceLock<Mutex<HashMap<PathBuf, Detail>>> = OnceLock::new();
    C.get_or_init(Default::default)
}

/// The value of `"gitBranch":"…"` in a raw line (Claude Code stamps every
/// message line with the branch it ran on). `Some("")` outside a repository.
fn git_branch_of(line: &str) -> Option<&str> {
    const KEY: &str = "\"gitBranch\":\"";
    let at = line.rfind(KEY)? + KEY.len();
    let rest = &line[at..];
    let end = rest.find('"')?;
    let v = &rest[..end];
    (!v.contains('\\')).then_some(v)
}

/// One transcript line into `d`: the branch, and the prompts the person typed.
fn read_line_into(line: &str, d: &mut Detail) {
    if let Some(b) = git_branch_of(line) {
        d.branch = (!b.is_empty()).then(|| b.to_string());
    }
    // Cheap checks before parsing: tool results, side chains and summaries are not typed.
    if !line.contains("\"type\":\"user\"")
        || line.contains("\"type\":\"tool_result\"")
        || line.contains("\"isSidechain\":true")
        || line.contains("\"isCompactSummary\":true")
        || line.contains("\"isMeta\":true")
    {
        return;
    }
    let Ok(v) = serde_json::from_str::<serde_json::Value>(line) else { return };
    if v["type"] != "user" {
        return;
    }
    if let Some(t) = typed_prompt(&v) {
        d.count += 1;
        if d.first.is_none() {
            d.first = Some(one_line(&t, 160));
        }
    }
}

/// Read `path` from `d.upto` to `size`, whole lines only (a line still being
/// written is read next time).
fn read_on(path: &Path, size: u64, d: &mut Detail) {
    let Ok(mut f) = File::open(path) else { return };
    if f.seek(SeekFrom::Start(d.upto)).is_err() {
        return;
    }
    let mut rest = f.take(size - d.upto);
    let mut buf = vec![0u8; 1 << 20];
    let mut carry: Vec<u8> = Vec::new();
    loop {
        let n = match rest.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => n,
        };
        carry.extend_from_slice(&buf[..n]);
        let Some(last) = carry.iter().rposition(|b| *b == b'\n') else { continue };
        for line in carry[..last].split(|b| *b == b'\n') {
            read_line_into(&String::from_utf8_lossy(line), d);
        }
        d.upto += last as u64 + 1;
        carry.drain(..=last);
    }
    // A last line without its newline counts once it is whole JSON.
    if !carry.is_empty() {
        let text = String::from_utf8_lossy(&carry);
        if serde_json::from_str::<serde_json::Value>(&text).is_ok() {
            read_line_into(&text, d);
            d.upto += carry.len() as u64;
        }
    }
}

/// First prompt, message count and branch of one transcript, read on from
/// where the last call stopped.
fn detail_of(path: &Path, size: u64) -> Detail {
    let cached = details().lock().unwrap().get(path).cloned();
    let mut d = cached.filter(|d| d.upto <= size).unwrap_or_default();
    if d.upto < size {
        read_on(path, size, &mut d);
        let mut c = details().lock().unwrap();
        if c.len() > 2000 {
            c.clear();
        }
        c.insert(path.to_path_buf(), d.clone());
    }
    d
}

/// `needle` (lowercase) in `hay`, ignoring case: ASCII case for an ASCII
/// needle (no copy of the line), full lowercase otherwise.
fn contains_ci(hay: &str, needle: &str) -> bool {
    if needle.is_empty() {
        return true;
    }
    if needle.is_ascii() {
        let (h, n) = (hay.as_bytes(), needle.as_bytes());
        h.len() >= n.len() && h.windows(n.len()).any(|w| w.eq_ignore_ascii_case(n))
    } else {
        hay.to_lowercase().contains(needle)
    }
}

/// The words of a message line: what the person typed, or Claude's text
/// blocks (not tool calls, results or thinking).
fn message_text(v: &serde_json::Value) -> String {
    match v["type"].as_str() {
        Some("user") => typed_prompt(v).unwrap_or_default(),
        Some("assistant") => v
            .pointer("/message/content")
            .and_then(|c| c.as_array())
            .map(|a| a.iter().filter(|b| b["type"] == "text").filter_map(|b| b["text"].as_str()).collect::<Vec<_>>().join("\n"))
            .unwrap_or_default(),
        _ => String::new(),
    }
}

/// Does a message of this transcript say `needle`? `raw` is the needle as it
/// is written inside JSON (lowercase): a line that does not hold it cannot
/// match, so only those lines are parsed. Gives up at `deadline`.
fn transcript_says(path: &Path, needle: &str, raw: &str, deadline: std::time::Instant) -> bool {
    let Ok(f) = File::open(path) else { return false };
    let mut r = std::io::BufReader::with_capacity(1 << 20, f);
    let mut line = Vec::new();
    loop {
        line.clear();
        match std::io::BufRead::read_until(&mut r, b'\n', &mut line) {
            Ok(0) | Err(_) => return false,
            Ok(_) => {}
        }
        let text = String::from_utf8_lossy(&line);
        if !(text.contains("\"type\":\"user\"") || text.contains("\"type\":\"assistant\"")) || !contains_ci(&text, raw) {
            continue;
        }
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) {
            if contains_ci(&message_text(&v), needle) {
                return true;
            }
        }
        if std::time::Instant::now() > deadline {
            return false;
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistRow {
    pub id: String,
    pub title: String,
    pub last_prompt: String,
    pub modified: u64,
    pub size: u64,
    pub first_prompt: Option<String>,
    /// Prompts the person typed.
    pub count: u64,
    pub branch: Option<String>,
}

#[derive(Serialize)]
pub struct HistPage {
    pub rows: Vec<HistRow>,
    /// Older sessions are left: ask again with `next`.
    pub more: bool,
    /// The last session looked at, `{ m, id }`: where the next page starts.
    pub next: Option<serde_json::Value>,
}

/// How long one search may read transcripts before it hands back a page.
const FIND_BUDGET: std::time::Duration = std::time::Duration::from_secs(5);

/// Transcripts in these folders (`project_dirs`), newest first (ties by id),
/// at most `MAX_LIST`.
fn session_files(dirs: &[PathBuf]) -> Vec<(PathBuf, String, u64, u64)> {
    let mut files: Vec<(PathBuf, String, u64, u64)> = vec![];
    for dir in dirs {
        let Ok(rd) = std::fs::read_dir(dir) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            let Some(stem) = p.file_stem().and_then(|s| s.to_str()) else { continue };
            if p.extension().and_then(|x| x.to_str()) != Some("jsonl") || !is_session_id(stem) {
                continue;
            }
            let Ok(m) = e.metadata() else { continue };
            let modified = m
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
                .unwrap_or(0);
            if m.len() == 0 {
                continue;
            }
            files.push((p.clone(), stem.to_string(), m.len(), modified));
        }
    }
    files.sort_by(|a, b| b.3.cmp(&a.3).then_with(|| a.1.cmp(&b.1)));
    files.dedup_by(|a, b| a.1 == b.1);
    files.truncate(MAX_LIST);
    files
}

/// One page of the list: sessions after `before` (`(m, id)` of the last row
/// the device has; `id` may be absent, then strictly older than `m`), at
/// most `limit`, those whose title, prompts or messages say `find` when
/// given.
fn history_page(dirs: &[PathBuf], find: Option<&str>, before: Option<(u64, Option<&str>)>, limit: usize, budget: std::time::Duration) -> HistPage {
    let deadline = std::time::Instant::now() + budget;
    let files = session_files(dirs);
    let after = |m: u64, id: &str| match before {
        None => true,
        Some((bm, None)) => m < bm,
        Some((bm, Some(bid))) => m < bm || (m == bm && id > bid),
    };
    let find = find.map(str::trim).filter(|f| !f.is_empty()).map(|f| {
        let lower = f.to_lowercase();
        // As it is spelled inside JSON: quotes and backslashes escaped.
        let raw = serde_json::to_string(&lower).map(|s| s[1..s.len() - 1].to_string()).unwrap_or_else(|_| lower.clone());
        (lower, raw)
    });
    let todo: Vec<_> = files.into_iter().filter(|f| after(f.3, &f.1)).collect();
    let mut rows = Vec::new();
    let mut looked = 0;
    for (p, id, size, modified) in &todo {
        if rows.len() >= limit || (find.is_some() && std::time::Instant::now() > deadline) {
            break;
        }
        looked += 1;
        let Some(h) = summarize(p, id, *size, *modified) else { continue };
        let d = detail_of(p, *size);
        if let Some((lower, raw)) = &find {
            let said = [h.title.as_str(), h.last_prompt.as_str(), d.first.as_deref().unwrap_or("")]
                .iter()
                .any(|t| contains_ci(t, lower));
            if !said && !transcript_says(p, lower, raw, deadline) {
                continue;
            }
        }
        rows.push(HistRow {
            id: h.id,
            title: h.title,
            last_prompt: h.last_prompt,
            modified: h.modified,
            size: h.size,
            first_prompt: d.first,
            count: d.count,
            branch: d.branch,
        });
    }
    let more = looked < todo.len();
    let next = (looked > 0).then(|| {
        let (_, id, _, m) = &todo[looked - 1];
        serde_json::json!({ "m": m, "id": id })
    });
    HistPage { rows, more, next }
}

/// The list for a device (bridge `ui_history`): `limit` (1 to 200, default
/// 60) sessions after `before` / `bid`, searched for `find`.
#[tauri::command]
pub async fn claude_history_page(cwd: String, find: Option<String>, before: Option<u64>, bid: Option<String>, limit: Option<usize>) -> HistPage {
    tauri::async_runtime::spawn_blocking(move || {
        let limit = limit.unwrap_or(60).clamp(1, MAX_LIST);
        let find = find.filter(|f| f.chars().count() <= 200);
        history_page(&project_dirs(&cwd), find.as_deref(), before.map(|m| (m, bid.as_deref())), limit, FIND_BUDGET)
    })
    .await
    .unwrap_or(HistPage { rows: vec![], more: false, next: None })
}

/// The tail of a session's transcript (at most `max_bytes`, default 6 MB).
#[tauri::command]
pub async fn claude_history_read(cwd: String, id: String, max_bytes: Option<u64>) -> Result<Transcript, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let path = session_file(&cwd, &id).ok_or("Session transcript not found.")?;
        read_tail(&path, max_bytes.unwrap_or(DEFAULT_READ))
    })
    .await
    .map_err(|e| e.to_string())?
}

fn read_tail(path: &Path, max: u64) -> Result<Transcript, String> {
    let mut f = File::open(path).map_err(|e| e.to_string())?;
    let size = f.metadata().map_err(|e| e.to_string())?.len();
    let from = size.saturating_sub(max);
    let mut text = read_range(&mut f, from, size - from);
    if from > 0 {
        // Drop the partial first line.
        match text.find('\n') {
            Some(i) => text.drain(..=i),
            None => text.drain(..),
        };
    }
    Ok(Transcript {
        text,
        truncated: from > 0,
    })
}

/// Subagents a session started (for nesting their work under the Agent card).
#[tauri::command]
pub async fn claude_subagents(cwd: String, id: String) -> Vec<SubagentInfo> {
    tauri::async_runtime::spawn_blocking(move || {
        let Some(file) = session_file(&cwd, &id) else { return vec![] };
        let dir = file.with_extension("").join("subagents");
        let Ok(rd) = std::fs::read_dir(&dir) else { return vec![] };
        let mut out = vec![];
        for e in rd.flatten() {
            let p = e.path();
            let Some(name) = p.file_name().and_then(|s| s.to_str()) else { continue };
            let Some(agent) = name.strip_prefix("agent-").and_then(|s| s.strip_suffix(".meta.json")) else {
                continue;
            };
            let meta: serde_json::Value = std::fs::read_to_string(&p)
                .ok()
                .and_then(|t| serde_json::from_str(&t).ok())
                .unwrap_or_default();
            let s = |k: &str| meta.get(k).and_then(|x| x.as_str()).map(|x| x.to_string());
            out.push(SubagentInfo {
                agent_id: agent.to_string(),
                tool_use_id: s("toolUseId"),
                agent_type: s("agentType"),
                description: s("description"),
            });
        }
        out
    })
    .await
    .unwrap_or_default()
}

/// One subagent's transcript (tail, capped like a session's).
#[tauri::command]
pub async fn claude_subagent_read(cwd: String, id: String, agent_id: String) -> Result<Transcript, String> {
    tauri::async_runtime::spawn_blocking(move || {
        if !is_agent_id(&agent_id) {
            return Err("Bad agent id.".to_string());
        }
        let file = session_file(&cwd, &id).ok_or("Session transcript not found.")?;
        let path = file
            .with_extension("")
            .join("subagents")
            .join(format!("agent-{agent_id}.jsonl"));
        read_tail(&path, 2 * 1024 * 1024)
    })
    .await
    .map_err(|e| e.to_string())?
}

// ---- workflows ----------------------------------------------------------------
// A Workflow tool call runs agents in the background. Its live progress comes
// over stream-json (task_* events); what an agent is doing right now, and a
// workflow's state after a resume, are read from the files Claude Code writes
// for the run (`<session>/subagents/workflows/<run id>/`): `journal.jsonl`
// (agents started / finished), `agent-<id>.meta.json`, `agent-<id>.jsonl`
// (the agent's transcript), and `<session>/workflows/<run id>.json` once the
// run has ended.

/// Most steps returned for one agent.
const MAX_STEPS: usize = 1000;

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WfStep {
    pub tool: String,
    pub text: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WfSteps {
    pub agent_id: String,
    /// Steps in the part of the transcript that was read.
    pub count: usize,
    /// The newest steps, oldest first.
    pub steps: Vec<WfStep>,
    /// The transcript was longer than what was read.
    pub truncated: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkflowState {
    /// `journal.jsonl`: `started` / `result` lines (result summaries clipped).
    pub journal: Vec<serde_json::Value>,
    /// agent id -> `agent-<id>.meta.json`.
    pub meta: HashMap<String, serde_json::Value>,
    /// `workflows/<run id>.json` (written when the run ends), without the
    /// script and prompts.
    pub summary: Option<serde_json::Value>,
    /// The newest steps of the agents asked for.
    pub steps: Vec<WfSteps>,
}

fn is_run_id(s: &str) -> bool {
    s.strip_prefix("wf_").is_some_and(is_agent_id)
}

fn clip_str(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        return s.to_string();
    }
    let mut out: String = s.chars().take(n).collect();
    out.push('…');
    out
}

/// What a tool call was doing, in a few words: its own description when the
/// model gave one, else the command, file or pattern.
fn step_text(name: &str, input: &serde_json::Value) -> String {
    let s = |k: &str| input.get(k).and_then(|v| v.as_str()).map(str::trim).filter(|v| !v.is_empty());
    if let Some(d) = s("description") {
        return clip_str(d, 200);
    }
    let base = |p: &str| p.rsplit('/').next().unwrap_or(p).to_string();
    let text = match name {
        "Bash" => s("command").map(|c| c.lines().next().unwrap_or("").to_string()),
        "Read" | "Write" | "Edit" | "MultiEdit" | "NotebookEdit" => s("file_path").map(|p| format!("{name} {}", base(p))),
        "Grep" | "Glob" => s("pattern").map(|p| format!("{name} {p}")),
        "WebFetch" => s("url").map(|u| format!("Fetch {u}")),
        "WebSearch" => s("query").map(|q| format!("Search {q}")),
        "StructuredOutput" => Some("Report the result".to_string()),
        _ => None,
    };
    clip_str(&text.unwrap_or_else(|| name.to_string()), 200)
}

/// Tool calls in a transcript, in order, each once (a message can be written
/// in parts that repeat earlier blocks).
fn steps_of(text: &str) -> Vec<WfStep> {
    let mut seen = std::collections::HashSet::new();
    let mut out = vec![];
    for line in text.lines() {
        if !line.contains("\"tool_use\"") {
            continue;
        }
        let Ok(v) = serde_json::from_str::<serde_json::Value>(line) else { continue };
        if v["type"] != "assistant" {
            continue;
        }
        let Some(blocks) = v["message"]["content"].as_array() else { continue };
        for b in blocks {
            if b["type"] != "tool_use" {
                continue;
            }
            let id = b["id"].as_str().unwrap_or("").to_string();
            if !id.is_empty() && !seen.insert(id) {
                continue;
            }
            let name = b["name"].as_str().unwrap_or("Tool");
            out.push(WfStep { tool: name.to_string(), text: step_text(name, &b["input"]) });
        }
    }
    out
}

/// A run's folder and its end-of-run summary file.
fn run_paths(cwd: &str, id: &str, run_id: &str) -> Result<(PathBuf, PathBuf), String> {
    if !is_run_id(run_id) {
        return Err("Bad workflow run id.".to_string());
    }
    let file = session_file(cwd, id).ok_or("Session transcript not found.")?;
    let base = file.with_extension("");
    Ok((
        base.join("subagents").join("workflows").join(run_id),
        base.join("workflows").join(format!("{run_id}.json")),
    ))
}

fn agent_steps(dir: &Path, agent_id: &str, max_bytes: u64, last: usize) -> WfSteps {
    let path = dir.join(format!("agent-{agent_id}.jsonl"));
    let (all, truncated) = match read_tail(&path, max_bytes) {
        Ok(t) => (steps_of(&t.text), t.truncated),
        Err(_) => (vec![], false),
    };
    let count = all.len();
    let steps = all[count.saturating_sub(last)..].to_vec();
    WfSteps { agent_id: agent_id.to_string(), count, steps, truncated }
}

/// The summary file without what the chat never shows (the script, prompts).
fn slim_summary(mut v: serde_json::Value) -> serde_json::Value {
    if let Some(o) = v.as_object_mut() {
        for k in ["script", "args", "logs", "result"] {
            o.remove(k);
        }
        if let Some(list) = o.get_mut("workflowProgress").and_then(|p| p.as_array_mut()) {
            for e in list {
                if let Some(e) = e.as_object_mut() {
                    e.remove("promptPreview");
                    if let Some(r) = e.get("resultPreview").and_then(|r| r.as_str()).map(|r| clip_str(r, 300)) {
                        e.insert("resultPreview".into(), r.into());
                    }
                }
            }
        }
    }
    v
}

fn read_workflow(wf_dir: &Path, summary_file: &Path, agents: &[String], last: usize) -> WorkflowState {
    let mut journal = vec![];
    if let Ok(t) = read_tail(&wf_dir.join("journal.jsonl"), 2 * 1024 * 1024) {
        for line in t.text.lines() {
            let Ok(mut v) = serde_json::from_str::<serde_json::Value>(line) else { continue };
            if v["type"] != "started" && v["type"] != "result" {
                continue;
            }
            // An agent's result: its final text, or `{status, summary}`. Only the start goes to the UI.
            match v.get_mut("result") {
                Some(serde_json::Value::String(s)) => *s = clip_str(s, 300),
                Some(serde_json::Value::Object(r)) => {
                    if let Some(s) = r.get("summary").and_then(|s| s.as_str()).map(|s| clip_str(s, 300)) {
                        r.insert("summary".into(), s.into());
                    }
                }
                _ => {}
            }
            if let Some(o) = v.as_object_mut() {
                o.retain(|k, _| matches!(k.as_str(), "type" | "agentId" | "label" | "phase" | "result"));
            }
            journal.push(v);
        }
    }
    let mut meta = HashMap::new();
    if let Ok(rd) = std::fs::read_dir(wf_dir) {
        for e in rd.flatten() {
            let p = e.path();
            let Some(name) = p.file_name().and_then(|s| s.to_str()) else { continue };
            let Some(agent) = name.strip_prefix("agent-").and_then(|s| s.strip_suffix(".meta.json")) else { continue };
            if let Some(v) = std::fs::read_to_string(&p).ok().and_then(|t| serde_json::from_str(&t).ok()) {
                meta.insert(agent.to_string(), v);
            }
        }
    }
    let summary = std::fs::read_to_string(summary_file)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .map(slim_summary);
    let steps = agents
        .iter()
        .filter(|a| is_agent_id(a))
        .take(16)
        .map(|a| agent_steps(wf_dir, a, 256 * 1024, last))
        .collect();
    WorkflowState { journal, meta, summary, steps }
}

/// A workflow run's state (for a resumed chat), plus the newest `last` steps
/// of the agents asked for (what they are doing now).
#[tauri::command]
pub async fn claude_workflow_read(
    cwd: String,
    id: String,
    run_id: String,
    agents: Vec<String>,
    last: usize,
) -> Result<WorkflowState, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let (dir, summary) = run_paths(&cwd, &id, &run_id)?;
        Ok(read_workflow(&dir, &summary, &agents, last.min(20)))
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Every step of one workflow agent (its newest 1000).
#[tauri::command]
pub async fn claude_workflow_steps(cwd: String, id: String, run_id: String, agent_id: String) -> Result<WfSteps, String> {
    tauri::async_runtime::spawn_blocking(move || {
        if !is_agent_id(&agent_id) {
            return Err("Bad agent id.".to_string());
        }
        let (dir, _) = run_paths(&cwd, &id, &run_id)?;
        Ok(agent_steps(&dir, &agent_id, 8 * 1024 * 1024, MAX_STEPS))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn later_titles_win_and_custom_beats_ai() {
        let text = r#"{"type":"ai-title","aiTitle":"Old"}
{"type":"user","message":{"role":"user","content":"hi"}}
{"type":"ai-title","aiTitle":"New"}
{"type":"custom-title","customTitle":"Mine"}
{"type":"last-prompt","lastPrompt":"do it"}"#;
        let (mut t, mut c, mut p) = (None, None, None);
        scan(text, &mut t, &mut c, &mut p);
        assert_eq!(t.as_deref(), Some("New"));
        assert_eq!(c.as_deref(), Some("Mine"));
        assert_eq!(p.as_deref(), Some("do it"));
    }

    #[test]
    fn first_prompt_skips_meta_and_tags() {
        let text = r#"{"type":"user","isMeta":true,"message":{"content":"meta"}}
{"type":"user","message":{"content":"<command-name>/x</command-name>"}}
{"type":"user","message":{"content":[{"type":"text","text":"real one"}]}}"#;
        assert_eq!(first_prompt(text).as_deref(), Some("real one"));
    }

    fn user(text: &str, branch: &str) -> String {
        serde_json::json!({ "type": "user", "gitBranch": branch, "message": { "role": "user", "content": text } }).to_string()
    }

    fn assistant(text: &str) -> String {
        serde_json::json!({ "type": "assistant", "gitBranch": "main", "message": { "content": [
            { "type": "text", "text": text },
            { "type": "tool_use", "id": "t1", "name": "Write", "input": { "content": "secret word zebra" } },
        ] } })
        .to_string()
    }

    #[test]
    fn detail_counts_typed_prompts_and_reads_on_from_where_it_stopped() {
        let d = std::env::temp_dir().join(format!("pd-hist-detail-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("s.jsonl");
        let lines = [
            r#"{"type":"user","isMeta":true,"message":{"content":"meta"}}"#.to_string(),
            user("<command-name>/model</command-name>", "main"),
            user("  fix the   login\nbutton ", "main"),
            r#"{"type":"user","gitBranch":"main","message":{"content":[{"type":"tool_result","tool_use_id":"t1","content":"ok"}]}}"#.to_string(),
            assistant("done"),
            user("[Request interrupted by user]", "main"),
            r#"{"type":"user","isSidechain":true,"message":{"content":"from a subagent"}}"#.to_string(),
            user("and now the tests", "feat/login"),
        ];
        std::fs::write(&f, lines.join("\n") + "\n").unwrap();
        let size = std::fs::metadata(&f).unwrap().len();
        let a = detail_of(&f, size);
        assert_eq!(a.count, 2, "typed prompts only");
        assert_eq!(a.first.as_deref(), Some("fix the login button"));
        assert_eq!(a.branch.as_deref(), Some("feat/login"), "the branch of the newest line");
        assert_eq!(a.upto, size);
        // Appended: only the new part is read; a half-written last line waits.
        let mut more = std::fs::read_to_string(&f).unwrap();
        more.push_str(&user("third", "feat/login"));
        more.push('\n');
        more.push_str("{\"type\":\"user\",\"mess");
        std::fs::write(&f, &more).unwrap();
        let size2 = std::fs::metadata(&f).unwrap().len();
        let b = detail_of(&f, size2);
        assert_eq!(b.count, 3);
        assert!(b.upto < size2, "the partial line is read next time");
        assert_eq!(b.first.as_deref(), Some("fix the login button"));
        // Rewritten shorter (not a transcript any more, but never wrong): read again from the start.
        std::fs::write(&f, user("only one", "") + "\n").unwrap();
        let c = detail_of(&f, std::fs::metadata(&f).unwrap().len());
        assert_eq!((c.count, c.first.as_deref(), c.branch.as_deref()), (1, Some("only one"), None));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_search_reads_what_was_said_not_json_keys_or_tool_input() {
        let d = std::env::temp_dir().join(format!("pd-hist-find-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("s.jsonl");
        std::fs::write(&f, [user("Why is the \"Build\" step red?", "main"), assistant("Because the Linker failed")].join("\n") + "\n").unwrap();
        let far = std::time::Instant::now() + std::time::Duration::from_secs(5);
        let says = |n: &str| {
            let lower = n.to_lowercase();
            let raw = serde_json::to_string(&lower).map(|s| s[1..s.len() - 1].to_string()).unwrap();
            transcript_says(&f, &lower, &raw, far)
        };
        assert!(says("linker"), "Claude's text, any case");
        assert!(says("\"build\" step"), "quotes in the needle match the escaped JSON");
        assert!(!says("message"), "a JSON key is not something said");
        assert!(!says("zebra"), "tool input is not searched");
        assert!(!says("nothing like this"));
        assert!(contains_ci("Ünïcødé TEXT", "ünïcødé"));
        assert!(contains_ci("abc", ""));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn pages_go_past_sixty_newest_first_and_continue_from_next() {
        // A folder of transcripts like ~/.claude/projects/<slug> (never the real one).
        let dir = std::env::temp_dir().join(format!("pd-hist-page-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dirs = [dir.clone()];
        // 70 sessions, the 3 newest share one second (ties go by id).
        let now = std::time::SystemTime::now();
        for n in 0..70u64 {
            let id = format!("00000000-0000-4000-8000-{n:012}");
            let p = dir.join(format!("{id}.jsonl"));
            let text = if n == 5 { user("needle in here", "main") } else { user(&format!("prompt {n}"), "main") };
            std::fs::write(&p, text + "\n").unwrap();
            let age = if n >= 67 { 0 } else { 1000 - n };
            std::fs::File::options().write(true).open(&p).unwrap().set_modified(now - std::time::Duration::from_secs(age)).unwrap();
        }
        let budget = std::time::Duration::from_secs(5);
        let first = history_page(&dirs, None, None, 60, budget);
        assert_eq!(first.rows.len(), 60);
        assert!(first.more);
        let ids: Vec<&str> = first.rows.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(&ids[..3], ["00000000-0000-4000-8000-000000000067", "00000000-0000-4000-8000-000000000068", "00000000-0000-4000-8000-000000000069"]);
        assert_eq!(first.rows[0].count, 1);
        assert_eq!(first.rows[0].branch.as_deref(), Some("main"));
        assert_eq!(first.rows[0].first_prompt.as_deref(), Some("prompt 67"));
        let next = first.next.clone().unwrap();
        let second = history_page(&dirs, None, Some((next["m"].as_u64().unwrap(), next["id"].as_str())), 60, budget);
        assert_eq!(second.rows.len(), 10);
        assert!(!second.more);
        let mut all: Vec<String> = first.rows.iter().chain(&second.rows).map(|r| r.id.clone()).collect();
        all.dedup();
        assert_eq!(all.len(), 70, "no row lost or repeated across pages");
        // A tie at the page edge: (m, id) continues inside the same second.
        let tie = history_page(&dirs, None, Some((first.rows[0].modified, Some(first.rows[0].id.as_str()))), 2, budget);
        assert_eq!(tie.rows.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(), &ids[1..3]);
        let found = history_page(&dirs, Some("NEEDLE"), None, 60, budget);
        assert_eq!(found.rows.len(), 1);
        assert_eq!(found.rows[0].id, "00000000-0000-4000-8000-000000000005");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ids_are_checked_before_touching_paths() {
        assert!(is_session_id("de9012c2-dbee-439e-b96c-52bf6e7efaf6"));
        assert!(!is_session_id("../../etc/passwd"));
        assert!(is_agent_id("a0358dec06395044e"));
        assert!(!is_agent_id("../x"));
    }

    #[test]
    fn tail_starts_on_a_line_boundary() {
        let dir = std::env::temp_dir().join(format!("pdhist-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("t.jsonl");
        std::fs::write(&f, "{\"a\":1}\n{\"b\":2}\n{\"c\":3}\n").unwrap();
        let t = read_tail(&f, 12).unwrap();
        assert!(t.truncated);
        assert_eq!(t.text, "{\"c\":3}\n");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn head_titles_never_replace_newer_tail_ones() {
        let head = r#"{"type":"ai-title","aiTitle":"Old"}
{"type":"last-prompt","lastPrompt":"first ask"}"#;
        let (mut title, mut custom, mut prompt) = (Some("New".to_string()), None, None);
        fill_from_head(head, &mut title, &mut custom, &mut prompt);
        assert_eq!(title.as_deref(), Some("New"), "older head title overwrote the tail's");
        assert_eq!(prompt.as_deref(), Some("first ask"), "empty field should be filled");
    }

    #[test]
    fn workflow_run_ids_are_checked() {
        assert!(is_run_id("wf_63c13c9d-c7b"));
        assert!(!is_run_id("63c13c9d"));
        assert!(!is_run_id("wf_../x"));
        assert!(!is_run_id("wf_"));
    }

    #[test]
    fn steps_use_the_description_once_per_call() {
        let text = r#"{"type":"assistant","message":{"content":[{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"sleep 4 && echo one","description":"Say one"}}]}}
{"type":"assistant","message":{"content":[{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"sleep 4 && echo one","description":"Say one"}}]}}
{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"t1","content":"one"}]}}
{"type":"assistant","message":{"content":[{"type":"text","text":"ok"},{"type":"tool_use","id":"t2","name":"Read","input":{"file_path":"/a/b/c.go"}}]}}
{"type":"assistant","message":{"content":[{"type":"tool_use","id":"t3","name":"Bash","input":{"command":"go test ./...\necho done"}}]}}"#;
        let s = steps_of(text);
        assert_eq!(
            s,
            vec![
                WfStep { tool: "Bash".into(), text: "Say one".into() },
                WfStep { tool: "Read".into(), text: "Read c.go".into() },
                WfStep { tool: "Bash".into(), text: "go test ./...".into() },
            ]
        );
    }

    #[test]
    fn a_workflow_folder_reads_back() {
        let dir = std::env::temp_dir().join(format!("pdwf-{}", std::process::id()));
        let wf = dir.join("wf_abc-123");
        std::fs::create_dir_all(&wf).unwrap();
        std::fs::write(
            wf.join("journal.jsonl"),
            "{\"type\":\"launched\"}\n{\"type\":\"started\",\"agentId\":\"a1\",\"label\":\"Echo:alpha\",\"phase\":\"Echo\"}\n{\"type\":\"result\",\"agentId\":\"a1\",\"result\":{\"status\":\"ok\",\"summary\":\"DONE\"}}\n{\"type\":\"started\",\"agentId\":\"a2\",\"label\":\"Check\",\"key\":\"v2:x\"}\n{\"type\":\"result\",\"agentId\":\"a2\",\"result\":\"OK\",\"toolsUsed\":[\"Bash\"]}\n",
        )
        .unwrap();
        std::fs::write(wf.join("agent-a1.meta.json"), "{\"agentType\":\"qa-engineer\",\"workflowPhase\":\"Echo\"}").unwrap();
        let mut lines = String::new();
        for n in 0..5 {
            lines.push_str(&format!(
                "{{\"type\":\"assistant\",\"message\":{{\"content\":[{{\"type\":\"tool_use\",\"id\":\"t{n}\",\"name\":\"Bash\",\"input\":{{\"command\":\"x\",\"description\":\"Step {n}\"}}}}]}}}}\n"
            ));
        }
        std::fs::write(wf.join("agent-a1.jsonl"), lines).unwrap();
        let summary = dir.join("wf_abc-123.json");
        std::fs::write(&summary, "{\"status\":\"completed\",\"script\":\"secret\",\"workflowProgress\":[{\"type\":\"workflow_agent\",\"promptPreview\":\"p\",\"resultPreview\":\"r\"}]}").unwrap();

        let st = read_workflow(&wf, &summary, &["a1".to_string(), "../x".to_string()], 3);
        assert_eq!(st.journal.len(), 4, "only started/result lines");
        assert_eq!(st.journal[3]["result"], "OK", "a plain-text result is kept");
        assert!(st.journal[3].get("toolsUsed").is_none() && st.journal[2].get("key").is_none(), "unused fields are dropped");
        assert_eq!(st.meta["a1"]["agentType"], "qa-engineer");
        let sm = st.summary.unwrap();
        assert_eq!(sm["status"], "completed");
        assert!(sm.get("script").is_none(), "the script is not passed on");
        assert!(sm["workflowProgress"][0].get("promptPreview").is_none());
        assert_eq!(st.steps.len(), 1, "a bad agent id is skipped");
        assert_eq!(st.steps[0].count, 5);
        let texts: Vec<_> = st.steps[0].steps.iter().map(|s| s.text.as_str()).collect();
        assert_eq!(texts, ["Step 2", "Step 3", "Step 4"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn title_of_reads_the_newest_title_and_none_before_one_exists() {
        let d = std::env::temp_dir().join(format!("pd-title-of-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("s.jsonl");
        std::fs::write(&f, "{\"type\":\"user\",\"message\":{\"content\":\"hi\"}}\n").unwrap();
        assert_eq!(title_of(&f), None);
        std::fs::write(
            &f,
            "{\"type\":\"ai-title\",\"aiTitle\":\"Go mutex explanation\"}\n{\"type\":\"ai-title\",\"aiTitle\":\"Newer\"}\n",
        )
        .unwrap();
        assert_eq!(title_of(&f).as_deref(), Some("Newer"));
        // a title the user set beats the summary
        let mut t = std::fs::read_to_string(&f).unwrap();
        t.push_str("{\"type\":\"custom-title\",\"customTitle\":\"Mine\"}\n");
        std::fs::write(&f, t).unwrap();
        assert_eq!(title_of(&f).as_deref(), Some("Mine"));
        assert_eq!(title_of(&d.join("missing.jsonl")), None);
        std::fs::remove_dir_all(&d).ok();
    }
}
