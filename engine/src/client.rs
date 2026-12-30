//! The command line as a client of the engine that runs: for what only the
//! engine itself can do.

use crate::home::Home;
use serde_json::{json, Value};
use std::os::unix::net::UnixStream;
use std::time::Duration;
use tungstenite::Message;

const WITHIN: Duration = Duration::from_secs(20);

/// One command of CONTRACT.md K6, and what it comes to.
pub fn ask(home: &Home, cmd: &str, args: Value) -> Result<Value, String> {
    let no = |e: &dyn std::fmt::Display| format!("the engine does not answer: {e}");
    let stream = UnixStream::connect(home.sock()).map_err(|e| no(&e))?;
    stream.set_read_timeout(Some(WITHIN)).map_err(|e| no(&e))?;
    let (mut ws, _) =
        tungstenite::client("ws://localhost/ws?engine=1", stream).map_err(|e| no(&e))?;
    let question = json!({ "op": "rpc", "rid": 1, "cmd": cmd, "args": args });
    ws.send(Message::text(question.to_string()))
        .map_err(|e| no(&e))?;
    loop {
        let Message::Text(text) = ws.read().map_err(|e| no(&e))? else {
            continue;
        };
        let Ok(mut said) = serde_json::from_str::<Value>(&text) else {
            continue;
        };
        if said["ev"] == "rpc_result" && said["rid"] == 1 {
            let _ = ws.close(None);
            return match said["ok"] == true {
                true => Ok(said["result"].take()),
                false => Err(said["error"].as_str().unwrap_or("it failed").to_string()),
            };
        }
    }
}
