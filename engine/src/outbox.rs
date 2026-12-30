//! What waits to go to one client.
//!
//! It is counted in bytes: a client that does not read (a phone that went to
//! sleep, a line that is slow) must not cost more than this, however much there
//! is to tell it. Whoever has something for it waits instead.

use axum::extract::ws::Message;
use std::sync::{Arc, LazyLock};
use std::time::Duration;
use tokio::sync::{mpsc, OwnedSemaphorePermit, Semaphore};

/// One message that is larger goes when nothing else waits.
const MOST: usize = 1 << 20;
/// The same on the way from another computer: there it waits as well.
const PASSED_ON: usize = 32 * 1024;
/// What one client is to get from the Members of a group and is larger than
/// that: so much of it is here, or one that is larger still. The rest waits
/// where it comes from, however many computers have something.
const IN_TURN: usize = 256 * 1024;
/// Below this the client is as good as up to date.
const LITTLE: usize = 64 * 1024;

/// All huge answers together, from when they are put together until their clients
/// have them. A larger one is the only one then.
const HUGE: usize = 20 << 20;
/// The same for those that are only large, such as most files that people open:
/// a phone that takes its time with a picture is not in their way.
const LARGE: usize = 12 << 20;
/// Up to here an answer is large, and not huge.
const NOT_HUGE: u64 = 3 << 20;
/// What is smaller does not count.
const SMALL: u64 = 256 * 1024;
/// How long to wait for a client that takes its time with one.
const PATIENCE: Duration = Duration::from_secs(20);

pub struct Outbox {
    /// Each with the room that it takes here.
    to: mpsc::Sender<(Answer, OwnedSemaphorePermit)>,
    room: Arc<Semaphore>,
    most: usize,
    turns: Option<Turns>,
}

/// The end that the client is served from.
pub struct Waiting {
    from: mpsc::Receiver<(Answer, OwnedSemaphorePermit)>,
    /// Of the message that is on its way: here, and among the large answers.
    held: Option<(OwnedSemaphorePermit, Option<Held>, Option<Turn>)>,
}

pub fn outbox() -> (Outbox, Waiting) {
    with_room(MOST, None)
}

/// For what only passes through here. Whoever sent it waits instead. With `turns`
/// this is also for the other computers that have something for the same client.
pub fn passage(turns: Option<Turns>) -> (Outbox, Waiting) {
    with_room(PASSED_ON, turns)
}

fn with_room(most: usize, turns: Option<Turns>) -> (Outbox, Waiting) {
    let (to, from) = mpsc::channel(256);
    let room = Arc::new(Semaphore::new(most));
    let waiting = Waiting { from, held: None };
    let out = Outbox {
        to,
        room,
        most,
        turns,
    };
    (out, waiting)
}

impl Outbox {
    /// Waits for room. `Err`: the client is gone.
    pub async fn send(&self, what: impl Into<Answer>) -> Result<(), ()> {
        let answer = what.into();
        let bytes = answer.line.len().min(self.most) as u32;
        let room = self.room.clone().acquire_many_owned(bytes);
        let room = room.await.map_err(|_| ())?;
        self.to.send((answer, room)).await.map_err(|_| ())
    }

    /// Before a message of this size is taken over from another computer.
    pub async fn turn(&self, bytes: usize) -> Option<Turn> {
        let turns = self.turns.as_ref().filter(|_| bytes > PASSED_ON)?;
        let bytes = bytes.min(IN_TURN) as u32;
        let turn = turns.0.clone().acquire_many_owned(bytes).await;
        Some(Turn(turn.expect("never closed")))
    }

    /// Resolves when little waits. For what can be put together later just as
    /// well: a slow client then gets the newest, not all there was.
    pub async fn little_waits(&self) {
        let _ = self.room.acquire_many((self.most - LITTLE) as u32).await;
    }
}

impl Waiting {
    /// Whoever asks for the next one has passed on the last.
    pub async fn recv(&mut self) -> Option<Message> {
        self.held = None;
        let (Answer { line, held, turn }, room) = self.from.recv().await?;
        self.held = Some((room, held, turn));
        Some(Message::Text(line.into()))
    }

    /// The next one as it is, for another client.
    pub async fn pass_on(&mut self) -> Option<Answer> {
        Some(self.from.recv().await?.0)
    }
}

/// Room among the large answers.
pub struct Held(OwnedSemaphorePermit);

/// Who is next with something large for one client: one for all its Members.
#[derive(Clone)]
pub struct Turns(Arc<Semaphore>);

impl Default for Turns {
    fn default() -> Turns {
        Turns(Arc::new(Semaphore::new(IN_TURN)))
    }
}

