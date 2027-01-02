//! What a client asks of one chat (`ui_...`, CONTRACT.md, K4). It comes over
//! the network: whatever is not as it should be is passed over.

use super::model::{Picture, Turn, Whole};
use super::seen::From;
use super::talk::{Message, Talk};
use super::tools::text;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::PathBuf;

/// Files with one message.
const FILES: usize = 6;
/// Each of them, in base64.
const FILE: usize = 8_000_000;
const MESSAGE: usize = 64_000;
/// Turns in one page.
const PAGE: u64 = 100;
/// A page has no more turns once it is this long.
pub const PAGE_BYTES: usize = 2_000_000;
/// The same for an app that takes parts, and for its first answer.
pub const PART_BYTES: usize = 300 * 1024;

/// Claude can look at those. Any other file is only named.
pub fn is_picture(mime: &str) -> bool {
    matches!(
        mime,
        "image/jpeg" | "image/png" | "image/gif" | "image/webp"
    )
}

/// A text of a client, no longer than that.
pub fn within(value: &Value, most: usize) -> Option<&str> {
    let text = value.as_str()?;
    (text.len() <= most || text.encode_utf16().count() <= most).then_some(text)
}

/// The client's own ID of a message. `Err`: it has one that is not valid, so
/// it is not sent at all: it could not be told from a second attempt.
pub fn cid_of(value: &Value) -> Result<Option<&str>, ()> {
    let good = |c: u8| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'_' | b':' | b'-');
    match value {
        Value::Null => Ok(None),
        Value::String(cid) if (1..=64).contains(&cid.len()) && cid.bytes().all(good) => {
            Ok(Some(cid))
        }
        _ => Err(()),
    }
}

/// A file that came with a message, as it was sent.
pub struct Attached {
    pub name: String,
    pub mime: String,
    pub data: String,
}

/// They are taken out, so that they are not in memory twice.
fn attached(files: &mut Value) -> Vec<Attached> {
    let base64 = |data: &str| {
        let bare = data.trim_end_matches('=');
        let good = |c: u8| c.is_ascii_alphanumeric() || matches!(c, b'+' | b'/');
        !bare.is_empty() && data.len() - bare.len() <= 2 && bare.bytes().all(good)
    };
    let one = |file: &mut Value| {
        let mut some = |key: &str, most: usize| {
            within(&file[key], most)?;
            match file[key].take() {
                Value::String(text) => Some(text),
                _ => None,
            }
        };
        Some(Attached {
            name: some("name", 200)?,
            mime: some("mime", 100)?,
            data: some("data", FILE)?,
        })
    };
    let files = files.as_array_mut().into_iter().flatten().take(FILES);
    files
        .filter_map(one)
        .filter(|file| base64(&file.data))
        .collect()
}

/// A message on its way: its files are not saved yet.
pub struct Sending {
    text: String,
    cid: Option<String>,
    /// It may wait for the end of the turn.
    waits: bool,
    pub files: Vec<Attached>,
}

impl Sending {
    /// The answer when the chat was closed meanwhile.
    pub fn gone(&self, id: &str) -> Option<Value> {
        not_sent(id, self.cid.as_deref(), "gone")
    }
}

/// `Err`: it is not sent, and that is the answer, if there is one.
pub fn sends(talk: &mut Talk, id: &str, req: &mut Value) -> Result<Sending, Option<Value>> {
    let files = attached(&mut req["files"]);
    let cid = cid_of(&req["cid"]).map_err(|()| None)?;
    // The same once more, after the connection was lost.
    if cid.is_some_and(|cid| talk.has_sent(cid)) {
        return Err(None);
    }
    let text = within(&req["text"], MESSAGE).unwrap_or_default().trim();
    if text.is_empty() && files.is_empty() {
        return Err(not_sent(id, cid, "empty"));
    }
    let waits = req["queue"] == true;
    if let Some(why) = is_taken(talk, waits) {
        return Err(not_sent(id, cid, why));
    }
    if let Some(cid) = cid {
        talk.sends(cid);
    }
    Ok(Sending {
        text: text.into(),
        cid: cid.map(str::to_string),
        waits,
        files,
    })
}

