//! What waits to go to one client.
//!
//! It is counted in bytes: a client that does not read (a phone that went to
//! sleep, a line that is slow) must not cost more than this, however much there
//! is to tell it. Whoever has something for it waits instead.

use axum::extract::ws::Message;
use std::sync::Arc;
use tokio::sync::{mpsc, OwnedSemaphorePermit, Semaphore};

/// One message that is larger goes when nothing else waits.
const MOST: usize = 1 << 20;
/// The same on the way from another computer: there it waits as well.
const PASSED_ON: usize = 32 * 1024;
/// Below this the client is as good as up to date.
const LITTLE: usize = 64 * 1024;

pub struct Outbox {
    to: mpsc::Sender<(Message, OwnedSemaphorePermit)>,
    room: Arc<Semaphore>,
    most: usize,
}

/// The end that the client is served from.
pub struct Waiting(mpsc::Receiver<(Message, OwnedSemaphorePermit)>);

pub fn outbox() -> (Outbox, Waiting) {
    with_room(MOST)
}

/// For what only passes through here. Whoever sent it waits instead.
pub fn passage() -> (Outbox, Waiting) {
    with_room(PASSED_ON)
}

fn with_room(most: usize) -> (Outbox, Waiting) {
    let (to, from) = mpsc::channel(256);
    let room = Arc::new(Semaphore::new(most));
    (Outbox { to, room, most }, Waiting(from))
}

impl Outbox {
    /// Waits for room. `Err`: the client is gone.
    pub async fn send(&self, text: String) -> Result<(), ()> {
        let bytes = text.len().min(self.most) as u32;
        let room = self.room.clone().acquire_many_owned(bytes);
        let (Ok(room), text) = (room.await, Message::Text(text.into())) else {
            return Err(());
        };
        self.to.send((text, room)).await.map_err(|_| ())
    }

    /// Resolves when little waits. For what can be put together later just as
    /// well: a slow client then gets the newest, not all there was.
    pub async fn little_waits(&self) {
        let _ = self.room.acquire_many((self.most - LITTLE) as u32).await;
    }
}

impl Waiting {
    pub async fn recv(&mut self) -> Option<Message> {
        self.0.recv().await.map(|(message, _)| message)
    }
}

impl Drop for Waiting {
    /// Nobody waits for room that will not come.
    fn drop(&mut self) {
        self.0.close();
        while self.0.try_recv().is_ok() {}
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
        out.little_waits().await;
        // More than there is ever room for goes by itself.
        out.send("x".repeat(3 * MOST)).await.unwrap();
        assert!(waits(out.send("y".into())).await);
        assert_eq!(client.recv().await.unwrap().into_data().len(), 3 * MOST);
        out.send("y".into()).await.unwrap();
    }

    #[tokio::test]
    async fn who_waits_for_a_client_that_leaves_is_told() {
        let (out, client) = outbox();
        out.send("x".repeat(MOST)).await.unwrap();
        let (sent, ()) = tokio::join!(out.send("more".into()), async {
            tokio::time::sleep(Duration::from_millis(20)).await;
            drop(client);
        });
        assert_eq!(sent, Err(()));
    }
}
