//! What clients are shown of the turns of a chat, without keeping all of it a
//! second time: of each turn its hash and how long its rows are, and of what
//! changes right now also what it was, so that only the difference is sent.

use super::model::{Model, Turn};
use super::shape;
use super::talk::Talk;
use super::text::Limits;
use crate::remote::shape::diff;
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::hash::{DefaultHasher, Hasher};
use std::sync::Arc;
use std::time::Duration;
use tokio::time::Instant;

/// The time between two looks at a chat.
const APART: Duration = Duration::from_millis(250);
/// The newest turns that a client gets by itself.
const TURNS: usize = 50;
/// Fewer when they are this long together.
const BYTES: usize = 2_000_000;
/// A turn that is longer is put together for each client anew.
const SHARED: usize = 256 * 1024;
/// In steps of this what has a clock changes (`el`).
const STEP: u64 = 5_000;

/// Of a turn that is longer than this an app that takes parts gets the last rows,
/// about so much of them.
const CUT_OVER: usize = 64 * 1024;
const CUT_KEEP: usize = 32 * 1024;

struct Part {
    hash: u64,
    len: u32,
    /// Only of what changed last.
    value: Option<Arc<Value>>,
}

impl Part {
    /// `before`: the same one at the last look.
    fn of(value: Value, before: Option<&Part>, live: bool, first_look: bool) -> Part {
        let json = value.to_string();
        let mut hash = DefaultHasher::new();
        hash.write(json.as_bytes());
        let hash = hash.finish();
        let is_new = before.is_none_or(|before| before.hash != hash);
        Part {
            hash,
            len: json.len() as u32,
            value: (live || is_new && !first_look).then(|| Arc::new(value)),
        }
    }
}

/// A turn at one moment.
pub struct Seen {
    pub ix: u64,
    pub hash: String,
    version: u64,
    /// The step in which it was looked at, if it has a clock.
    step: Option<u64>,
    head: Part,
    rows: Vec<Part>,
    /// It is one line instead (`div`).
    is_line: bool,
}

/// What turns are shaped from.
#[derive(Clone, Copy)]
pub struct From<'a> {
    pub model: &'a Model,
    pub limits: &'a Limits,
    pub now: u64,
}