/// `waits`: that is only so when another message waits already.
fn is_taken(talk: &Talk, waits: bool) -> Option<&'static str> {
    let why = talk.is_taken()?;
    if !waits {
        return Some(why);
    }
    talk.queued().map(|_| "queued")
}

/// `chat_unqueue`. Pictures are not sent back.
pub fn taken_back(message: Message) -> Value {
    let mut said = json!({ "text": message.text });
    if let Some(cid) = message.cid {
        said["cid"] = cid.into();
    }
    if !message.pictures.is_empty() {
        said["pictures"] = message.pictures.len().into();
    }
    said
}

/// `saved`: where each of its files is now. One that could not be saved is left
/// out. The answer, when it is not sent after all.
pub fn send(
    talk: &mut Talk,
    id: &str,
    sending: Sending,
    saved: Vec<Option<PathBuf>>,
    now: u64,
) -> Option<Value> {
    let Sending {
        text,
        cid,
        waits,
        files,
    } = sending;
    let (mut pictures, mut paths) = (Vec::new(), Vec::new());
    for (file, path) in files.iter().zip(saved) {
        let Some(path) = path else {
            continue;
        };
        if is_picture(&file.mime) {
            pictures.push(Picture {
                mime: file.mime.clone(),
                whole: Whole::File(path),
                small: None,
            });
        } else {
            paths.push(path.to_string_lossy().into_owned());
        }
    }
    let text = with_files(&text, &paths);
    let why = if text.trim().is_empty() && pictures.is_empty() {
        Some("empty")
    } else {
        // Files take time to save.
        is_taken(talk, waits)
    };
    if let Some(why) = why {
        if let Some(cid) = &cid {
            talk.did_not_send(cid);
        }
        return not_sent(id, cid.as_deref(), why);
    }
    let message = Message {
        text,
        pictures,
        cid,
    };
    if waits {
        talk.queue(message, now);
    } else {
        talk.send(message, now);
    }
    None
}

/// Claude reads them where they are.
pub fn with_files(text: &str, paths: &[String]) -> String {
    let many = match paths {
        [] => return text.into(),
        [_] => "",
        _ => "s",
    };
    let between = if text.is_empty() { "" } else { "\n\n" };
    format!("{text}{between}Attached file{many}: {}", paths.join(", "))
}

pub fn not_sent(id: &str, cid: Option<&str>, why: &str) -> Option<Value> {
    let cid = cid?;
    Some(json!({ "ev": "ui_ack", "id": id, "cid": cid, "ok": false, "why": why }))
}

/// Everything that needs no file. The answer goes to every client: one that
/// answers from its list of sessions does not show the chat.
pub fn take(talk: &mut Talk, id: &str, op: &str, req: &Value, now: u64) -> Option<Value> {
    match op {
        "ui_allow" | "ui_deny" => {
            let ask = within(&req["req"], 128)?;
            let done = if op == "ui_allow" {
                let mode = req["mode"].as_str();
                let mode = mode.filter(|mode| talk.chat.has_mode(mode));
                talk.allow(
                    ask,
                    req["always"] == true,
                    mode,
                    answers(&req["answers"]),
                    now,
                )
            } else {
                talk.deny(ask, within(&req["message"], 2_000).unwrap_or_default(), now)
            };
            let mut said = json!({ "ev": "ui_answer", "id": id, "req": ask, "ok": done });
            if !done {
                // It was answered already, or never asked.
                said["why"] = "stale".into();
            }
            return Some(said);
        }
        "ui_interrupt" => talk.stop(now),
        "ui_mode" => {
            let mode = req["mode"].as_str();
            if let Some(mode) = mode.filter(|mode| talk.chat.has_mode(mode)) {
                talk.set_mode(mode, now);
            }
        }
        "ui_model" => {
            if let Some(model) = req["model"]
                .as_str()
                .filter(|model| (talk.chat.who.is_model)(model))
            {
                talk.set_model(Some(model).filter(|model| *model != "default"), now);
            }
        }
        "ui_effort" => match text(&req["level"]) {
            "ultracode" => talk.set_ultracode(req["on"] == true, now),
            "auto" => talk.set_effort(None, now),
            level if talk.chat.has_level(level) => talk.set_effort(Some(level), now),
            _ => {}
        },
        _ => {}
    }
    None
}

