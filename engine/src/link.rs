//! The connections between the computers of a group. A Member calls its Master,
//! so only the Master has a port, the one that phones use too (`port.rs`).
//!
//! What a Member's connection is for is the first thing it says:
//!
//! - `join`: a computer that has the code of the Master's pairing window.
//! - `member`: the one that says that it is online, for as long as it is there.
//! - `line`: for one client of the Master. The Master asks for it over the first
//!   one, and it carries what that client and the Member have for each other,
//!   as a connection of its own would. Another one is only for the client's
//!   commands for files, and one more for each file that it downloads. So one
//!   that is slow, or has much to carry, is in nobody's way.
//!
//! All are WebSocket messages in TLS, and both ends know the other's key
//! (`key.rs`). Requests go from the Master to a Member only: a Member that says
//! anything else than what is listed here is cut off.

mod fetch;
pub mod master;
pub mod member;

use crate::outbox::{Answer, Held, Outbox, Turn, Waiting};
use crate::ws::{Heard, Room};
use axum::extract::ws::Message as Line;
use futures_util::{Sink, SinkExt, StreamExt};
use serde_json::{json, Value};
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::mpsc;
use tokio_tungstenite::tungstenite::protocol::{Role, WebSocketConfig};
use tokio_tungstenite::tungstenite::{Bytes, Error, Message, Utf8Bytes};
use tokio_tungstenite::WebSocketStream;

/// What is spoken here. A Master also understands the version before it.
const VERSION: u64 = 1;

/// How long the other end may take for its next step.
const ANSWERS_WITHIN: Duration = Duration::from_secs(10);
/// The Master says something this often, and hears an answer.
const PING_EVERY: Duration = Duration::from_secs(15);
/// Without a word for this long the other one is gone.
const GONE_AFTER: Duration = Duration::from_secs(45);

/// A message that does not go on for so long is in nobody's way.
const STALLED: Duration = Duration::from_secs(1);

/// The largest message.
const MOST: usize = 64 * 1024;
/// Room to read into, kept for as long as the connection is there. A Master has
/// one connection to each Member for every phone.
const READ: usize = 4 * 1024;
/// The largest one of a line. The room above grows to what the largest message
/// took and stays so, so what does not fit in there with its head goes in pieces.
const PIECE: usize = READ - 14;
/// The longest text that goes in pieces: a picture of 25 MB as an answer.
const LONGEST: usize = 40 << 20;
/// What may be added to one, without a second copy of it.
const SPARE: usize = 64;

pub trait Io: AsyncRead + AsyncWrite + Unpin + Send {}
impl<S: AsyncRead + AsyncWrite + Unpin + Send> Io for S {}

/// A connection to another computer.
type Wire = WebSocketStream<Box<dyn Io>>;

