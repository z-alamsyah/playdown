//! A file from the network that has to be exactly the one that was published:
//! of that size, with that checksum.

use crate::desk::off_the_loop;
use crate::tool::{self, Turn};
use axum::body::Bytes;
use reqwest::{header, Client, StatusCode};
use ring::digest::{Context, SHA256};
use std::fs::File;
use std::io::{self, Write};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc;

pub struct Published {
    /// What it is, for people: "the model".
    pub what: &'static str,
    pub from: String,
    pub bytes: u64,
    pub sha256: String,
}

/// Asks at an address like `at`: one with encryption is not left for another.
pub fn client(at: &str) -> Result<Client, String> {
    Client::builder()
        .user_agent("playdown-engine")
        .connect_timeout(Duration::from_secs(30))
        .read_timeout(Duration::from_secs(60))
        .https_only(at.starts_with("https:"))
        .build()
        .map_err(|e| e.to_string())
}

/// Why it failed. The reason is at the end of what led to it, and has no address
/// in it.
pub fn why(e: &reqwest::Error) -> String {
    let mut why: &dyn std::error::Error = e;
    while let Some(source) = why.source() {
        why = source;
    }
    why.to_string()
}

impl Published {
    /// Save it at `part`, which the caller removes when this fails. `got` counts
    /// the bytes that are here.
    pub async fn save(
        &self,
        part: &Path,
        turn: &Turn<'_>,
        got: &Arc<AtomicU64>,
    ) -> Result<(), String> {
        let what = self.what;
        let (to, mut from) = mpsc::channel::<Bytes>(8);
        let (part, got) = (part.to_path_buf(), got.clone());
        let writes = off_the_loop(move || {
            let (mut file, mut sum) = (File::create(&part)?, Context::new(&SHA256));
            while let Some(bytes) = from.blocking_recv() {
                file.write_all(&bytes)?;
                sum.update(&bytes);
                got.fetch_add(bytes.len() as u64, Ordering::Relaxed);
            }
            file.sync_all()?;
            Ok::<_, io::Error>(sum.finish())
        });
        // `to` goes with this, also when it is stopped: that ends the file.
        let fetches = turn.or_stopped(self.receive(to));
        let (came, sum) = tokio::join!(fetches, writes);
        // A full disk ends both; why is known here only.
        let sum = sum?.map_err(|e| format!("could not save {what}: {e}"))?;
        came.map_err(|why| match why == tool::STOPPED {
            true => why,
            false => format!("could not fetch {what}: {why}"),
        })?;
        let hex: String = sum.as_ref().iter().map(|b| format!("{b:02x}")).collect();
        (hex == self.sha256)
            .then_some(())
            .ok_or_else(|| format!("what came is not {what} that was published"))
    }

    /// All of it. A connection that breaks is made anew, and goes on from there.
    async fn receive(&self, to: mpsc::Sender<Bytes>) -> Result<(), String> {
        let client = client(&self.from)?;
        let (mut have, mut left) = (0, 3);
        loop {
            let before = have;
            match self.receive_from(&client, &mut have, &to).await {
                Ok(()) => return Ok(()),
                Err(Broken::ForGood(why)) => return Err(why),
                Err(Broken::Off(why)) => {
                    // Only so often in a row without anything new.
                    left = if have > before { 3 } else { left - 1 };
                    if left == 0 {
                        return Err(why);
                    }
                }
            }
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
    }

    async fn receive_from(
        &self,
        client: &Client,
        have: &mut u64,
        to: &mpsc::Sender<Bytes>,
    ) -> Result<(), Broken> {
        let mut ask = client.get(&self.from);
        if *have > 0 {
            ask = ask.header(header::RANGE, format!("bytes={have}-"));
        }
        let mut answer = ask.send().await.map_err(Broken::off)?;
        let status = answer.status();
        let goes_on = status == StatusCode::PARTIAL_CONTENT;
        if status.is_server_error() {
            return Err(Broken::Off(format!("the server answered {status}")));
        }
        if !status.is_success() || goes_on != (*have > 0) {
            return Err(Broken::ForGood(format!("the server answered {status}")));
        }
        while let Some(bytes) = answer.chunk().await.map_err(Broken::off)? {
            *have += bytes.len() as u64;
            if *have > self.bytes {
                break;
            }
            // Nobody writes any more: why is said there.
            to.send(bytes)
                .await
                .map_err(|_| Broken::ForGood("it was not saved".into()))?;
        }
        match (*have).cmp(&self.bytes) {
            std::cmp::Ordering::Equal => Ok(()),
            std::cmp::Ordering::Less => Err(Broken::Off("the connection was closed".into())),
            std::cmp::Ordering::Greater => Err(Broken::ForGood("it is too large".into())),
        }
    }
}

enum Broken {
    /// It may work the next time.
    Off(String),
    ForGood(String),
}

impl Broken {
    fn off(e: reqwest::Error) -> Broken {
        Broken::Off(why(&e))
    }
}
