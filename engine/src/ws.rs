//! The engine's end of a client's WebSocket (RFC 6455).
//!
//! axum checks the request, as for any other. From there on it is read and
//! written here, for one reason: a file of many megabytes goes out straight from
//! the answer it is in, and comes in straight into the text it becomes. Libraries
//! keep a buffer as large as the largest message for as long as a client stays.

use crate::outbox::{outbox, Waiting};
use crate::remote::web::Halves;
use axum::extract::ws::rejection::WebSocketUpgradeRejection;
use axum::extract::ws::{Message, WebSocketUpgrade};
use axum::extract::FromRequestParts;
use axum::http::{header, request::Parts, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use hyper::upgrade::OnUpgrade;
use hyper_util::rt::TokioIo;
use serde::de::{Deserializer, MapAccess, Visitor};
use serde_json::{Map, Value};
use std::future::Future;
use std::io::ErrorKind;
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::sync::{mpsc, Semaphore, SemaphorePermit};
use tokio::time::timeout;
use tungstenite::handshake::derive_accept_key;

/// The largest message that is taken in: the largest request, and a little.
const MOST: usize = (16 << 20) + (64 << 10);
/// One up to here is read and thrown away, but for its start, so that whoever
/// sent it can be told. What sends more is no client.
const TOO_LARGE: usize = 64 << 20;
pub const START: usize = 4096;
/// All large ones together, of all clients, until they are dealt with.
static ROOM: Semaphore = Semaphore::const_new(20 << 20);
const LARGE: usize = 256 * 1024;
/// A client that stops in the middle of a message is gone.
const STALLED: Duration = Duration::from_secs(30);
/// How long a large one waits for the others. They can be on their way to another
/// computer of the group, over a line that is slow.
const PATIENCE: Duration = Duration::from_secs(20);
/// How long what still waits for a client may take, once it is let go.
const LAST_WORDS: Duration = Duration::from_secs(10);

const MORE: u8 = 0;
const TEXT: u8 = 1;
const BYTES: u8 = 2;
const CLOSE: u8 = 8;
const PING: u8 = 9;
const PONG: u8 = 10;

/// What a message takes of the room for large ones.
#[derive(Debug, Default)]
pub enum Room {
    #[default]
    Little,
    /// Until it is dropped. It goes on with what the message asks.
    Taken(#[allow(dead_code)] SemaphorePermit<'static>),
    /// There is none, and this is why: of the message there are only the small
    /// things that it starts with.
    No(&'static str),
}

pub const TOO_LARGE_TEXT: &str = "request too large";
pub const BUSY_TEXT: &str = "too much is being sent at the same time: try again";

/// For a message of this size.
pub async fn room(bytes: usize) -> Room {
    if bytes <= LARGE {
        return Room::Little;
    }
    take(bytes).await.map_or(Room::No(BUSY_TEXT), Room::Taken)
}

/// A message of the client.
pub type Heard = (Result<Message, axum::Error>, Room);

/// A request to become a WebSocket.
pub struct Upgrade {
    key: HeaderValue,
    raw: OnUpgrade,
}

impl<S: Send + Sync> FromRequestParts<S> for Upgrade {
    type Rejection = WebSocketUpgradeRejection;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let raw = parts.extensions.get::<OnUpgrade>().cloned();
        let key = parts.headers.get(header::SEC_WEBSOCKET_KEY).cloned();
        // It says what is wrong with one that is not good.
        let good = WebSocketUpgrade::from_request_parts(parts, state).await?;
        drop(good);
        match (raw, key) {
            (Some(raw), Some(key)) => Ok(Upgrade { key, raw }),
            _ => unreachable!("axum has looked for both"),
        }
    }
}

impl Upgrade {
    pub fn on_upgrade<F>(self, serve: impl FnOnce(Halves) -> F + Send + 'static) -> Response
    where
        F: Future<Output = ()> + Send + 'static,
    {
        tokio::spawn(async move {
            if let Ok(stream) = self.raw.await {
                serve(halves(TokioIo::new(stream))).await;
            }
        });
        let head = [
            (header::CONNECTION, "upgrade".to_string()),
            (header::UPGRADE, "websocket".to_string()),
            (
                header::SEC_WEBSOCKET_ACCEPT,
                derive_accept_key(self.key.as_bytes()),
            ),
        ];
        (StatusCode::SWITCHING_PROTOCOLS, head).into_response()
    }
}

/// A task of its own reads and writes, neither of which waits for the other.
pub fn halves(stream: impl AsyncRead + AsyncWrite + Send + 'static) -> Halves {
    let (to_client, waiting) = outbox();
    // Little is taken in before there is somebody to deal with it.
    let (heard, from_client) = mpsc::channel(16);
    let (read, write) = tokio::io::split(stream);
    tokio::spawn(async move {
        let (reply, replies) = mpsc::channel(4);
        let let_go = async {
            heard.closed().await;
            tokio::time::sleep(LAST_WORDS).await;
        };
        tokio::select! {
            () = listen(read, &heard, reply) => {}
            () = say(write, waiting, replies) => {}
            () = let_go => {}
        }
    });
    Halves::new(to_client, from_client)
}

/// Until the client is gone, or says what no client says.
async fn listen(
    from: impl AsyncRead + Unpin,
    heard: &mpsc::Sender<Heard>,
    reply: mpsc::Sender<(u8, Vec<u8>)>,
) {
    let mut from = BufReader::with_capacity(4096, from);
    loop {
        let (kind, data, room) = match message(&mut from, &reply).await {
            Ok(message) => message,
            Err(e) => {
                let gone = (Err(axum::Error::new(e)), Room::Little);
                let _ = heard.send(gone).await;
                return;
            }
        };
        let message = match kind {
            TEXT if matches!(room, Room::No(_)) => Ok(Message::Text(small_things(&data).into())),
            TEXT => String::from_utf8(data)
                .map(|text| Message::Text(text.into()))
                .map_err(axum::Error::new),
            BYTES => Ok(Message::Binary(data.into())),
            _ => Ok(Message::Close(None)),
        };
        let last = kind == CLOSE || message.is_err();
        if heard.send((message, room)).await.is_err() || last {
            // What is still to be said, a goodbye among it, is for the other half.
            return std::future::pending().await;
        }
    }
}

/// The fields without much in them that a JSON object starts with, as another one.
pub fn small_things(start: &[u8]) -> String {
    struct Fields<'a>(&'a mut Map<String, Value>);
    impl<'de> Visitor<'de> for Fields<'_> {
        type Value = ();
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("an object")
        }
        fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<(), A::Error> {
            // It breaks off somewhere: what is before that counts.
            while let Ok(Some((name, value))) = map.next_entry::<String, Value>() {
                if !value.is_object() && !value.is_array() {
                    self.0.insert(name, value);
                }
            }
            Ok(())
        }
    }
    let mut fields = Map::new();
    let start = String::from_utf8_lossy(start);
    let _ = serde_json::Deserializer::from_str(&start).deserialize_map(Fields(&mut fields));
    Value::Object(fields).to_string()
}

