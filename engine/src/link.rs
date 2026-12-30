//! The connections between the computers of a group. A Member calls its Master,
//! so only the Master has a port, the one that phones use too (`port.rs`).
//!
//! What a Member's connection is for is the first thing it says:
//!
//! - `join`: a computer that has the code of the Master's pairing window.
//! - `member`: the one that says that it is online, for as long as it is there.
//! - `line`: for one client of the Master. The Master asks for it over the first
//!   one, and it carries what that client and the Member have for each other,
//!   as a connection of its own would. So one that is slow, or has much to
//!   carry, is in nobody's way.
//!
//! All are WebSocket messages in TLS, and both ends know the other's key
//! (`key.rs`). Requests go from the Master to a Member only: a Member that says
//! anything else than what is listed here is cut off.

pub mod master;
pub mod member;

use crate::outbox::{Outbox, Waiting};
use crate::ws::{Heard, Room};
use axum::extract::ws::Message as Line;
use futures_util::{Sink, SinkExt, StreamExt};
use serde_json::{json, Value};
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::mpsc;
use tokio_tungstenite::tungstenite::protocol::frame::coding::{Data, OpCode};
use tokio_tungstenite::tungstenite::protocol::frame::Frame;
use tokio_tungstenite::tungstenite::protocol::{Role, WebSocketConfig};
use tokio_tungstenite::tungstenite::{Bytes, Error, Message};
use tokio_tungstenite::WebSocketStream;

/// What is spoken here. A Master also understands the version before it.
const VERSION: u64 = 1;

/// How long the other end may take for its next step.
const ANSWERS_WITHIN: Duration = Duration::from_secs(10);
/// The Master says something this often, and hears an answer.
const PING_EVERY: Duration = Duration::from_secs(15);
/// Without a word for this long the other one is gone.
const GONE_AFTER: Duration = Duration::from_secs(45);

/// Of someone who is not known yet, and of what computers say to each other.
const SMALL: usize = 64 * 1024;
/// Of what a client and a Member have for each other: a picture for a chat.
const LARGE: usize = 32 << 20;
/// The most that is on its way at once. A connection keeps as much room as its
/// largest one took.
const FRAME: usize = 16 * 1024;

pub trait Io: AsyncRead + AsyncWrite + Unpin + Send {}
impl<S: AsyncRead + AsyncWrite + Unpin + Send> Io for S {}

/// A connection to another computer.
type Wire = WebSocketStream<Box<dyn Io>>;

/// `most`: the largest message that is taken.
async fn wire(stream: impl Io + 'static, role: Role, most: usize) -> Wire {
    let config = WebSocketConfig::default()
        // Kept for as long as the connection is there.
        .read_buffer_size(8 * 1024)
        .write_buffer_size(16 * 1024)
        .max_message_size(Some(most))
        .max_frame_size(Some(most));
    let stream: Box<dyn Io> = Box::new(stream);
    WebSocketStream::from_raw_socket(stream, role, Some(config)).await
}

/// `Err`: the other end is gone, or does not read.
async fn say(wire: &mut Wire, what: Value) -> Result<(), ()> {
    let sent = wire.send(Message::text(what.to_string()));
    match tokio::time::timeout(ANSWERS_WITHIN, sent).await {
        Ok(Ok(())) => Ok(()),
        _ => Err(()),
    }
}

/// The next thing that the other end says. `None`: it is gone, or said what is
/// not understood here.
async fn hear(wire: &mut Wire) -> Option<Value> {
    loop {
        match wire.next().await?.ok()? {
            Message::Text(text) => return serde_json::from_str(&text).ok(),
            Message::Ping(_) | Message::Pong(_) => {}
            _ => return None,
        }
    }
}

async fn hear_soon(wire: &mut Wire) -> Option<Value> {
    tokio::time::timeout(ANSWERS_WITHIN, hear(wire))
        .await
        .ok()?
}

/// Say the last thing, and see that it arrives.
async fn end(mut wire: Wire, what: Value) {
    if say(&mut wire, what).await.is_ok() {
        let close = async {
            let _ = wire.close(None).await;
            while let Some(Ok(_)) = wire.next().await {}
        };
        let _ = tokio::time::timeout(Duration::from_secs(2), close).await;
    }
}

/// Where the messages of a client's connection come from, here.
trait Source {
    async fn next(&mut self) -> Option<Line>;
}

impl Source for Waiting {
    async fn next(&mut self) -> Option<Line> {
        self.recv().await
    }
}

impl Source for mpsc::Receiver<Heard> {
    async fn next(&mut self) -> Option<Line> {
        self.recv().await?.0.ok()
    }
}

/// And where they go. `Err`: nobody takes them any more.
trait Drain {
    async fn take(&self, text: String) -> Result<(), ()>;
}

impl Drain for Outbox {
    async fn take(&self, text: String) -> Result<(), ()> {
        self.send(text).await
    }
}

impl Drain for mpsc::Sender<Heard> {
    async fn take(&self, text: String) -> Result<(), ()> {
        let line = Line::Text(text.into());
        self.send((Ok(line), Room::Little)).await.map_err(|_| ())
    }
}

/// Carry a client's connection to the other computer and back, until one end
/// goes. Neither way waits for the other: both computers may have more to say
/// than there is room for on the way.
async fn carry(wire: Wire, mut from: impl Source, to: impl Drain) {
    let (mut there, mut here) = wire.split();
    let out = async {
        while let Some(line) = from.next().await {
            let Line::Text(text) = line else { continue };
            if in_frames(&mut there, text.into()).await.is_err() {
                return;
            }
        }
        let _ = tokio::time::timeout(ANSWERS_WITHIN, there.close()).await;
    };
    let back = async {
        while let Some(Ok(message)) = here.next().await {
            match message {
                Message::Text(text) if to.take(text.to_string()).await.is_ok() => {}
                Message::Ping(_) | Message::Pong(_) => {}
                _ => return,
            }
        }
    };
    tokio::select! {
        () = out => {}
        () = back => {}
    }
}