async fn wire(stream: impl Io + 'static, role: Role) -> Wire {
    let config = WebSocketConfig::default()
        .read_buffer_size(READ)
        .write_buffer_size(8 * 1024)
        .max_message_size(Some(MOST))
        .max_frame_size(Some(MOST));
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

/// Where the texts of a client's connection come from, here.
trait Source {
    /// It keeps its room until it is on its way.
    type Room;
    async fn next(&mut self) -> Option<(Utf8Bytes, Self::Room)>;
}

/// Answers of this computer.
impl Source for Waiting {
    type Room = Option<Held>;
    async fn next(&mut self) -> Option<(Utf8Bytes, Self::Room)> {
        let Answer { line, held, .. } = self.pass_on().await?;
        Some((line.into(), held))
    }
}

/// Only those to an `rpc` or a `ping`. The other line has the rest.
struct Answers(Waiting);

impl Source for Answers {
    type Room = Option<Held>;
    async fn next(&mut self) -> Option<(Utf8Bytes, Self::Room)> {
        loop {
            let Answer { line, held, .. } = self.0.pass_on().await?;
            let is = |ev: &str| line.contains(&format!("\"ev\":\"{ev}\""));
            if is("rpc_result") || is("pong") {
                return Some((line.into(), held));
            }
        }
    }
}

/// Requests of a client here.
impl Source for mpsc::Receiver<Heard> {
    type Room = Room;
    async fn next(&mut self) -> Option<(Utf8Bytes, Room)> {
        loop {
            let (message, room) = self.recv().await?;
            if let Line::Text(text) = message.ok()? {
                return Some((Bytes::from(text).try_into().ok()?, room));
            }
        }
    }
}

/// And where they go. `None`: nobody takes them any more.
trait Drain {
    type Room;
    /// Before one of this size comes in.
    async fn room(&self, bytes: usize) -> Option<Self::Room>;
    async fn take(&self, text: String, room: Self::Room) -> Option<()>;
    /// It is on its way, and does not go on.
    fn stalls(&self, _: &mut Self::Room) {}
}

/// Answers for a client here. Large ones share the room with those of this computer.
impl Drain for Outbox {
    type Room = (Option<Turn>, Option<Held>);
    async fn room(&self, bytes: usize) -> Option<Self::Room> {
        let turn = self.turn(bytes).await;
        Some((turn, crate::outbox::ROOM.wait(bytes as u64).await))
    }
    async fn take(&self, line: String, (turn, held): Self::Room) -> Option<()> {
        self.send(Answer { line, held, turn }).await.ok()
    }
    fn stalls(&self, (turn, _): &mut Self::Room) {
        *turn = None;
    }
}

/// Requests to this computer.
impl Drain for mpsc::Sender<Heard> {
    type Room = Room;
    async fn room(&self, bytes: usize) -> Option<Room> {
        match crate::ws::room(bytes).await {
            Room::No(_) => None,
            room => Some(room),
        }
    }
    async fn take(&self, text: String, room: Room) -> Option<()> {
        let line = Line::Text(text.into());
        self.send((Ok(line), room)).await.ok()
    }
}

/// Carry a client's connection to the other computer and back, until one end
/// goes. Neither way waits for the other: both computers may have more to say
/// than there is room for on the way.
async fn carry(wire: Wire, mut from: impl Source, to: impl Drain) {
    let (mut there, mut here) = wire.split();
    let out = async {
        while let Some((text, room)) = from.next().await {
            if send(&mut there, text).await.is_err() {
                return;
            }
            drop(room);
        }
        let _ = tokio::time::timeout(ANSWERS_WITHIN, there.close()).await;
    };
    // `None`: the other end is gone, or says what is not understood here.
    let back = async {
        let mut long: Option<(Vec<u8>, usize, _)> = None;
        loop {
            let next = match &mut long {
                Some((.., room)) => match tokio::time::timeout(STALLED, here.next()).await {
                    Ok(next) => next,
                    Err(_) => {
                        to.stalls(room);
                        here.next().await
                    }
                },
                None => here.next().await,
            };
            let (all, room) = match (next?.ok()?, &mut long) {
                (Message::Ping(_) | Message::Pong(_), _) => continue,
                (Message::Text(text), None) => (text.to_string(), to.room(0).await?),
                (Message::Binary(size), None) => {
                    let size = u32::from_be_bytes(size.as_ref().try_into().ok()?) as usize;
                    if !(1..=LONGEST).contains(&size) {
                        return None;
                    }
                    let room = to.room(size).await?;
                    long = Some((Vec::with_capacity(size + SPARE), size, room));
                    continue;
                }
                (Message::Binary(piece), Some((all, size, _))) => {
                    all.extend_from_slice(&piece);
                    if all.len() < *size {
                        continue;
                    }
                    let (all, size, room) = long.take()?;
                    (
                        String::from_utf8(all)
                            .ok()
                            .filter(|all| all.len() == size)?,
                        room,
                    )
                }
                _ => return None,
            };
            to.take(all, room).await?;
        }
    };
    tokio::select! {
        () = out => {}
        None::<()> = back => {}
    }
}

/// One that is long goes in pieces, and before them how long it is: the other
/// end takes the room for all of it at once.
async fn send(
    to: &mut (impl Sink<Message, Error = Error> + Unpin),
    text: Utf8Bytes,
) -> Result<(), Error> {
    if text.len() <= PIECE {
        return to.send(Message::Text(text)).await;
    }
    let size = (text.len() as u32).to_be_bytes();
    to.feed(Message::Binary(Bytes::copy_from_slice(&size)))
        .await?;
    let mut left = Bytes::from(text);
    while !left.is_empty() {
        let piece = left.split_to(left.len().min(PIECE));
        to.feed(Message::Binary(piece)).await?;
    }
    to.flush().await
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

    /// What two computers have for one client, both with something large.
    #[tokio::test]
    async fn what_is_large_waits_for_its_turn_and_for_nobody_who_stopped() {
        let turns = crate::outbox::Turns::default();
        let member = || async {
            let (near, far) = tokio::io::duplex(1 << 20);
            let (near, far) = tokio::join!(wire(near, Role::Client), wire(far, Role::Server));
            let (says, asks) = mpsc::channel(1);
            let (hears, from) = crate::outbox::passage(Some(turns.clone()));
            tokio::spawn(carry(near, asks, hears));
            (far, from, says)
        };
        let ((mut one, mut from_one, _a), (mut two, mut from_two, _b)) =
            tokio::join!(member(), member());
        let soon = Duration::from_millis(100);
        let large = |of: &str| Utf8Bytes::from(of.repeat(200_000));
        send(&mut one, large("1")).await.unwrap();
        let first = from_one.pass_on().await.unwrap();
        assert_eq!(first.line.len(), 200_000);
        // The other one waits as long as the client has not got this. What is small
        // does not.
        send(&mut two, "small".into()).await.unwrap();
        send(&mut two, large("2")).await.unwrap();
        assert_eq!(&*from_two.pass_on().await.unwrap(), "small");
        let waits = tokio::time::timeout(soon, from_two.pass_on()).await;
        assert!(waits.is_err());
        drop(first);
        let second = from_two.pass_on().await.unwrap();
        assert_eq!(second.line.len(), 200_000);
        drop(second);

        // One stops in the middle: it gives its turn away, and goes on later.
        let size = Bytes::copy_from_slice(&200_000u32.to_be_bytes());
        one.send(Message::Binary(size)).await.unwrap();
        let half = || Message::Binary(vec![b'1'; 50_000].into());
        one.send(half()).await.unwrap();
        tokio::time::sleep(soon).await;
        send(&mut two, large("2")).await.unwrap();
        let since = std::time::Instant::now();
        let second = from_two.pass_on().await.unwrap();
        assert!(second.line.len() == 200_000 && since.elapsed() >= STALLED / 2);
        for _ in 0..3 {
            one.send(half()).await.unwrap();
        }
        assert_eq!(from_one.pass_on().await.unwrap().line.len(), 200_000);
    }

    /// Much more than there is room for on the way, in both directions at once.
    #[tokio::test]
    async fn neither_way_waits_for_the_other() {
        const MANY: usize = 400;
        let (near, far) = tokio::io::duplex(8 * 1024);
        let (near, far) = tokio::join!(wire(near, Role::Client), wire(far, Role::Server));
        // Letters of three bytes: some are in two pieces.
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
