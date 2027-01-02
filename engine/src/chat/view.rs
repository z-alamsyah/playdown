//! The chats that one connection shows, and what it asks of them.
//!
//! As with terminals, nothing is lined up for a client: when it can take more it
//! gets what is different from what it has.

use super::ops::{self, Page, Paged, PART_BYTES};
use super::seen::{From, Seen, Window};
use super::shape;
use super::text::{Limits, LONG, SHORT};
use super::{gone, stale, Chat, Chats, Inner};
use crate::desk::off_the_loop;
use crate::outbox::{Answer, Held, ROOM};
use crate::remote::bridge::Hub;
use crate::remote::shape::{diff, first_of};
use crate::term::{now_ms, Took};
use crate::ws::Room;
use futures_util::FutureExt;
use serde_json::{json, Value};
use std::collections::{HashMap, VecDeque};
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use tokio::sync::{mpsc, Notify};
use tokio::task::JoinSet;
use tokio::time::Instant;

/// Chats that one connection shows at once. One more, and it begins anew.
const AT_ONCE: usize = 32;
/// Requests for older turns that wait.
const PAGES: usize = 8;
/// What else is being read for one connection.
const ERRANDS: usize = 16;
/// An answer that is larger waits for room (`outbox.rs`).
const LARGE: usize = 256 * 1024;
/// A request that only says what a client has, and one that only asks.
const SYNC: usize = 8 * 1024;
const QUESTION: usize = 4 * 1024;

/// What a client has of a turn.
struct Has {
    hash: String,
    /// How many of its first rows it lacks.
    cut: usize,
    /// Only of one it got from here.
    seen: Option<Arc<Seen>>,
}

struct View {
    of: Arc<Chat>,
    long: bool,
    /// It takes a chat in parts, and wants this many turns first.
    first: Option<u64>,
    has: HashMap<u64, Has>,
    /// It has had nothing yet since it asked for the chat.
    opening: bool,
    /// The look at the chat that it has.
    looks: u64,
    n: u64,
    /// The first turn of the window it has.
    offset: u64,
    /// In parts: it is told of turns from here on.
    floor: u64,
    meta: Arc<Value>,
    pending: Arc<Value>,
    commands: Option<u64>,
    pages: VecDeque<Page>,
}

type Made = (String, Page, Paged, Option<Held>);

/// Room for one large message.
enum Large {
    Waits(Pin<Box<dyn Future<Output = Option<Held>> + Send>>),
    Is(Option<Held>),
}

pub struct Views {
    hub: Arc<Hub>,
    /// The number of the connection.
    conn: u64,
    look_only: bool,
    long: bool,
    open: Vec<View>,
    news: Arc<Notify>,
    turn: usize,
    /// Only one thing at a time that is large, so that a client that does not read
    /// keeps little from the others. Of the chat with this ID it is what is new.
    large: Option<(String, Large)>,
    /// Or it is the next of the pages that it asked for, also of the chat with this ID.
    making: Option<(String, JoinSet<()>)>,
    made: (mpsc::UnboundedSender<Made>, mpsc::UnboundedReceiver<Made>),
    errands: JoinSet<()>,
}

impl Views {
    pub fn new(hub: Arc<Hub>, conn: u64, look_only: bool) -> Views {
        Views {
            hub,
            conn,
            look_only,
            long: false,
            open: Vec::new(),
            news: Arc::default(),
            turn: 0,
            large: None,
            making: None,
            made: mpsc::unbounded_channel(),
            errands: JoinSet::new(),
        }
    }

    /// How long the texts are in chats that it opens from now on.
    pub fn limits(&mut self, long: bool) {
        self.long = long;
    }

    pub fn is_long(&self) -> bool {
        self.long
    }