impl From<'_> {
    pub fn look(&self, ix: u64, turn: &Turn, before: Option<&Seen>) -> Seen {
        let (head, has_rows) = shape::head(self.model, turn, self.limits);
        let (live, first) = (!turn.done, before.is_none());
        let head = Part::of(head.into(), before.map(|b| &b.head), live, first);
        let mut rows = Vec::new();
        if has_rows {
            let all = shape::shown(self.model, &turn.rows).count();
            for (n, row) in shape::shown(self.model, &turn.rows).enumerate() {
                let before = before.and_then(|before| before.rows.get(n));
                let row = shape::row(self.model, row, self.limits, self.now, 0);
                rows.push(Part::of(row, before, live && n + 1 == all, first));
            }
        }
        rows.shrink_to_fit();
        let mut hash = DefaultHasher::new();
        hash.write_u64(head.hash);
        rows.iter().for_each(|row| hash.write_u64(row.hash));
        Seen {
            ix,
            hash: format!("{:x}", hash.finish()),
            version: turn.version,
            step: shape::has_clock(self.model, &turn.rows).then_some(self.now / STEP),
            head,
            rows,
            is_line: !has_rows,
        }
    }

    /// The turn as JSON, without its first `cut` rows.
    pub fn json(&self, seen: &Seen, cut: usize) -> Option<String> {
        let turn = self.model.turn(seen.ix)?;
        Some(self.json_of(turn, seen, cut))
    }

    pub fn json_of(&self, turn: &Turn, seen: &Seen, cut: usize) -> String {
        let mut out = String::with_capacity(seen.len(cut) + 100);
        self.write(&mut out, turn, seen, cut);
        out
    }

    /// The same, at the end of `out`.
    pub fn write(&self, out: &mut String, turn: &Turn, seen: &Seen, cut: usize) {
        *out += &format!(r#"{{"h":"{}","ix":{},"#, seen.hash, seen.ix);
        if cut > 0 {
            *out += &format!(r#""cut":{cut},"#);
        }
        if !seen.is_line {
            *out += r#""rows":["#;
            for (n, row) in shape::shown(self.model, &turn.rows).enumerate().skip(cut) {
                if n > cut {
                    out.push(',');
                }
                *out += &shape::row(self.model, row, self.limits, self.now, 0).to_string();
            }
            *out += "],";
        }
        let head = Value::from(shape::head(self.model, turn, self.limits).0).to_string();
        *out += &head[1..];
    }

    /// The steps that make the turn of what it was (`remote/shape.rs`), for a client
    /// that lacks the first `cut` rows. `None`: that is not known, or not worth it.
    pub fn change(&self, old: &Seen, new: &Seen, cut: usize) -> Option<Vec<Value>> {
        let turn = self.model.turn(new.ix)?;
        if old.is_line != new.is_line || old.rows.len() > new.rows.len() {
            return None;
        }
        let mut steps = Vec::new();
        if old.head.hash != new.head.hash {
            let now = || Arc::new(shape::head(self.model, turn, self.limits).0.into());
            let now = new.head.value.clone().unwrap_or_else(now);
            steps = diff(old.head.value.as_ref()?, &now);
        }
        let mut rows = shape::shown(self.model, &turn.rows).enumerate();
        for (n, part) in new.rows.iter().enumerate().skip(cut) {
            let was = old.rows.get(n);
            if was.is_some_and(|was| was.hash == part.hash) {
                continue;
            }
            let now = match &part.value {
                Some(value) => value.clone(),
                None => {
                    let (_, row) = rows.find(|(at, _)| *at == n)?;
                    Arc::new(shape::row(self.model, row, self.limits, self.now, 0))
                }
            };
            match was.and_then(|was| was.value.as_ref()) {
                Some(was) => steps.extend(diff(was, &now).into_iter().map(|mut step| {
                    if let Some(path) = step[0].as_array_mut() {
                        path.splice(0..0, [json!("rows"), json!(n - cut)]);
                    }
                    step
                })),
                None => steps.push(json!([["rows", n - cut], 0, *now])),
            }
        }
        Some(steps)
    }
}

impl Seen {
    pub fn rows(&self) -> usize {
        self.rows.len()
    }

    /// About how long it is without its first `cut` rows.
    pub fn len(&self, cut: usize) -> usize {
        let rows = self.rows.iter().skip(cut);
        self.head.len as usize + rows.map(|row| row.len as usize + 1).sum::<usize>()
    }

    /// How many rows to leave out for an app that takes parts.
    pub fn cut(&self) -> usize {
        if self.len(0) - self.head.len as usize <= CUT_OVER {
            return 0;
        }
        let (mut from, mut kept) = (self.rows.len(), 0);
        while from > 0 {
            let row = self.rows[from - 1].len as usize;
            if from < self.rows.len() && kept + row > CUT_KEEP {
                break;
            }
            from -= 1;
            kept += row;
        }
        from
    }
}

/// The newest turns of a chat, for all clients with the same limits. They get
/// what is new of it a few times a second, however much Claude says.
#[derive(Default)]
pub struct Window {
    pub turns: VecDeque<Arc<Seen>>,
    /// How many turns the chat has.
    pub n: u64,
    pub meta: Arc<Value>,
    pub pending: Arc<Value>,
    /// Goes up with each look.
    pub looks: u64,
    /// When the last one was.
    looked: Option<Instant>,
    pub now: u64,
    /// The version of the chat that was looked at.
    version: u64,
    /// Something of it has a clock.
    clock: bool,
    /// The turn that was put together last: several clients want the same.
    last: Option<(String, usize, Arc<str>)>,
}

impl Window {
    pub fn look(&mut self, from: From) {
        let mut before = std::mem::take(&mut self.turns);
        let mut bytes = 0;
        for (at, turn) in from.model.turns.iter().enumerate().rev().take(TURNS) {
            if bytes >= BYTES {
                break;
            }
            let ix = (from.model.gone.len() + at) as u64;
            while before.back().is_some_and(|seen| seen.ix > ix) {
                before.pop_back();
            }
            let known = before.pop_back_if(|seen| seen.ix == ix);
            let same = |seen: &&Arc<Seen>| {
                let step = seen.step.is_none_or(|step| step == from.now / STEP);
                seen.version == turn.version && step
            };
            let seen = match known.as_ref().filter(same) {
                Some(seen) => seen.clone(),
                None => Arc::new(from.look(ix, turn, known.as_deref())),
            };
            bytes += seen.len(0);
            self.turns.push_front(seen);
        }
    }

    /// Have the chat as it is now. `Some`: not before then.
    pub fn renew(
        &mut self,
        talk: &Talk,
        version: u64,
        limits: &Limits,
        now: u64,
    ) -> Option<Instant> {
        let ticked = self.clock && self.now / STEP != now / STEP;
        if self.looks > 0 && self.version == version && !ticked {
            return None;
        }
        let at = Instant::now();
        let next = self.looked.map(|looked| looked + APART);
        if next.is_some_and(|next| next > at) {
            return next;
        }
        let model = &talk.chat;
        self.look(From { model, limits, now });
        self.meta = Arc::new(shape::meta(talk, now));
        let pending = talk.asks.iter();
        let pending = pending.map(|ask| shape::ask(ask, limits));
        self.pending = Arc::new(pending.collect());
        let clock = self.turns.iter().any(|seen| seen.step.is_some());
        (self.n, self.now, self.version) = (model.len(), now, version);
        (self.looks, self.looked) = (self.looks + 1, Some(at));
        self.clock = clock || !model.running.is_empty();
        None
    }

    /// When it has to be looked at although nothing happens.
    pub fn next(&self) -> Option<Instant> {
        let rest = STEP - self.now % STEP;
        let looked = self.looked.filter(|_| self.clock)?;
        Some(looked + Duration::from_millis(rest))
    }

    /// The number of its first turn.
    pub fn offset(&self) -> u64 {
        self.turns.front().map_or(self.n, |seen| seen.ix)
    }

    pub fn json(&mut self, from: From, seen: &Seen, cut: usize) -> Arc<str> {
        if let Some((hash, of, json)) = &self.last {
            if *hash == seen.hash && *of == cut {
                return json.clone();
            }
        }
        let json: Arc<str> = from.json(seen, cut).unwrap_or_default().into();
        if json.len() <= SHARED {
            self.last = Some((seen.hash.clone(), cut, json.clone()));
        }
        json
    }

    /// Nobody shows it with these limits anymore.
    pub fn forget(&mut self) {
        *self = Window::default();
    }
}