type Whole = (u8, Vec<u8>, Room);

/// The next message, from all its pieces. What comes in between is answered.
async fn message(
    from: &mut (impl AsyncRead + Unpin),
    reply: &mpsc::Sender<(u8, Vec<u8>)>,
) -> std::io::Result<Whole> {
    let (mut kind, mut data, mut room) = (MORE, Vec::new(), Room::Little);
    let mut whole = 0;
    loop {
        let head = head(from).await?;
        let (first, control) = (kind == MORE, head.kind >= CLOSE);
        let good = match head.kind {
            MORE => !first,
            TEXT | BYTES => first,
            CLOSE | PING | PONG => head.last && head.size < 126,
            _ => false,
        };
        let size = usize::try_from(head.size).unwrap_or(usize::MAX);
        if !good || size > TOO_LARGE - whole {
            return Err(ErrorKind::InvalidData.into());
        }
        if control {
            let mut data = vec![0; size];
            head.payload(from, &mut data).await?;
            match head.kind {
                // Said once more, and that is the end.
                CLOSE => {
                    data.truncate(2);
                    let _ = reply.send((CLOSE, data)).await;
                    return Ok((CLOSE, Vec::new(), Room::Little));
                }
                // One that does not listen to its answers needs no more of them.
                PING => drop(reply.try_send((PONG, data))),
                _ => {}
            }
            continue;
        }
        whole += size;
        if first {
            kind = head.kind;
        }
        room = match room {
            _ if whole > MOST => Room::No(TOO_LARGE_TEXT),
            Room::Little => self::room(whole).await,
            Room::Taken(mut taken) => match take(size).await {
                Some(more) => {
                    taken.merge(more);
                    Room::Taken(taken)
                }
                None => Room::No(BUSY_TEXT),
            },
            no => no,
        };
        let mut keep = size;
        if matches!(room, Room::No(_)) {
            data.truncate(START);
            data.shrink_to_fit();
            keep = size.min(START - data.len());
        }
        let have = data.len();
        // As much as it takes; between pieces some more, not to copy it each time.
        if data.capacity() - have < keep {
            data.reserve_exact(if head.last { keep } else { keep.max(have / 4) });
        }
        data.resize(have + keep, 0);
        head.payload(from, &mut data[have..]).await?;
        skip(from, size - keep).await?;
        if head.last {
            return Ok((kind, data, room));
        }
    }
}