    /// `size`: of the request. `room`: what it takes of the room for large ones.
    pub fn take(
        &mut self,
        op: &str,
        req: &mut Value,
        size: usize,
        room: impl FnOnce() -> Room,
    ) -> Took {
        let reads = matches!(
            op,
            "ui_attach" | "ui_detach" | "ui_page" | "ui_pic" | "ui_steps" | "ui_history"
        );
        let writes = matches!(
            op,
            "ui_send"
                | "ui_allow"
                | "ui_deny"
                | "ui_interrupt"
                | "ui_mode"
                | "ui_model"
                | "ui_effort"
        );
        if !(reads || writes || op == "interrupt") || !self.hub.chats.are_all {
            return Took::No;
        }
        if op == "ui_history" {
            return self.history(req, size);
        }
        let id = req["id"].as_str().unwrap_or_default().to_string();
        let chat = self.hub.chats.get(&id);
        if op == "interrupt" {
            let Some(chat) = chat else {
                return Took::No;
            };
            if !self.look_only {
                chat.with(|talk, now| talk.stop(now));
            }
            return Took::Yes;
        }
        if writes && self.look_only {
            // The one that waits for an answer gets it before it comes here.
            return if op == "ui_send" { Took::No } else { Took::Yes };
        }
        let Some(chat) = chat else {
            self.not_there(op, &id, req);
            return Took::Yes;
        };
        match op {
            "ui_attach" => self.attach(chat, req, size),
            "ui_detach" => self.detach(&id),
            "ui_page" if size <= SYNC => self.page(&id, req),
            "ui_pic" if size <= QUESTION => self.picture(chat, req),
            "ui_steps" if size <= QUESTION => self.steps(chat, req),
            "ui_page" | "ui_pic" | "ui_steps" => {}
            "ui_send" => self.send(chat, req, room),
            _ => {
                let said = chat.with(|talk, now| ops::take(talk, &id, op, req, now));
                self.everyone(said);
            }
        }
        Took::Yes
    }

    fn everyone(&self, said: Option<Value>) {
        if let Some(said) = said {
            let _ = self.hub.events.send(said.to_string());
        }
    }

    fn not_there(&mut self, op: &str, id: &str, req: &Value) {
        match op {
            "ui_detach" => self.detach(id),
            "ui_send" => self.everyone(gone(id, req)),
            "ui_allow" | "ui_deny" => {
                let ask = ops::within(&req["req"], 128);
                self.everyone(ask.map(|ask| stale(id, ask)));
            }
            _ => {}
        }
    }

    fn attach(&mut self, chat: Arc<Chat>, req: &Value, size: usize) {
        // It says which turns it has already.
        let says = (req["v"].as_u64() == Some(2) || req.get("have").is_some()) && size <= SYNC;
        let mut pages = VecDeque::new();
        if let Some(at) = self.open.iter().position(|v| Arc::ptr_eq(&v.of, &chat)) {
            pages = self.open.remove(at).pages;
        } else if self.open.len() >= AT_ONCE {
            for view in self.open.drain(..) {
                view.of.unwatch(self.conn);
            }
        }
        chat.watch(self.conn, self.long, self.news.clone());
        let has = if says {
            ops::has(&req["have"])
        } else {
            HashMap::new()
        };
        self.open.push(View {
            of: chat,
            long: self.long,
            first: first_of(req).filter(|_| says),
            has: with_none_seen(has).collect(),
            opening: true,
            looks: 0,
            n: 0,
            offset: 0,
            floor: 0,
            meta: Arc::default(),
            pending: Arc::default(),
            commands: None,
            pages,
        });
        self.news.notify_one();
    }

    fn detach(&mut self, id: &str) {
        if let Some(at) = self.open.iter().position(|view| view.of.id == id) {
            self.open.remove(at).of.unwatch(self.conn);
        }
    }

    fn page(&mut self, id: &str, req: &Value) {
        let view = self.open.iter_mut().find(|view| view.of.id == id);
        let Some(view) = view.filter(|view| view.pages.len() < PAGES) else {
            return;
        };
        let Some(page) = view.of.read(|talk| ops::page(talk, req)) else {
            return;
        };
        if view.first.is_some() && !page.whole {
            view.has.extend(with_none_seen(ops::has(&req["have"])));
        }
        view.pages.push_back(page);
        self.news.notify_one();
    }

