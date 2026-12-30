//! The names that a person gave to conversations. A session has its name only as
//! long as it is open: with the name kept by the ID of the conversation, it is there
//! again when that is opened, and in the list of past ones.
//!
//! They are kept in `state.db`. The files of Claude Code are not written to.

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

/// The most that are kept. The oldest go first.
const MOST: usize = 2_000;

/// `name`: `None` for one that is gone.
#[derive(Debug, Clone, PartialEq)]
pub struct Named {
    pub conversation: String,
    pub name: Option<String>,
    /// When it got it, in Unix milliseconds.
    pub at: u64,
}

#[derive(Default)]
struct Inner {
    all: HashMap<String, (String, u64)>,
    /// Those that are not in `state.db` as they are here.
    unsaved: HashSet<String>,
}

#[derive(Default)]
pub struct Names(Mutex<Inner>);

impl Names {
    /// What was kept. What a person has said since counts more.
    pub fn take_in(&self, kept: Vec<Named>) {
        let mut inner = self.0.lock().unwrap();
        let inner = &mut *inner;
        for one in kept {
            if let (Some(name), false) = (one.name, inner.unsaved.contains(&one.conversation)) {
                let known = inner.all.entry(one.conversation);
                known.or_insert((name, one.at));
            }
        }
    }

    pub fn get(&self, conversation: &str) -> Option<String> {
        let inner = self.0.lock().unwrap();
        inner.all.get(conversation).map(|(name, _)| name.clone())
    }

    pub fn set(&self, conversation: &str, name: Option<&str>, now: u64) {
        let mut inner = self.0.lock().unwrap();
        let inner = &mut *inner;
        if inner.all.get(conversation).map(|(name, _)| name.as_str()) == name {
            return;
        }
        match name {
            Some(name) => inner.all.insert(conversation.into(), (name.into(), now)),
            None => inner.all.remove(conversation),
        };
        inner.unsaved.insert(conversation.into());
        if inner.all.len() > MOST {
            let oldest = inner.all.iter().min_by_key(|(_, (_, at))| *at);
            if let Some(oldest) = oldest.map(|(conversation, _)| conversation.clone()) {
                inner.all.remove(&oldest);
                inner.unsaved.insert(oldest);
            }
        }
    }

    /// What is still to be written.
    pub fn unsaved(&self) -> Vec<Named> {
        let inner = self.0.lock().unwrap();
        let one = |conversation: &String| {
            let named = inner.all.get(conversation);
            Named {
                conversation: conversation.clone(),
                name: named.map(|(name, _)| name.clone()),
                at: named.map_or(0, |(_, at)| *at),
            }
        };
        inner.unsaved.iter().map(one).collect()
    }

    /// These are written, unless they have changed since.
    pub fn saved(&self, written: &[Named]) {
        let mut inner = self.0.lock().unwrap();
        for one in written {
            let now = inner.all.get(&one.conversation).map(|(name, _)| name);
            if now == one.name.as_ref() {
                inner.unsaved.remove(&one.conversation);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(conversation: &str, name: Option<&str>, at: u64) -> Named {
        Named {
            conversation: conversation.into(),
            name: name.map(str::to_string),
            at,
        }
    }

    #[test]
    fn a_name_stays_until_it_is_taken_away_and_is_written_once() {
        let names = Names::default();
        names.set("a", None, 1);
        assert_eq!(names.unsaved(), [], "it never had one");
        names.set("a", Some("Mine"), 2);
        names.set("a", Some("Mine"), 3);
        let written = names.unsaved();
        assert_eq!(written, [named("a", Some("Mine"), 2)]);
        names.set("a", Some("Yours"), 4);
        names.saved(&written);
        assert_eq!(names.unsaved(), [named("a", Some("Yours"), 4)]);
        names.saved(&names.unsaved());
        assert_eq!(names.unsaved(), []);
        names.set("a", None, 5);
        assert_eq!(names.get("a"), None);

        // The file could only be read later on.
        names.set("b", Some("New"), 6);
        let kept = ["a", "b", "c"].map(|id| named(id, Some("Kept"), 1));
        names.take_in(kept.into());
        let all = ["a", "b", "c"].map(|id| names.get(id));
        assert_eq!(all, [None, Some("New".into()), Some("Kept".into())]);
        assert_eq!(names.unsaved().len(), 2);
    }

    #[test]
    fn the_oldest_go_when_there_are_too_many() {
        let names = Names::default();
        let kept = (0..MOST).map(|n| named(&n.to_string(), Some("x"), n as u64 + 1));
        names.take_in(kept.collect());
        names.set("new", Some("y"), MOST as u64 + 1);
        assert_eq!((names.get("0"), names.get("1")), (None, Some("x".into())));
        let mut unsaved = names.unsaved();
        unsaved.sort_by_key(|one| one.at);
        let new = named("new", Some("y"), MOST as u64 + 1);
        assert_eq!(unsaved, [named("0", None, 0), new]);
    }
}