/// Whoever has it is next. It is over when the client has the message.
pub struct Turn(#[allow(dead_code)] OwnedSemaphorePermit);

/// The room that there is for large answers, whoever they are for, and whichever
/// computer of the group they come from.
pub struct Large {
    large: Arc<Semaphore>,
    huge: Arc<Semaphore>,
}

/// The one of this engine.
pub static ROOM: LazyLock<Large> = LazyLock::new(Large::default);

impl Default for Large {
    fn default() -> Large {
        Large {
            large: Arc::new(Semaphore::new(LARGE)),
            huge: Arc::new(Semaphore::new(HUGE)),
        }
    }
}

impl Large {
    /// Before an answer of about this size is put together.
    pub async fn room(&self, bytes: u64) -> Result<Option<Held>, String> {
        let room = tokio::time::timeout(PATIENCE, self.wait(bytes)).await;
        room.map_err(|_| "too much is being read at the same time: try again".into())
    }

    /// The same, however long it takes.
    pub async fn wait(&self, bytes: u64) -> Option<Held> {
        if bytes < SMALL {
            return None;
        }
        let from = if bytes <= NOT_HUGE {
            &self.large
        } else {
            &self.huge
        };
        let bytes = bytes.min(HUGE as u64) as u32;
        let room = from.clone().acquire_many_owned(bytes).await;
        Some(Held(room.expect("never closed")))
    }
}

/// The answer to one client.
pub struct Answer {
    pub line: String,
    pub held: Option<Held>,
    /// Of one that came from another computer.
    pub turn: Option<Turn>,
}

impl Answer {
    /// It keeps no more of the room than it needs.
    pub fn new(line: String, held: Option<Held>) -> Answer {
        let held = held.and_then(|Held(mut all)| {
            let bytes = line.len().min(all.num_permits());
            all.split(bytes)
                .filter(|_| line.len() as u64 >= SMALL)
                .map(Held)
        });
        let turn = None;
        Answer { line, held, turn }
    }
}

impl From<String> for Answer {
    fn from(line: String) -> Answer {
        Answer::new(line, None)
    }
}

impl std::ops::Deref for Answer {
    type Target = str;
    fn deref(&self) -> &str {
        &self.line
    }
}

impl Drop for Waiting {
    /// Nobody waits for room that will not come.
    fn drop(&mut self) {
        self.from.close();
        while self.from.try_recv().is_ok() {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::future::Future;
    use std::time::Duration;

    async fn waits(what: impl Future) -> bool {
        tokio::time::timeout(Duration::from_millis(30), what)
            .await
            .is_err()
    }

    #[tokio::test]
    async fn a_client_that_does_not_read_costs_no_more_than_that() {
        let (out, mut client) = outbox();
        let piece = "x".repeat(100_000);
        out.little_waits().await;
        for _ in 0..10 {
            out.send(piece.clone()).await.unwrap();
        }
        assert!(waits(out.send(piece.clone())).await, "an eleventh");
        assert!(waits(out.little_waits()).await);
        for _ in 0..9 {
            client.recv().await.unwrap();
            assert!(waits(out.little_waits()).await);
        }
        client.recv().await.unwrap();
        assert!(waits(out.little_waits()).await, "the last is on its way");
        assert!(waits(client.recv()).await);
        out.little_waits().await;
        // More than there is ever room for goes by itself.
        out.send("x".repeat(3 * MOST)).await.unwrap();
        assert!(waits(out.send("y".to_string())).await);
        assert_eq!(client.recv().await.unwrap().into_data().len(), 3 * MOST);
        assert!(waits(client.recv()).await);
        out.send("y".to_string()).await.unwrap();
    }

    #[tokio::test]
    async fn a_large_answer_takes_its_room_until_it_has_gone() {
        let large = Large::default();
        let (out, mut client) = outbox();
        assert!(large.room(SMALL - 1).await.unwrap().is_none());
        let line = |bytes: usize| "x".repeat(bytes);
        // Larger than expected, and larger than all there is.
        let huge = NOT_HUGE + 1;
        let most = large.room(1 << 30).await.unwrap();
        assert!(waits(large.room(huge)).await);
        out.send(Answer::new(line(HUGE + 1), most)).await.unwrap();
        client.recv().await.unwrap();
        assert!(waits(large.room(huge)).await, "it is on its way");
        large.room(NOT_HUGE).await.unwrap();
        assert!(waits(client.recv()).await);
        // Smaller than expected.
        let most = large.room(HUGE as u64).await.unwrap();
        let answer = Answer::new(line(HUGE / 2), most);
        let half = large.room(HUGE as u64 / 2).await.unwrap();
        assert!(waits(large.room(huge)).await);
        drop(answer);
        drop(Answer::new("little".into(), half));
        let all = large.room(HUGE as u64).await.unwrap();
        out.send(Answer::new(line(HUGE), all)).await.unwrap();
        drop(client);
        large.room(HUGE as u64).await.unwrap();
    }

    #[tokio::test]
    async fn who_waits_for_a_client_that_leaves_is_told() {
        let (out, client) = outbox();
        out.send("x".repeat(MOST)).await.unwrap();
        let (sent, ()) = tokio::join!(out.send("more".to_string()), async {
            tokio::time::sleep(Duration::from_millis(20)).await;
            drop(client);
        });
        assert_eq!(sent, Err(()));
    }
}