    fn send(&mut self, chat: Arc<Chat>, req: &mut Value, room: impl FnOnce() -> Room) {
        let sending = match chat.with(|talk, _| ops::sends(talk, &chat.id, req)) {
            Ok(sending) => sending,
            Err(no) => return self.everyone(no),
        };
        // From here on it is in line, whoever waits before it.
        let mut turn = Box::pin(chat.sending.clone().lock_owned());
        let its = (&mut turn).now_or_never();
        if sending.files.is_empty() && its.is_some() {
            let no = chat.with(|talk, now| ops::send(talk, &chat.id, sending, Vec::new(), now));
            return self.everyone(no);
        }
        let (hub, room) = (self.hub.clone(), room());
        // Also when the client is gone by then: it will ask what became of it.
        tokio::spawn(async move {
            let _its = match its {
                Some(its) => its,
                None => turn.await,
            };
            let uploads = hub.chats.uploads.clone();
            let saved = off_the_loop(move || {
                let mut sending = sending;
                let save = sending.files.iter_mut().map(|file| {
                    let saved = uploads.save(file);
                    file.data = String::new();
                    saved
                });
                let saved = save.collect();
                (sending, saved)
            });
            let saved = saved.await;
            drop(room);
            let Ok((sending, saved)) = saved else {
                return;
            };
            let no = if chat.is_closed() {
                sending.gone(&chat.id)
            } else {
                chat.with(|talk, now| ops::send(talk, &chat.id, sending, saved, now))
            };
            if let Some(no) = no {
                let _ = hub.events.send(no.to_string());
            }
        });
    }

    /// Do something that takes a while, and tell this client what came of it.
    fn errand(&mut self, answer: impl Future<Output = Option<Answer>> + Send + 'static) {
        while self.errands.try_join_next().is_some() {}
        if self.errands.len() >= ERRANDS {
            return;
        }
        let (hub, conn) = (self.hub.clone(), self.conn);
        self.errands.spawn(async move {
            if let Some(answer) = answer.await {
                hub.answer_when(conn, answer).await;
            }
        });
    }

    fn picture(&mut self, chat: Arc<Chat>, req: &Value) {
        let (key, nth) = (ops::within(&req["k"], 40), req["n"].as_u64());
        let (Some(key), Some(nth)) = (key.map(str::to_string), nth) else {
            return;
        };
        let hub = self.hub.clone();
        self.errand(async move {
            // As large as they become.
            let room = ROOM.wait(super::files::AS_IT_IS as u64).await;
            let (mime, data) = hub.chats.picture(&chat, &key, nth as usize).await?;
            let said = json!({ "ev": "ui_pic", "id": chat.id, "k": key, "n": nth, "mime": mime });
            let mut line = said.to_string();
            line.pop();
            line = line + r#","data":""# + &data + "\"}";
            Some(Answer::new(line, room))
        });
    }

    fn steps(&mut self, chat: Arc<Chat>, req: &Value) {
        let some = |key: &str, most| ops::within(&req[key], most).map(str::to_string);
        let (Some(tool), Some(agent)) = (some("tool", 128), some("agent", 64)) else {
            return;
        };
        let hub = self.hub.clone();
        self.errand(async move {
            let (count, steps) = hub.chats.steps(&chat, &tool, &agent).await?;
            let said = json!({
                "ev": "ui_steps", "id": chat.id, "tool": tool, "agent": agent,
                "count": count, "steps": steps,
            });
            Some(said.to_string().into())
        });
    }

    fn history(&mut self, req: &Value, size: usize) -> Took {
        let named = !req["cwd"].is_null();
        if size > QUESTION || named && self.look_only {
            // It is refused, or passed over, as ever.
            return Took::No;
        }
        let (hub, req) = (self.hub.clone(), req.clone());
        self.errand(async move { Some(super::history::answer(&hub, &req).await.into()) });
        Took::Yes
    }

