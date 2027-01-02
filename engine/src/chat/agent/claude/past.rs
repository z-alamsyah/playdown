//! Conversations on disk: one file each, a line for every message, in a folder
//! for each project (`~/.claude/projects/...`).

use super::said::Reader;
use crate::chat::event::Said;
use crate::chat::talk::Talk;
use serde::de::{IgnoredAny, MapAccess, Visitor};
use serde::{Deserialize, Deserializer};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};

/// The ID of a line in short: a file may have a hundred thousand of them.
pub fn short(id: &str) -> u64 {
    let mut hash = DefaultHasher::new();
    id.hash(&mut hash);
    hash.finish()
}

/// What decides whether a line belongs to the conversation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Line {
    pub id: u64,
    parent: Option<u64>,
    is_message: bool,
}

/// `None`: it says something about the conversation, or is not whole.
pub fn line(json: &[u8]) -> Option<Line> {
    serde_json::from_slice::<Known>(json).ok()?.0
}

struct Known(Option<Line>);

impl<'de> Deserialize<'de> for Known {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Known, D::Error> {
        struct Keys;
        impl<'de> Visitor<'de> for Keys {
            type Value = Known;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("a line of a conversation")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Known, A::Error> {
                let (mut id, mut parent, mut before, mut is_message) = (None, None, None, false);
                while let Some(key) = map.next_key::<Cow<str>>()? {
                    let of = match key.as_ref() {
                        "uuid" => &mut id,
                        "parentUuid" => &mut parent,
                        "logicalParentUuid" => &mut before,
                        "type" => {
                            let kind = map.next_value::<Option<String>>()?;
                            let kind = kind.as_deref();
                            is_message = matches!(kind, Some("user" | "assistant" | "system"));
                            continue;
                        }
                        _ => {
                            map.next_value::<IgnoredAny>()?;
                            continue;
                        }
                    };
                    *of = map.next_value::<Option<String>>()?.as_deref().map(short);
                }
                Ok(Known(id.map(|id| Line {
                    id,
                    parent: parent.or(before),
                    is_message,
                })))
            }
        }
        from.deserialize_map(Keys)
    }
}

/// The messages of the conversation in their order. The file has every branch
/// that was ever begun; the one that counts leads back from its last message,
/// as Claude Code goes on with it.
pub fn in_order(lines: &[Option<Line>]) -> Vec<usize> {
    let known = || {
        let lines = lines.iter().enumerate();
        lines.filter_map(|(at, line)| Some((at, line.as_ref()?)))
    };
    let by_id: HashMap<u64, usize> = known().map(|(at, line)| (line.id, at)).collect();
    let messages: Vec<usize> = (known().filter(|(_, line)| line.is_message))
        .map(|(at, _)| at)
        .collect();
    let Some(last) = messages.last() else {
        return (0..lines.len()).collect();
    };
    let (mut chain, mut seen) = (Vec::new(), HashSet::new());
    let mut next = Some(*last);
    while let Some(at) = next {
        let Some(line) = lines[at].filter(|line| seen.insert(line.id)) else {
            break;
        };
        if line.is_message {
            chain.push(at);
        }
        next = line.parent.and_then(|id| by_id.get(&id)).copied();
    }
    chain.reverse();
    // It broke somewhere.
    if chain.len() * 2 < messages.len() {
        return messages;
    }
    chain
}

/// Shows a conversation, or as much of it as belongs to a fork. `order`: its
/// lines, and `read` has the text of one. `truncated`: they are not all of it.
pub fn load(
    talk: &mut Talk,
    order: &[usize],
    truncated: bool,
    mut read: impl FnMut(usize) -> Option<String>,
) {
    let until = talk.is_fork().map(|fork| fork.at.clone());
    let session = talk.session().map(str::to_string);
    let chat = &mut talk.chat;
    let cwd = chat.cwd().to_string();
    let reader = Reader::new(&cwd);
    chat.reads();
    for at in order {
        let Some(line) = read(*at) else {
            continue;
        };
        if let Some(said) = reader.past(&line) {
            chat.read(said, line.len());
        }
        let last = chat.turns.back().and_then(|turn| turn.last.as_ref());
        if until.is_some() && last == until.as_ref() {
            break;
        }
    }
    chat.was_read();
    chat.truncated = truncated;
    chat.session = session.filter(|_| until.is_none());
    // A fork is shown with the context of all of it, until it has its own.
    let context = |at: &usize| match reader.past(&read(*at)?)? {
        Said::Reply(reply) if reply.parent.is_none() => reply.context.filter(|n| *n > 0),
        _ => None,
    };
    if let Some(context) = order.iter().rev().find_map(context) {
        chat.context = context;
    }
}
