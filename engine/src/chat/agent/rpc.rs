//! JSON-RPC 2.0 with one message in each line, as several agents speak it. Both
//! sides ask, and both answer.

use crate::chat::event::Piece;
use crate::chat::text::clip;
use crate::chat::tools::text;
use serde_json::{json, Value};
use std::collections::VecDeque;

/// Requests that an answer is waited for. The oldest one goes when there are more.
const WAITS: usize = 64;
const WHY: usize = 2_000;
pub const UNKNOWN_METHOD: i64 = -32601;

/// What a request of ours came to, when it was not done.
#[derive(Debug, Clone, PartialEq)]
pub struct Wrong {
    pub code: i64,
    pub why: String,
}

/// `W`: what the answer to a request of ours is for.
#[derive(Debug, PartialEq)]
pub enum Got<W> {
    Answer(W, Result<Value, Wrong>),
    Asks {
        id: Value,
        method: String,
        params: Value,
    },
    Tells {
        method: String,
        params: Value,
    },
    /// An answer that nobody waits for.
    Nothing,
}

pub struct Rpc<W> {
    number: u64,
    waits: VecDeque<(u64, W)>,
}

impl<W> Rpc<W> {
    pub fn new() -> Rpc<W> {
        Rpc {
            number: 0,
            waits: VecDeque::new(),
        }
    }

    /// `None`: that is no such message. An agent may leave out which version of
    /// JSON-RPC it is.
    pub fn read(&mut self, line: &str) -> Option<Got<W>> {
        let mut said: Value = serde_json::from_str(line).ok()?;
        said.as_object()?;
        let (id, params) = (said["id"].take(), said["params"].take());
        if let Value::String(method) = said["method"].take() {
            return Some(match id {
                Value::Null => Got::Tells { method, params },
                id => Got::Asks { id, method, params },
            });
        }
        let number = id.as_u64()?;
        let Some(at) = self.waits.iter().position(|(of, _)| *of == number) else {
            return Some(Got::Nothing);
        };
        let (_, what) = self.waits.remove(at)?;
        let answer = match said["error"].take() {
            Value::Null => Ok(said["result"].take()),
            error => Err(Wrong::of(&error)),
        };
        Some(Got::Answer(what, answer))
    }

    pub fn ask(&mut self, method: &str, params: Value, what: W) -> Vec<Piece> {
        self.ask_in_pieces(method, vec![Piece::Text(params.to_string())], what)
    }

    /// `params`: as JSON, with files in it.
    pub fn ask_in_pieces(&mut self, method: &str, params: Vec<Piece>, what: W) -> Vec<Piece> {
        self.number += 1;
        if self.waits.len() == WAITS {
            self.waits.pop_front();
        }
        self.waits.push_back((self.number, what));
        let (number, method) = (self.number, Value::from(method));
        let start = format!(r#"{{"jsonrpc":"2.0","id":{number},"method":{method},"params":"#);
        let mut line = vec![Piece::Text(start)];
        line.extend(params);
        line.push(Piece::Text("}".into()));
        line
    }

    pub fn waits_for(&self, is: impl Fn(&W) -> bool) -> bool {
        self.waits.iter().any(|(_, what)| is(what))
    }
}

impl Wrong {
    fn of(error: &Value) -> Wrong {
        // Some only say "Internal error" there, and what it was beside it.
        let more = &error["data"];
        let more = [more, &more["details"], &more["message"]].map(text);
        let more = more.into_iter().find(|more| !more.is_empty());
        let why = text(&error["message"]);
        let why = match more.filter(|more| !why.contains(more)) {
            Some(more) if why.is_empty() => more.into(),
            Some(more) => format!("{why}: {more}"),
            None => why.to_string(),
        };
        Wrong {
            code: error["code"].as_i64().unwrap_or_default(),
            why: clip(&why, WHY),
        }
    }
}

fn line(what: Value) -> Vec<Piece> {
    vec![Piece::Text(what.to_string())]
}

pub fn tell(method: &str, params: Value) -> Vec<Piece> {
    line(json!({ "jsonrpc": "2.0", "method": method, "params": params }))
}

pub fn answer(id: &Value, result: Value) -> Vec<Piece> {
    line(json!({ "jsonrpc": "2.0", "id": id, "result": result }))
}

pub fn refuse(id: &Value, code: i64, why: &str) -> Vec<Piece> {
    let error = json!({ "code": code, "message": why });
    line(json!({ "jsonrpc": "2.0", "id": id, "error": error }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn written(line: Vec<Piece>) -> Value {
        let text = line.iter().map(|piece| match piece {
            Piece::Text(text) => text.as_str(),
            Piece::File(_) => panic!("no files here"),
        });
        serde_json::from_str(&text.collect::<String>()).unwrap()
    }

    #[test]
    fn an_answer_finds_what_it_is_for() {
        let mut rpc = Rpc::new();
        let first = written(rpc.ask("a/b", json!({ "x": 1 }), "first"));
        assert_eq!(
            first,
            json!({ "jsonrpc": "2.0", "id": 1, "method": "a/b", "params": { "x": 1 } })
        );
        rpc.ask("c", json!({}), "second");
        let got = rpc.read(r#"{"jsonrpc":"2.0","id":2,"result":{"y":2}}"#);
        assert_eq!(got, Some(Got::Answer("second", Ok(json!({ "y": 2 })))));
        // Without a version, and with an error that says more beside its message.
        let error = r#"{"id":1,"error":{"code":-32603,"message":"Internal error","data":{"details":"no model"}}}"#;
        let wrong = Wrong {
            code: -32603,
            why: "Internal error: no model".into(),
        };
        assert_eq!(rpc.read(error), Some(Got::Answer("first", Err(wrong))));
        assert_eq!(rpc.read(error), Some(Got::Nothing), "only once");
    }

    #[test]
    fn what_the_other_side_wants_is_told_apart() {
        let mut rpc: Rpc<()> = Rpc::new();
        // Zero is a number like any other.
        let asks = rpc.read(r#"{"jsonrpc":"2.0","id":0,"method":"m","params":{"a":1}}"#);
        let (id, method, params) = (json!(0), "m".to_string(), json!({ "a": 1 }));
        assert_eq!(asks, Some(Got::Asks { id, method, params }));
        let tells = rpc.read(r#"{"jsonrpc":"2.0","method":"n"}"#);
        let (method, params) = ("n".to_string(), Value::Null);
        assert_eq!(tells, Some(Got::Tells { method, params }));
        for bad in ["", "hello", "[1]", "3", r#"{"a":1}"#, r#"{"id":"x"}"#] {
            assert_eq!(rpc.read(bad), None, "{bad}");
        }
    }

    #[test]
    fn requests_that_are_never_answered_do_not_pile_up() {
        let mut rpc = Rpc::new();
        for n in 0..WAITS as u64 + 10 {
            rpc.ask("m", json!({}), n);
        }
        assert_eq!(rpc.waits.len(), WAITS);
        assert!(!rpc.waits_for(|n| *n == 9) && rpc.waits_for(|n| *n == 10));
    }
}