    /// The next message for this client. Nothing is lost when it is not waited for
    /// to the end.
    pub async fn next(&mut self) -> Answer {
        loop {
            while let Ok(made) = self.made.1.try_recv() {
                if let Some(answer) = self.has_made(made) {
                    return answer;
                }
            }
            let mut soon = None;
            for step in 0..self.open.len() {
                let at = (self.turn + step) % self.open.len();
                let view = &mut self.open[at];
                let of = view.of.clone();
                let id = &of.id;
                let has_room = match &self.large {
                    Some((of, Large::Is(_))) => of == id,
                    _ => false,
                };
                match view.look(&self.hub.chats, has_room) {
                    Look::Say(line) => {
                        self.turn = at + 1;
                        let held = match self.large.take_if(|_| has_room) {
                            Some((_, Large::Is(held))) => held,
                            _ => None,
                        };
                        return Answer::new(line, held);
                    }
                    Look::Large(bytes) => {
                        if self.large.is_none() && self.making.is_none() {
                            let room = Box::pin(ROOM.wait(bytes as u64));
                            self.large = Some((id.clone(), Large::Waits(room)));
                        }
                    }
                    Look::Wait(until) => {
                        soon = Some(soon.map_or(until, |s: Instant| s.min(until)));
                    }
                    Look::Nothing => drop(self.large.take_if(|_| has_room)),
                }
            }
            self.open.retain(|view| !view.of.is_closed());
            let there = |id: &str| self.open.iter().any(|view| view.of.id == id);
            if self.large.as_ref().is_some_and(|(id, _)| !there(id)) {
                self.large = None;
            }
            if self.making.as_ref().is_some_and(|(id, _)| !there(id)) {
                self.making = None;
            }
            self.make();
            let wait = async {
                match soon {
                    Some(until) => tokio::time::sleep_until(until).await,
                    None => std::future::pending().await,
                }
            };
            let room = async {
                match &mut self.large {
                    Some((_, Large::Waits(room))) => room.await,
                    _ => std::future::pending().await,
                }
            };
            let mut has_room = None;
            tokio::select! {
                _ = self.news.notified() => {}
                _ = wait => {}
                room = room => has_room = Some(room),
                made = self.made.1.recv() => {
                    if let Some(answer) = made.and_then(|made| self.has_made(made)) {
                        return answer;
                    }
                }
            }
            if let (Some(room), Some((_, large))) = (has_room, &mut self.large) {
                *large = Large::Is(room);
            }
        }
    }

    /// Have the next of the pages that it asked for put together.
    fn make(&mut self) {
        if self.making.is_some() || self.large.is_some() {
            return;
        }
        let first = self.turn.min(self.open.len());
        let (before, after) = self.open.split_at_mut(first);
        let mut views = after.iter_mut().chain(before);
        let next = views.find_map(|view| Some((view.pages.pop_front()?, view)));
        let Some((page, view)) = next else {
            return;
        };
        let (parts, long) = (view.first.is_some(), view.long);
        let (chats, chat) = (self.hub.chats.clone(), view.of.clone());
        let (id, made) = (chat.id.clone(), self.made.0.clone());
        let mut making = JoinSet::new();
        making.spawn(async move {
            let (paged, held) = chats.page(&chat, &page, parts, limits(long)).await;
            let _ = made.send((chat.id.clone(), page, paged, held));
        });
        self.making = Some((id, making));
    }

    /// Older turns are ready.
    fn has_made(&mut self, (id, page, paged, held): Made) -> Option<Answer> {
        self.making.take_if(|(of, _)| *of == id);
        // The next one can be made, or what is new be sent.
        self.news.notify_one();
        let view = self.open.iter_mut().find(|view| view.of.id == id)?;
        for (ix, hash, cut) in paged.has {
            let has = Has {
                hash,
                cut,
                seen: None,
            };
            view.has.insert(ix, has);
        }
        // It is told when they change, too.
        if !view.opening && !page.whole && page.before >= view.floor {
            view.floor = view.floor.min(paged.from);
        }
        Some(Answer::new(paged.line, held))
    }
}

impl Drop for Views {
    fn drop(&mut self) {
        for view in &self.open {
            view.of.unwatch(self.conn);
        }
    }
}

fn with_none_seen(has: HashMap<u64, (String, usize)>) -> impl Iterator<Item = (u64, Has)> {
    has.into_iter().map(|(ix, (hash, cut))| {
        let seen = None;
        (ix, Has { hash, cut, seen })
    })
}

enum Look {
    Say(String),
    /// It is about so large: there has to be room first.
    Large(usize),
    Wait(Instant),
    Nothing,
}

