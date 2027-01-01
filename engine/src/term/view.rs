//! The terminals that one connection shows.
//!
//! Nothing is lined up for a client: when it can take more it gets what came
//! since the last time. One that is too far behind gets the terminal as it is
//! now (`scrollback`), as if it had just opened it.

use super::ring::KEPT;
use super::{Size, Terminal, Terminals};
use crate::remote::bridge::Hub;
use base64::engine::general_purpose::STANDARD as B64;
use base64::write::EncoderStringWriter;
use base64::Engine;
use serde_json::Value;
use std::io::Write;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::Notify;
use tokio::time::Instant;

/// How much of a terminal a phone or browser gets to begin with, as ever.
/// Playdown Desktop gets all there is.
const FOR_DEVICES: usize = 64 * 1024;
/// The most output in one message.
const PIECE: usize = 64 * 1024;
/// The same through a Master, which has some of them on their way for each of
/// its clients.
const PIECE_THROUGH: usize = 16 * 1024;
/// The time between two messages of one terminal: a program that writes a
/// screen in a hundred small steps makes a few of them.
const APART: Duration = Duration::from_millis(5);
/// Terminals that one connection shows at once. One more, and it begins anew.
const AT_ONCE: usize = 64;

struct View {
    of: Arc<Terminal>,
    /// Up to where the client has it.
    at: u64,
    /// It gets a replay next. `Some(..)`: what it said about `redraw`.
    replay: Option<Option<bool>>,
    sent: Option<Instant>,
}

pub struct Views {
    hub: Arc<Hub>,
    conn: u64,
    /// The name of the device. `None`: a program on this computer.
    device: Option<String>,
    look_only: bool,
    replay: usize,
    piece: usize,
    open: Vec<View>,
    news: Arc<Notify>,
    /// Whose turn it is, so that a busy one does not keep out the others.
    turn: usize,
}

/// What came of a request.
#[derive(Debug, PartialEq)]
pub enum Took {
    /// Not about a terminal of the engine.
    No,
    Yes,
    /// And this is the answer.
    Say(String),
}

const WRITE_FAILED: &str = r#"{"ev":"error","msg":"write failed"}"#;

impl Views {
    pub fn new(hub: Arc<Hub>, device: Option<String>, look_only: bool) -> Views {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Views {
            hub,
            conn: NEXT.fetch_add(1, Ordering::Relaxed),
            replay: if device.is_none() { KEPT } else { FOR_DEVICES },
            piece: PIECE,
            device,
            look_only,
            open: Vec::new(),
            news: Arc::new(Notify::new()),
            turn: 0,
        }
    }

    /// This connection is for a client of the Master: its Desktop, or a device.
    pub fn go_through_a_master(&mut self, desktop: bool) {
        self.piece = PIECE_THROUGH;
        if desktop {
            self.replay = KEPT;
        }
    }

    fn terminals(&self) -> &Terminals {
        &self.hub.terminals
    }

