//! Large requests of an app, in parts (proto 11).
//!
//! A photo on a slow phone network takes minutes to go up. As one message it
//! holds up everything behind it, also "still there?", so the connection was
//! taken for dead half way. In parts each one is a sign of life and is
//! answered, so the app knows how far it is and leaves room for the rest.

use crate::chat::Uploads;
use serde_json::{json, Value};
use std::fs::File;
use std::io::{Read, Seek, Write};

/// Largest request put together, and all unfinished ones of a connection.
const MOST: usize = 20 * 1024 * 1024;
/// Unfinished requests of one connection.
const AT_ONCE: usize = 8;

struct Part {
    key: String,
    next: u64,
    of: u64,
    text: Text,
}

/// Engine only: what there is of a request is on disk. It can be minutes on its
/// way, and all that time it would take memory from everyone else.
pub struct Text {
    file: File,
    pub len: usize,
}

impl Text {
    fn push_str(&mut self, d: &str) -> std::io::Result<()> {
        self.file.write_all(d.as_bytes())?;
        self.len += d.len();
        Ok(())
    }

    /// All of it.
    pub fn read(mut self) -> std::io::Result<String> {
        self.start(self.len)
    }

    /// The first so many bytes.
    pub fn start(&mut self, bytes: usize) -> std::io::Result<String> {
        self.file.rewind()?;
        let mut text = Vec::with_capacity(bytes);
        (&self.file).take(bytes as u64).read_to_end(&mut text)?;
        String::from_utf8(text).map_err(std::io::Error::other)
    }
}

/// `Uploads`: where they are kept.
pub struct Parts(Uploads, Vec<Part>);

pub enum Got {
    /// Kept: the answer for the app.
    Kept(Value),
    /// The last part: the whole request, and the answer for the app.
    Whole(Text, Value),
}

impl Parts {
    pub fn new(uploads: Uploads) -> Parts {
        Parts(uploads, Vec::new())
    }

    /// Takes `{"op":"part","k":<name>,"i":<0…>,"n":<parts>,"d":<text>}`.
    /// Parts of one request come in order; one out of place drops it.
    pub fn take(&mut self, req: &Value) -> Got {
        let key = req["k"].as_str().unwrap_or("");
        let no = json!({ "ev": "part", "k": key, "ok": false });
        let (Some(i), Some(of), Some(d)) = (req["i"].as_u64(), req["n"].as_u64(), req["d"].as_str()) else {
            return Got::Kept(no);
        };
        let at = self.1.iter().position(|p| p.key == key);
        if key.is_empty() || key.len() > 64 || i >= of {
            return Got::Kept(no);
        }
        // From the start again: what was there of it is old.
        let at = match (i, at) {
            (0, Some(at)) => {
                self.1.remove(at);
                None
            }
            (_, at) => at,
        };
        let held: usize = self.1.iter().map(|p| p.text.len).sum();
        let at = match at {
            Some(at) => at,
            None if i == 0 && self.1.len() < AT_ONCE => {
                let Ok(file) = self.0.unseen() else { return Got::Kept(no) };
                self.1.push(Part { key: key.to_string(), next: 0, of, text: Text { file, len: 0 } });
                self.1.len() - 1
            }
            None => return Got::Kept(no),
        };
        let p = &mut self.1[at];
        if p.next != i || p.of != of || held + d.len() > MOST || p.text.push_str(d).is_err() {
            self.1.remove(at);
            return Got::Kept(no);
        }
        p.next += 1;
        let yes = json!({ "ev": "part", "k": key, "i": i });
        if p.next < of {
            return Got::Kept(yes);
        }
        Got::Whole(self.1.remove(at).text, yes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parts() -> Parts {
        Parts::new(Uploads::none())
    }

    fn whole(got: Got) -> String {
        match got {
            Got::Kept(v) => panic!("{v}"),
            Got::Whole(text, _) => text.read().unwrap(),
        }
    }

    fn part(k: &str, i: u64, n: u64, d: &str) -> Value {
        json!({ "op": "part", "k": k, "i": i, "n": n, "d": d })
    }

    fn kept(got: Got) -> Value {
        match got {
            Got::Kept(v) => v,
            Got::Whole(..) => panic!("whole"),
        }
    }

    #[test]
    fn parts_become_the_request_and_two_can_go_side_by_side() {
        let mut p = parts();
        assert_eq!(kept(p.take(&part("a", 0, 2, "{\"op\":"))), json!({ "ev": "part", "k": "a", "i": 0 }));
        kept(p.take(&part("b", 0, 2, "x")));
        match p.take(&part("a", 1, 2, "1}")) {
            Got::Whole(text, yes) => {
                assert_eq!(text.read().unwrap(), "{\"op\":1}");
                assert_eq!(yes["i"], 1);
            }
            Got::Kept(v) => panic!("{v}"),
        }
        assert_eq!(whole(p.take(&part("b", 1, 2, "y"))), "xy");
        assert_eq!(whole(p.take(&part("c", 0, 1, "z"))), "z");
    }

    #[test]
    fn a_part_out_of_place_drops_the_request_and_it_may_start_again() {
        let mut p = parts();
        kept(p.take(&part("a", 0, 3, "1")));
        assert_eq!(kept(p.take(&part("a", 2, 3, "3")))["ok"], false);
        assert_eq!(kept(p.take(&part("a", 1, 3, "2")))["ok"], false, "gone");
        kept(p.take(&part("a", 0, 2, "1")));
        kept(p.take(&part("a", 0, 2, "1")));
        assert_eq!(whole(p.take(&part("a", 1, 2, "2"))), "12");
        assert_eq!(kept(p.take(&part("", 0, 1, "1")))["ok"], false);
        assert_eq!(kept(p.take(&json!({ "op": "part" })))["ok"], false);
    }

    #[test]
    fn what_is_kept_is_bounded() {
        let mut p = parts();
        for k in 0..AT_ONCE {
            assert!(kept(p.take(&part(&format!("k{k}"), 0, 2, "x"))).get("ok").is_none());
        }
        assert_eq!(kept(p.take(&part("more", 0, 2, "x")))["ok"], false);
        let mut p = parts();
        let big = "x".repeat(MOST);
        kept(p.take(&part("a", 0, 3, &big)));
        assert_eq!(kept(p.take(&part("a", 1, 3, "y")))["ok"], false);
        assert!(p.1.is_empty());
    }
}