/// Large messages wait for each other. One client cannot wait for itself.
async fn take(bytes: usize) -> Option<SemaphorePermit<'static>> {
    let bytes = u32::try_from(bytes).unwrap_or(u32::MAX);
    timeout(PATIENCE, ROOM.acquire_many(bytes)).await.ok()?.ok()
}

async fn skip(from: &mut (impl AsyncRead + Unpin), bytes: usize) -> std::io::Result<()> {
    let (mut left, mut some) = (bytes, [0; 2048]);
    while left > 0 {
        let most = left.min(some.len());
        match timeout(STALLED, from.read(&mut some[..most])).await?? {
            0 => return Err(ErrorKind::UnexpectedEof.into()),
            read => left -= read,
        }
    }
    Ok(())
}

struct Head {
    last: bool,
    kind: u8,
    size: u64,
    mask: [u8; 4],
}

async fn head(from: &mut (impl AsyncRead + Unpin)) -> std::io::Result<Head> {
    let mut two = [0; 2];
    from.read_exact(&mut two).await?;
    // Nothing was agreed on that needs the other bits, and clients mask.
    if two[0] & 0x70 != 0 || two[1] & 0x80 == 0 {
        return Err(ErrorKind::InvalidData.into());
    }
    let rest = async {
        let size = match two[1] & 0x7f {
            126 => from.read_u16().await?.into(),
            127 => from.read_u64().await?,
            size => size.into(),
        };
        let mut mask = [0; 4];
        from.read_exact(&mut mask).await?;
        Ok(Head {
            last: two[0] & 0x80 != 0,
            kind: two[0] & 0x0f,
            size,
            mask,
        })
    };
    timeout(STALLED, rest).await?
}

impl Head {
    async fn payload(
        &self,
        from: &mut (impl AsyncRead + Unpin),
        into: &mut [u8],
    ) -> std::io::Result<()> {
        let mut have = 0;
        while have < into.len() {
            match timeout(STALLED, from.read(&mut into[have..])).await?? {
                0 => return Err(ErrorKind::UnexpectedEof.into()),
                read => have += read,
            }
        }
        let mask = u32::from_ne_bytes(self.mask);
        let (fours, rest) = into.as_chunks_mut::<4>();
        for four in fours {
            *four = (u32::from_ne_bytes(*four) ^ mask).to_ne_bytes();
        }
        for (byte, mask) in rest.iter_mut().zip(self.mask) {
            *byte ^= mask;
        }
        Ok(())
    }
}