pub fn limits(long: bool) -> &'static Limits {
    if long {
        &LONG
    } else {
        &SHORT
    }
}

/// A message, but for its end.
struct Line(String);

impl Line {
    fn begin(said: Value) -> Line {
        let mut line = said.to_string();
        line.pop();
        Line(line)
    }

    fn add(&mut self, key: &str, json: &str) {
        for part in [",\"", key, "\":", json] {
            self.0 += part;
        }
    }

    /// `bytes`: about how long all of them are together.
    fn list(&mut self, key: &str, all: impl Iterator<Item = Arc<str>>, bytes: usize) {
        self.0.reserve(bytes + bytes / 16 + 64);
        self.add(key, "[");
        for (nth, json) in all.enumerate() {
            if nth > 0 {
                self.0.push(',');
            }
            self.0 += &json;
        }
        self.0.push(']');
    }

    fn end(self) -> String {
        self.0 + "}"
    }
}

fn hashes<'a>(turns: impl Iterator<Item = &'a Arc<Seen>>) -> String {
    let hashes: Value = turns.map(|seen| json!([seen.ix, seen.hash])).collect();
    hashes.to_string()
}

impl View {
    fn look(&mut self, chats: &Arc<Chats>, has_room: bool) -> Look {
        let of = self.of.clone();
        let limits = limits(self.long);
        let mut inner = of.inner.lock().unwrap();
        let Inner {
            talk,
            version,
            windows,
            ..
        } = &mut *inner;
        let window = &mut windows[usize::from(self.long)];
        if let Some(until) = window.renew(talk, *version, limits, now_ms()) {
            return Look::Wait(until);
        }
        if self.looks == window.looks && !self.opening {
            return window.next().map_or(Look::Nothing, Look::Wait);
        }
        let bare = talk.chat.bare_picture(window.offset(), window.n).is_some();
        let from = From {
            model: &talk.chat,
            limits,
            now: window.now,
        };
        let look = match self.first {
            None => self.plain(window, from, has_room),
            Some(first) => self.parts(first, window, from, has_room),
        };
        let look = match look {
            Look::Large(bytes) => return Look::Large(bytes),
            Look::Nothing => window.next().map_or(Look::Nothing, Look::Wait),
            look => look,
        };
        self.looks = window.looks;
        self.opening = false;
        drop(inner);
        if bare {
            chats.draw(&of);
        }
        look
    }

    /// The commands, if the client has others.
    fn new_commands(&mut self, from: &From) -> Option<String> {
        let version = Some(from.model.commands_version);
        let is_new = self.commands != version;
        self.commands = version;
        is_new.then(|| shape::commands(from.model).to_string())
    }

    /// As it was before proto 10: everything from the first turn on that is new.
    fn plain(&mut self, window: &mut Window, from: From, has_room: bool) -> Look {
        let offset = window.offset();
        let has = |seen: &Arc<Seen>| (self.has.get(&seen.ix)).is_some_and(|h| h.hash == seen.hash);
        let at = if self.opening || self.offset == offset {
            let first = window.turns.iter().position(|seen| !has(seen));
            first.unwrap_or(window.turns.len())
        } else {
            // It counts from the first turn of the window.
            0
        };
        let news = at < window.turns.len() || self.n != window.n || self.offset != offset;
        let said = self.meta != window.meta || self.pending != window.pending;
        let commands = self.commands != Some(from.model.commands_version);
        if !(self.opening || news || said || commands) {
            return Look::Nothing;
        }
        let new = window.turns.iter().skip(at);
        let bytes: usize = new.map(|seen| seen.len(0)).sum();
        if bytes > LARGE && !has_room {
            return Look::Large(bytes);
        }
        let mut line = Line::begin(json!({
            "ev": "ui", "id": self.of.id, "offset": offset, "from": at, "n": window.n,
        }));
        line.add("meta", &window.meta.to_string());
        line.add("pending", &window.pending.to_string());
        if let Some(commands) = self.new_commands(&from) {
            line.add("cmds", &commands);
        }
        line.add("win", &hashes(window.turns.iter()));
        let turns = window.turns.clone();
        let turns = turns.iter().skip(at).map(|seen| window.json(from, seen, 0));
        line.list("turns", turns, bytes);
        let all = window.turns.iter();
        let all = all.map(|seen| (seen.ix, (seen.hash.clone(), 0)));
        self.has = with_none_seen(all.collect()).collect();
        (self.offset, self.n) = (offset, window.n);
        (self.meta, self.pending) = (window.meta.clone(), window.pending.clone());
        Look::Say(line.end())
    }