/// Send a text without a second copy of all of it.
async fn in_frames(
    to: &mut (impl Sink<Message, Error = Error> + Unpin),
    mut text: Bytes,
) -> Result<(), Error> {
    let mut kind = Data::Text;
    while text.len() > FRAME {
        let frame = Frame::message(text.split_to(FRAME), OpCode::Data(kind), false);
        to.feed(Message::Frame(frame)).await?;
        kind = Data::Continue;
    }
    let last = Frame::message(text, OpCode::Data(kind), true);
    to.send(Message::Frame(last)).await
}

/// A number nobody can guess, in hexadecimal.
fn secret() -> String {
    format!("{:032x}", rand::random::<u128>())
}

fn hash(parts: &[&str]) -> [u8; 32] {
    let hash = ring::digest::digest(&ring::digest::SHA256, parts.join("\n").as_bytes());
    hash.as_ref().try_into().expect("32 bytes")
}

/// Says that a secret was chosen, without the secret.
fn sealed(whose: &str, secret: &str) -> String {
    hash(&["playdown seal", whose, secret])
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The six digits that both computers show before the person says yes. Someone
/// in between has another key at each side, and so other digits. Both sides
/// seal their secret before they see the other one, so nobody can try out keys
/// until the digits happen to be the same. `keys` are fingerprints; the
/// Master's comes first in both.
fn digits(code: &str, keys: [&str; 2], secrets: [&str; 2]) -> String {
    let [master, joins] = keys;
    let all = [
        "playdown group",
        code,
        master,
        joins,
        secrets[0],
        secrets[1],
    ];
    let [a, b, c, d, ..] = hash(&all);
    format!("{:06}", u32::from_be_bytes([a, b, c, d]) % 1_000_000)
}

/// Notices that this computer was asleep: the clocks that wait stand still
/// then, and nobody is at the other end any more.
struct Awake(std::time::SystemTime);

impl Awake {
    const LOOK_EVERY: Duration = Duration::from_secs(5);

    fn new() -> Awake {
        Awake(std::time::SystemTime::now())
    }

    /// To be asked every `LOOK_EVERY`.
    fn has_slept(&mut self) -> bool {
        let before = std::mem::replace(&mut self.0, std::time::SystemTime::now());
        let passed = self.0.duration_since(before).unwrap_or_default();
        passed > GONE_AFTER
    }
}

fn text<'a>(of: &'a Value, key: &str) -> &'a str {
    of[key].as_str().unwrap_or_default()
}

fn no(why: &str) -> Value {
    json!({ "no": why })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::outbox::outbox;

    #[test]
    fn whoever_is_in_between_shows_in_the_digits() {
        let same = |keys, secrets| digits("K7Q29XMF", keys, secrets);
        let shown = same(["master", "joins"], ["1", "2"]);
        assert_eq!(shown.len(), 6);
        assert_eq!(shown, same(["master", "joins"], ["1", "2"]));
        for (keys, secrets) in [
            (["between", "joins"], ["1", "2"]),
            (["master", "between"], ["1", "2"]),
            (["master", "joins"], ["3", "2"]),
            (["master", "joins"], ["1", "3"]),
        ] {
            assert_ne!(shown, same(keys, secrets));
        }
        // What one side has sealed is of no use as the seal of the other one.
        assert_ne!(sealed("master", "1"), sealed("joins", "1"));
        assert_ne!(secret(), secret());
    }

    /// Much more than there is room for on the way, in both directions at once.
    #[tokio::test]
    async fn neither_way_waits_for_the_other() {
        const MANY: usize = 400;
        let (near, far) = tokio::io::duplex(8 * 1024);
        let (near, far) = tokio::join!(
            wire(near, Role::Client, LARGE),
            wire(far, Role::Server, LARGE)
        );
        // Letters of three bytes: some are in two frames.
        let line = || "\u{2713}".repeat(20_000);
        let ((to_far, says), (hears, from_far)) = (mpsc::channel(256), outbox());
        let ((to_near, answers), (heard, from_near)) = (mpsc::channel(256), outbox());
        tokio::spawn(carry(near, says, hears));
        tokio::spawn(carry(far, answers, heard));
        let send = |to: mpsc::Sender<Heard>| async move {
            for _ in 0..MANY {
                let line = Ok(Line::Text(line().into()));
                to.send((line, Room::Little)).await.unwrap();
            }
            to
        };
        let read = |mut from: Waiting| async move {
            for _ in 0..MANY {
                assert_eq!(from.recv().await, Some(Line::Text(line().into())));
            }
            from
        };
        let sent = [tokio::spawn(send(to_far)), tokio::spawn(send(to_near))];
        // Neither client is quick.
        tokio::time::sleep(Duration::from_millis(50)).await;
        let read = async { tokio::join!(read(from_far), read(from_near)) };
        let read = tokio::time::timeout(Duration::from_secs(20), read).await;
        let (mut from_far, mut from_near) = read.expect("stuck");
        let [to_far, _to_near] = sent;
        let to_far = to_far.await.unwrap();
        // One end goes, and so does the other.
        drop(to_far);
        assert!(from_near.recv().await.is_none());
        assert!(from_far.recv().await.is_none());
    }
}
