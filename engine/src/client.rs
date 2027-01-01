//! The command line as a client of the engine that runs: for what only the
//! engine itself can do.

use crate::home::Home;
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::io::ErrorKind;
use std::os::unix::net::UnixStream;
use std::time::{Duration, Instant};
use tungstenite::{Message, WebSocket};

const WITHIN: Duration = Duration::from_secs(20);

/// One command of CONTRACT.md K6, and what it comes to.
pub fn ask(home: &Home, cmd: &str, args: Value) -> Result<Value, String> {
    Talk::open(home)?.ask(cmd, args)
}

/// A connection to the engine.
pub struct Talk {
    ws: WebSocket<UnixStream>,
    rid: u64,
    /// Events that came while an answer was waited for.
    early: VecDeque<Value>,
}

fn no(e: impl std::fmt::Display) -> String {
    format!("the engine does not answer: {e}")
}

impl Talk {
    pub fn open(home: &Home) -> Result<Talk, String> {
        let stream = UnixStream::connect(home.sock()).map_err(no)?;
        stream.set_read_timeout(Some(WITHIN)).map_err(no)?;
        let (ws, _) = tungstenite::client("ws://localhost/ws?engine=1", stream).map_err(no)?;
        Ok(Talk {
            ws,
            rid: 0,
            early: VecDeque::new(),
        })
    }

    pub fn ask(&mut self, cmd: &str, args: Value) -> Result<Value, String> {
        self.rid += 1;
        let question = json!({ "op": "rpc", "rid": self.rid, "cmd": cmd, "args": args });
        let question = Message::text(question.to_string());
        self.ws.send(question).map_err(no)?;
        let end = Instant::now() + WITHIN;
        loop {
            let left = end.saturating_duration_since(Instant::now());
            let mut said = self.read(left)?.ok_or_else(|| no("it takes too long"))?;
            if said["ev"] == "rpc_result" && said["rid"] == self.rid {
                return match said["ok"] == true {
                    true => Ok(said["result"].take()),
                    false => Err(said["error"].as_str().unwrap_or("it failed").to_string()),
                };
            }
            self.early.push_back(said);
        }
    }

    /// The next event. `None`: nothing came in that time.
    pub fn next(&mut self, within: Duration) -> Result<Option<Value>, String> {
        match self.early.pop_front() {
            Some(event) => Ok(Some(event)),
            None => self.read(within),
        }
    }

    fn read(&mut self, within: Duration) -> Result<Option<Value>, String> {
        let within = within.max(Duration::from_millis(1));
        // A Mac refuses this once the other end has closed the connection, as an
        // engine does that answers and ends. What it said is still to be read, and
        // nothing is waited for then.
        let _ = self.ws.get_ref().set_read_timeout(Some(within));
        loop {
            match self.ws.read() {
                Ok(Message::Text(text)) => {
                    if let Ok(said) = serde_json::from_str(&text) {
                        return Ok(Some(said));
                    }
                }
                Ok(_) => {}
                Err(tungstenite::Error::Io(e))
                    if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) =>
                {
                    return Ok(None)
                }
                Err(e) => return Err(no(e)),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::net::UnixListener;

    /// As the answer of an engine that ends with it.
    #[test]
    fn what_was_said_before_the_end_is_heard() {
        let dir = std::env::temp_dir().join(format!("pde-client-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir(&dir).unwrap();
        let home = Home::choose(Some(dir.clone()), None, false).unwrap();
        let listener = UnixListener::bind(home.sock()).unwrap();
        let engine = std::thread::spawn(move || {
            let mut ws = tungstenite::accept(listener.accept().unwrap().0).unwrap();
            ws.send(Message::text(r#"{"ev":"last"}"#)).unwrap();
        });
        let mut talk = Talk::open(&home).unwrap();
        engine.join().unwrap();
        let said = talk.next(Duration::from_secs(5)).unwrap();
        assert_eq!(said, Some(json!({ "ev": "last" })));
        assert!(talk.next(Duration::from_secs(5)).is_err(), "and no more");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