fn answers(said: &Value) -> Option<Value> {
    let good = said.as_object()?.iter().filter(|(question, answer)| {
        within(answer, 2_000).is_some() && question.encode_utf16().count() <= 500
    });
    let good: serde_json::Map<String, Value> = good.map(|(q, a)| (q.clone(), a.clone())).collect();
    (!good.is_empty()).then(|| good.into())
}

/// `[[ix, h, cut?], ..]`: turns that a client has, and how many rows it lacks of
/// each.
pub fn has(said: &Value) -> HashMap<u64, (String, usize)> {
    let pairs = said.as_array().into_iter().flatten().take(100);
    let pairs = pairs.filter_map(|pair| {
        let hash = pair[1].as_str().filter(|hash| hash.len() <= 16)?;
        let cut = pair[2].as_u64().unwrap_or(0) as usize;
        Some((pair[0].as_u64()?, (hash.into(), cut)))
    });
    pairs.collect()
}

/// What a client wants of the turns before `before`, when it scrolls back.
pub struct Page {
    pub before: u64,
    pub from: u64,
    pub until: u64,
    has: HashMap<u64, (String, usize)>,
    /// It takes long turns in part, but now it wants all of this one.
    pub whole: bool,
}

pub fn page(talk: &Talk, req: &Value) -> Option<Page> {
    let before = req["before"].as_u64()?;
    let many = req["n"].as_i64().unwrap_or(50).clamp(1, PAGE as i64) as u64;
    let until = before.min(talk.chat.len());
    Some(Page {
        before,
        from: until.saturating_sub(many),
        until,
        has: has(&req["have"]),
        whole: req["whole"] == true,
    })
}

/// The answer, and what the client has with it.
pub struct Paged {
    pub line: String,
    pub from: u64,
    pub has: Vec<(u64, String, usize)>,
}

impl Page {
    /// `find`: one of the turns, and what it is shaped from. The newest ones go
    /// first when there is no room for all; the client asks again from the first
    /// one it got. `parts`: it takes long turns in part.
    pub fn said<'a>(
        &self,
        id: &str,
        n: u64,
        parts: bool,
        find: impl Fn(u64) -> Option<(From<'a>, &'a Turn)>,
    ) -> Paged {
        let most = if parts { PART_BYTES } else { PAGE_BYTES };
        let (mut turns, mut bytes, mut from) = (Vec::new(), 0, self.until);
        let mut has = Vec::new();
        // First how long they are, then all of them at once into the answer.
        for ix in (self.from..self.until).rev() {
            if !turns.is_empty() && bytes >= most {
                break;
            }
            let Some((of, turn)) = find(ix) else {
                break;
            };
            from = ix;
            let seen = of.look(ix, turn, None);
            if let Some((hash, cut)) = self.has.get(&ix).filter(|(hash, _)| *hash == seen.hash) {
                has.push((ix, hash.clone(), *cut));
                continue;
            }
            let cut = if parts && !self.whole { seen.cut() } else { 0 };
            bytes += seen.len(cut);
            has.push((ix, seen.hash.clone(), cut));
            turns.push((of, turn, seen, cut));
        }
        let (id, before) = (Value::from(id), self.before);
        let mut line = String::with_capacity(bytes + bytes / 16 + 512);
        line += &format!(
            r#"{{"ev":"ui_page","id":{id},"before":{before},"from":{from},"n":{n},"turns":["#
        );
        for (nth, (of, turn, seen, cut)) in turns.iter().rev().enumerate() {
            if nth > 0 {
                line.push(',');
            }
            of.write(&mut line, turn, seen, *cut);
        }
        line.push(']');
        if parts && self.whole {
            line += r#","whole":true"#;
        }
        line.push('}');
        Paged { line, from, has }
    }
}