    pub fn take(&mut self, op: &str, req: &Value) -> Took {
        if !matches!(op, "attach" | "detach" | "input" | "resize" | "interrupt") {
            return Took::No;
        }
        let id = req["id"].as_str().unwrap_or_default();
        let Some(terminal) = self.terminals().get(id) else {
            return self.not_there(op, id);
        };
        match op {
            "attach" => self.attach(terminal, req["redraw"].as_bool()),
            "detach" => self.detach(id),
            // From here on it changes something on the computer.
            _ if self.look_only => {}
            "input" => {
                let data = req["data"].as_str().map(|data| B64.decode(data));
                if let Some(Ok(data)) = data {
                    if terminal.type_in(data).is_err() {
                        return Took::Say(WRITE_FAILED.into());
                    }
                }
            }
            "resize" => {
                if let (Some(cols), Some(rows)) = (req["cols"].as_u64(), req["rows"].as_u64()) {
                    terminal.resize(Size::new(cols, rows));
                    self.holds(&terminal);
                }
            }
            _ => {
                if terminal.type_in(b"\x03".to_vec()).is_err() {
                    return Took::Say(r#"{"ev":"error","msg":"interrupt failed"}"#.into());
                }
            }
        }
        Took::Yes
    }

    fn not_there(&mut self, op: &str, id: &str) -> Took {
        // A terminal of the demo, or a chat.
        if !self.terminals().are_all() || op == "interrupt" {
            return Took::No;
        }
        match op {
            "attach" => Took::Say(message("scrollback", id, &[]) + "}"),
            "input" if !self.look_only => Took::Say(WRITE_FAILED.into()),
            _ => Took::Yes,
        }
    }

    fn attach(&mut self, terminal: Arc<Terminal>, redraw: Option<bool>) {
        let known = self.open.iter_mut().find(|v| Arc::ptr_eq(&v.of, &terminal));
        if let Some(view) = known {
            view.replay = Some(redraw);
        } else {
            if self.open.len() >= AT_ONCE {
                self.let_go_of_all();
            }
            terminal.watch(self.conn, self.news.clone());
            self.open.push(View {
                of: terminal,
                at: 0,
                replay: Some(redraw),
                sent: None,
            });
        }
        self.news.notify_one();
    }

    fn detach(&mut self, id: &str) {
        if let Some(at) = self.open.iter().position(|view| view.of.id == id) {
            let view = self.open.remove(at);
            self.let_go(&view.of);
        }
    }

    fn let_go(&self, terminal: &Terminal) {
        terminal.unwatch(self.conn);
        if terminal.let_go(self.conn) {
            self.hub.term_owner(&terminal.id, None);
        }
    }

    fn let_go_of_all(&mut self) {
        for view in std::mem::take(&mut self.open) {
            self.let_go(&view.of);
        }
    }

    /// The terminal has its size from this connection now. The last one to say
    /// a size has it; a device holds one terminal at a time.
    fn holds(&self, terminal: &Arc<Terminal>) {
        let Some(device) = &self.device else {
            if terminal.held_by(None) {
                self.hub.term_owner(&terminal.id, None);
            }
            return;
        };
        for other in self.terminals().all() {
            if !Arc::ptr_eq(&other, terminal) && other.let_go(self.conn) {
                self.hub.term_owner(&other.id, None);
            }
        }
        if terminal.held_by(Some((self.conn, device.clone()))) {
            self.hub.term_owner(&terminal.id, Some(device));
        }
    }

    /// The next message for this client. Nothing is lost when it is not waited
    /// for to the end.
    pub async fn next(&mut self) -> String {
        loop {
            let mut soon = None;
            for step in 0..self.open.len() {
                let at = (self.turn + step) % self.open.len();
                match self.open[at].look(self.replay, self.piece) {
                    Look::Say(line) => {
                        self.turn = at + 1;
                        return line;
                    }
                    Look::Wait(until) => {
                        soon = Some(soon.map_or(until, |s: Instant| s.min(until)));
                    }
                    Look::Nothing => {}
                }
            }
            // The client has all of those that are closed.
            self.open.retain(|view| !view.of.is_closed());
            let wait = async {
                match soon {
                    Some(until) => tokio::time::sleep_until(until).await,
                    None => std::future::pending().await,
                }
            };
            tokio::select! {
                _ = self.news.notified() => {}
                _ = wait => {}
            }
        }
    }
}

impl Drop for Views {
    fn drop(&mut self) {
        self.let_go_of_all();
        // One it gave a size without showing it.
        for terminal in self.terminals().all() {
            if terminal.let_go(self.conn) {
                self.hub.term_owner(&terminal.id, None);
            }
        }
    }
}

enum Look {
    Say(String),
    Wait(Instant),
    Nothing,
}

impl View {
    fn look(&mut self, most: usize, piece: usize) -> Look {
        if let Some(redraw) = self.replay.take() {
            return Look::Say(self.whole(most, redraw));
        }
        let end = self.of.end();
        if end == self.at {
            return Look::Nothing;
        }
        let now = Instant::now();
        if let Some(until) = self.sent.map(|sent| sent + APART).filter(|t| *t > now) {
            if !self.of.is_closed() {
                return Look::Wait(until);
            }
        }
        self.sent = Some(now);
        Look::Say(match self.of.after(self.at, piece) {
            Some(data) => {
                self.at += data.len() as u64;
                message("output", &self.of.id, &[&data]) + "}"
            }
            None => self.whole(most, None),
        })
    }

    /// The terminal as it is now. A program that has the whole screen is asked
    /// to draw it again: what it drew first is long gone, and the end of the
    /// replay leaves an empty screen.
    fn whole(&mut self, most: usize, redraw: Option<bool>) -> String {
        let (mut line, end, full_screen) = self
            .of
            .replay(most, |data| message("scrollback", &self.of.id, &data));
        self.at = end;
        self.sent = Some(Instant::now());
        let redraw = redraw.unwrap_or(full_screen) && self.of.redraw();
        line += if redraw { r#","redraw":true}"# } else { "}" };
        line
    }
}

/// `{"ev","id","data"`, without a second copy of all the data on the way.
fn message(ev: &str, id: &str, data: &[&[u8]]) -> String {
    let id = Value::from(id).to_string();
    let len: usize = data.iter().map(|part| part.len()).sum();
    let mut line = String::with_capacity(len.div_ceil(3) * 4 + id.len() + 60);
    line += r#"{"ev":""#;
    line += ev;
    line += r#"","id":"#;
    line += &id;
    line += r#","data":""#;
    let mut to = EncoderStringWriter::from_consumer(&mut line, &B64);
    for part in data {
        to.write_all(part).expect("a String takes all");
    }
    to.into_inner();
    line += "\"";
    line
}