/// Until there is nothing more to say.
async fn say(
    mut to: impl AsyncWrite + Unpin,
    mut waiting: Waiting,
    mut replies: mpsc::Receiver<(u8, Vec<u8>)>,
) {
    loop {
        let sent = tokio::select! {
            Some((kind, data)) = replies.recv() => {
                let sent = frame(&mut to, kind, &data).await;
                if kind == CLOSE { break }
                sent
            }
            message = waiting.recv() => match message {
                Some(Message::Text(text)) => frame(&mut to, TEXT, text.as_bytes()).await,
                Some(Message::Binary(data)) => frame(&mut to, BYTES, &data).await,
                Some(_) => Ok(()),
                None => break,
            },
        };
        if sent.is_err() {
            return;
        }
    }
    let _ = to.shutdown().await;
}

async fn frame(to: &mut (impl AsyncWrite + Unpin), kind: u8, data: &[u8]) -> std::io::Result<()> {
    /// So much goes with the head: a small message is one piece on its way.
    const TOGETHER: usize = 4096;
    let (start, rest) = data.split_at(data.len().min(TOGETHER));
    let mut first = Vec::with_capacity(10 + start.len());
    first.push(0x80 | kind);
    match data.len() {
        size @ ..126 => first.push(size as u8),
        size @ ..0x1_0000 => {
            first.push(126);
            first.extend((size as u16).to_be_bytes());
        }
        size => {
            first.push(127);
            first.extend((size as u64).to_be_bytes());
        }
    }
    first.extend(start);
    to.write_all(&first).await?;
    to.write_all(rest).await?;
    to.flush().await
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::DuplexStream;

    /// A client by hand, and the engine's end of it.
    fn start() -> (DuplexStream, Halves) {
        let (client, engine) = tokio::io::duplex(1 << 16);
        (client, halves(engine))
    }

    fn piece(first: u8, data: &[u8]) -> Vec<u8> {
        let mask = [1, 2, 3, 250];
        let mut all = vec![first];
        match data.len() {
            size @ ..126 => all.push(0x80 | size as u8),
            size => {
                all.push(0x80 | 127);
                all.extend((size as u64).to_be_bytes());
            }
        }
        all.extend(mask);
        all.extend(data.iter().zip(mask.iter().cycle()).map(|(b, m)| b ^ m));
        all
    }

    async fn text(halves: &mut Halves) -> Option<String> {
        let next = timeout(Duration::from_secs(5), halves.1.next_msg());
        match next.await.expect("something") {
            Some(Ok(Message::Text(text))) => Some(text.to_string()),
            _ => None,
        }
    }

    #[tokio::test]
    async fn messages_come_in_whole_however_they_are_sent() {
        let (mut client, mut engine) = start();
        let long = "\u{e4}b".repeat(100_000);
        let (one, two) = long.as_bytes().split_at(100_000);
        let all = [
            piece(0x81, b"short"),
            piece(0x81, long.as_bytes()),
            // In pieces, and with a question in between.
            piece(0x01, &one[..99_998]),
            piece(0x89, b"there?"),
            piece(0x00, &one[99_998..]),
            piece(0x8a, b""),
            piece(0x80, two),
            piece(0x81, b""),
        ];
        let sent = tokio::spawn(async move {
            client.write_all(&all.concat()).await.unwrap();
            client
        });
        for expected in ["short", &long, &long, ""] {
            assert!(text(&mut engine).await.as_deref() == Some(expected));
        }
        let mut client = sent.await.unwrap();
        let mut said = [0; 8];
        client.read_exact(&mut said).await.unwrap();
        assert_eq!(&said, b"\x8a\x06there?");
        // Out: every size of a head.
        for size in [0, 5, 125, 126, 4096, 65_535, 65_536, 300_000] {
            engine.0.send_text("y".repeat(size)).await.unwrap();
            let mut head = [0; 2];
            client.read_exact(&mut head).await.unwrap();
            let there = match head[1] {
                126 => client.read_u16().await.unwrap().into(),
                127 => client.read_u64().await.unwrap() as usize,
                size => size.into(),
            };
            let mut data = vec![0; there];
            client.read_exact(&mut data).await.unwrap();
            assert!(head[0] == 0x81 && data == vec![b'y'; size], "{size}");
        }
    }

    #[tokio::test]
    async fn a_goodbye_is_said_by_both() {
        let (mut client, mut engine) = start();
        client
            .write_all(&piece(0x88, b"\x03\xe8bye"))
            .await
            .unwrap();
        let mut said = Vec::new();
        client.read_to_end(&mut said).await.unwrap();
        assert_eq!(said, b"\x88\x02\x03\xe8");
        assert_eq!(text(&mut engine).await, None);

        // The last words arrive, also after nobody listens any more.
        let (mut client, mut engine) = start();
        engine.0.send_text("bye".to_string()).await.unwrap();
        drop(engine);
        let mut said = Vec::new();
        client.read_to_end(&mut said).await.unwrap();
        assert_eq!(said, b"\x81\x03bye");
    }

    #[tokio::test]
    async fn what_no_client_says_ends_it() {
        let mut huge = piece(0x81, &[]);
        huge.splice(1..2, [0x80 | 127, 0, 0, 0, 0, 0x10, 0, 0, 0]);
        for bad in [
            piece(0x80, b"more of nothing"),
            [piece(0x01, b"a"), piece(0x81, b"b")].concat(),
            piece(0x09, b"half a question"),
            piece(0x89, &[b'x'; 126]),
            piece(0x83, b"what kind"),
            piece(0xc1, b"packed"),
            piece(0x81, b"\xff"),
            b"\x81\x01x".to_vec(),
            huge,
        ] {
            let (mut client, mut engine) = start();
            client.write_all(&bad).await.unwrap();
            assert_eq!(text(&mut engine).await, None, "{bad:?}");
            drop(engine);
            let mut said = Vec::new();
            client.read_to_end(&mut said).await.unwrap();
            assert_eq!(said, b"");
        }
    }

    #[tokio::test]
    async fn a_large_message_keeps_its_room_until_it_is_dealt_with() {
        let (mut client, mut engine) = start();
        let large = vec![b'x'; 1 << 20];
        let all = [piece(0x81, &large), piece(0x81, b"small")].concat();
        let sent = tokio::spawn(async move {
            client.write_all(&all).await.unwrap();
            client
        });
        assert_eq!(text(&mut engine).await.unwrap().len(), 1 << 20);
        let room = engine.1.room();
        assert!(matches!(&room, Room::Taken(taken) if taken.num_permits() == 1 << 20));
        assert_eq!(text(&mut engine).await.unwrap(), "small");
        assert!(matches!(engine.1.room(), Room::Little));
        sent.await.unwrap();
    }

    #[tokio::test]
    async fn of_one_that_is_too_large_the_start_is_left() {
        let (mut client, mut engine) = start();
        let long = "\u{e4}".repeat(3 << 20);
        let all = format!(
            r#"{{"op":"rpc","rid":7,"args":{{"n":1}},"view":true,"d":"{long}{long}{long}","cid":"late"}}"#
        );
        let sent = tokio::spawn(async move {
            let (one, rest) = all.as_bytes().split_at(12 << 20);
            // All at once, and in pieces of which the first one would do.
            client
                .write_all(&piece(0x81, all.as_bytes()))
                .await
                .unwrap();
            client.write_all(&piece(0x01, one)).await.unwrap();
            client.write_all(&piece(0x80, rest)).await.unwrap();
            client.write_all(&piece(0x81, b"small")).await.unwrap();
            client
        });
        for _ in 0..2 {
            let start = text(&mut engine).await.unwrap();
            let start: Value = serde_json::from_str(&start).unwrap();
            let expected = serde_json::json!({ "op": "rpc", "rid": 7, "view": true });
            assert_eq!(start, expected);
            assert!(matches!(engine.1.room(), Room::No(TOO_LARGE_TEXT)));
        }
        assert_eq!(text(&mut engine).await.unwrap(), "small");
        sent.await.unwrap();
        assert_eq!(small_things(b"[1,2"), "{}");
    }
}