    /// Only what is new, and of a long turn only its end (`remote/shape.rs`).
    fn parts(&mut self, first: u64, window: &mut Window, from: From, has_room: bool) -> Look {
        /// What is sent of one turn.
        enum Part {
            Change(String),
            Whole(usize),
        }
        let start = window.n.saturating_sub(first);
        let floor = if self.opening {
            start
        } else {
            let start = start.max(window.offset());
            self.floor.min(start).min(window.n)
        };
        let (mut parts, mut bytes, mut low) = (Vec::new(), 0, floor);
        for seen in window.turns.iter().rev().take_while(|s| s.ix >= floor) {
            let has = self.has.get(&seen.ix);
            if has.is_some_and(|has| has.hash == seen.hash) {
                continue;
            }
            if self.opening && !parts.is_empty() && bytes >= PART_BYTES {
                low = seen.ix + 1;
                break;
            }
            let old = has.and_then(|has| has.seen.as_ref());
            // What is on its screen keeps its first row. Not in a first answer: a
            // turn that was short then may be very long by now.
            let cut = match has {
                Some(has) if (old.is_some() || !self.opening) && has.cut < seen.rows().max(1) => {
                    has.cut
                }
                _ => seen.cut(),
            };
            let old = old.filter(|_| has.is_some_and(|has| has.cut == cut));
            let whole = seen.len(cut);
            let change = old.and_then(|old| {
                let steps = from.change(old, seen, cut)?;
                let mut change = json!({
                    "ix": seen.ix, "h": seen.hash, "b": old.hash, "p": steps,
                });
                if cut > 0 {
                    // Only right for a client that lacks just as many rows.
                    change["c"] = cut.into();
                }
                Some(change.to_string()).filter(|change| change.len() < whole)
            });
            let part = match change {
                Some(change) => Part::Change(change),
                None => Part::Whole(cut),
            };
            bytes += match &part {
                Part::Change(change) => change.len(),
                Part::Whole(_) => whole,
            };
            parts.push((seen.clone(), cut, part));
        }
        if bytes > LARGE && !has_room {
            return Look::Large(bytes);
        }
        let mut news = self.opening || !parts.is_empty() || self.n != window.n;
        let mut line = Line::begin(json!({
            "ev": "ui", "id": self.of.id, "n": window.n, "part": true,
        }));
        if self.meta != window.meta {
            if self.meta.is_object() {
                let steps = Value::from(diff(&self.meta, &window.meta));
                line.add("mp", &steps.to_string());
            } else {
                line.add("meta", &window.meta.to_string());
            }
            self.meta = window.meta.clone();
            news = true;
        }
        if self.pending != window.pending {
            line.add("pending", &window.pending.to_string());
            self.pending = window.pending.clone();
            news = true;
        }
        if let Some(commands) = self.new_commands(&from) {
            line.add("cmds", &commands);
            news = true;
        }
        (self.floor, self.n) = (low, window.n);
        let offset = window.offset();
        self.has.retain(|ix, has| {
            // It does not change step by step anymore.
            has.seen.take_if(|_| *ix < offset);
            *ix < window.n
        });
        if !news {
            return Look::Nothing;
        }
        line.add("win", &hashes(window.turns.iter().filter(|s| s.ix >= low)));
        parts.reverse();
        let turns = parts.into_iter().map(|(seen, cut, part)| {
            let json = match part {
                Part::Change(change) => change.into(),
                Part::Whole(cut) => window.json(from, &seen, cut),
            };
            let has = Has {
                hash: seen.hash.clone(),
                cut,
                seen: Some(seen.clone()),
            };
            self.has.insert(seen.ix, has);
            json
        });
        line.list("turns", turns, bytes);
        Look::Say(line.end())
    }
}
