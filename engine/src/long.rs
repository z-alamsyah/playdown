//! JSON with long texts in it, such as a file that is saved or a picture for Claude,
//! without all of it being there twice: once as it came, and once read.

use axum::body::Bytes;
use axum::extract::ws::Utf8Bytes;
use memchr::{memchr, memchr2};
use serde_json::Value;
use std::ops::Range;

/// A text that is longer than this stays where it is until it is wanted.
const LONG: usize = 64 * 1024;
/// It has this in its place meanwhile, with its number. A client that says such a
/// thing itself only mixes up its own request.
const PLACE: &str = "\0long ";

/// What the request says, and where in it the long texts are.
pub fn read(text: &str) -> Option<(Value, Vec<Range<usize>>)> {
    let long = if text.len() > LONG {
        long_ones(text.as_bytes())
    } else {
        Vec::new()
    };
    if long.is_empty() {
        return Some((serde_json::from_str(text).ok()?, long));
    }
    let (mut little, mut from) = (String::new(), 0);
    for (n, at) in long.iter().enumerate() {
        little += text.get(from..at.start)?;
        little += &format!("\\u0000long {n}");
        from = at.end;
    }
    little += text.get(from..)?;
    Some((serde_json::from_str(&little).ok()?, long))
}

/// What is between the quotes of each long text.
fn long_ones(text: &[u8]) -> Vec<Range<usize>> {
    let (mut all, mut at) = (Vec::new(), 0);
    while let Some(quote) = memchr(b'"', &text[at..]) {
        let start = at + quote + 1;
        at = start;
        while let Some(next) = memchr2(b'"', b'\\', &text[at..]) {
            at += next;
            if text[at] == b'"' {
                break;
            }
            // What is behind it is no end.
            at = (at + 2).min(text.len());
        }
        if text.get(at) != Some(&b'"') {
            // It has no end. Whoever reads it will say so.
            break;
        }
        if at - start > LONG {
            all.push(start..at);
        }
        at += 1;
    }
    all
}

/// Put the long ones where they belong. `None`: it was no JSON after all.
pub fn fill(req: &mut Value, text: Utf8Bytes, long: &[Range<usize>]) -> Option<()> {
    if long.is_empty() {
        return Some(());
    }
    // The last one first: each is cut off, and the first keeps the block they came in.
    let mut text = Vec::from(Bytes::from(text));
    let mut texts = vec![None; long.len()];
    for (n, at) in long.iter().enumerate().rev() {
        text.truncate(at.end);
        let mut own = if n == 0 {
            text.drain(..at.start);
            std::mem::take(&mut text)
        } else {
            cut_off(&mut text, at.start)
        };
        unescape(&mut own)?;
        own.shrink_to_fit();
        texts[n] = Some(String::from_utf8(own).ok()?);
    }
    place(req, true, &mut |n| texts.get_mut(n)?.take());
    Some(())
}

/// What a line of Claude Code says, but for the pictures in it: there are only their
/// places.
pub fn without_pictures(line: &str) -> Option<Value> {
    let (mut said, long) = read(line)?;
    let mut good = true;
    place(&mut said, false, &mut |n| {
        let mut own = line.as_bytes()[long.get(n)?.clone()].to_vec();
        good &= unescape(&mut own).is_some();
        String::from_utf8(own).ok()
    });
    good.then_some(said)
}

/// What `text` has from there on. It moves piece by piece, and what has moved goes
/// back to the system at once (`alloc.rs`).
fn cut_off(text: &mut Vec<u8>, from: usize) -> Vec<u8> {
    const PIECE: usize = 1 << 20;
    // No memory is taken before something is written there.
    let mut own = vec![0; text.len() - from];
    while text.len() > from {
        let at = text.len().saturating_sub(PIECE).max(from);
        own[at - from..text.len() - from].copy_from_slice(&text[at..]);
        text.truncate(at);
        text.shrink_to_fit();
    }
    own
}

/// `text`: the one with this number.
fn place(value: &mut Value, pictures: bool, text: &mut impl FnMut(usize) -> Option<String>) {
    match value {
        Value::String(name) => {
            let nth = name.strip_prefix(PLACE).and_then(|n| n.parse().ok());
            if let Some(text) = nth.and_then(text) {
                *name = text;
            }
        }
        Value::Array(all) => {
            for value in all {
                place(value, pictures, text);
            }
        }
        Value::Object(all) => {
            let is_picture = all.get("type").is_some_and(|kind| kind == "base64");
            for (key, value) in all {
                if pictures || !is_picture || key != "data" {
                    place(value, pictures, text);
                }
            }
        }
        _ => {}
    }
}

/// What is between the quotes of a text in JSON, as the text that it stands for. That
/// is never longer, so it needs no other place.
fn unescape(text: &mut Vec<u8>) -> Option<()> {
    if text.iter().any(|c| *c < 0x20) {
        return None;
    }
    let mut from = memchr(b'\\', text).unwrap_or(text.len());
    let mut to = from;
    while from < text.len() {
        if text[from] != b'\\' {
            let end = memchr(b'\\', &text[from..]).map_or(text.len(), |n| from + n);
            text.copy_within(from..end, to);
            (from, to) = (end, to + end - from);
            continue;
        }
        let c = match text.get(from + 1)? {
            c @ (b'"' | b'\\' | b'/') => char::from(*c),
            b'b' => '\u{8}',
            b'f' => '\u{c}',
            b'n' => '\n',
            b'r' => '\r',
            b't' => '\t',
            b'u' => {
                let first = unit(text, from)?;
                match char::from_u32(first.into()) {
                    Some(c) => {
                        from += 4;
                        c
                    }
                    // One half of two.
                    None => {
                        let both = [first, unit(text, from + 6)?];
                        from += 10;
                        char::decode_utf16(both).next()?.ok()?
                    }
                }
            }
            _ => return None,
        };
        from += 2;
        to += c.encode_utf8(&mut text[to..]).len();
    }
    text.truncate(to);
    Some(())
}

/// The number in the `\u....` that is there.
fn unit(text: &[u8], at: usize) -> Option<u16> {
    let digits = text.get(at..at + 6)?.strip_prefix(b"\\u")?;
    let digit = |all: u16, c: &u8| Some(all << 4 | char::from(*c).to_digit(16)? as u16);
    digits.iter().try_fold(0, digit)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::Rng;
    use serde_json::json;

    /// As it is read here.
    fn whole(text: &str) -> Option<Value> {
        let (mut req, long) = read(text)?;
        fill(&mut req, text.to_string().into(), &long)?;
        Some(req)
    }

    #[test]
    fn long_texts_are_what_they_were() {
        let long = |c: &str| c.repeat(LONG + 1);
        let odd = "a\"b\\c/\u{8}\u{c}\n\r\t\u{1}\u{e9}\u{4e2d}\u{1f600}";
        let req = json!({
            "op": "ui_send", "text": odd, "cid": "c",
            "files": [
                { "name": "\"one\\", "data": long("x"), "mime": "a" },
                { "name": long("n"), "data": long(odd), "mime": long("\\") },
                [long("\""), "short", 1.5, null, true],
            ],
            "z": long("z"),
        });
        assert_eq!(whole(&req.to_string()).unwrap(), req);
        let (little, at) = read(&req.to_string()).unwrap();
        assert_eq!((little["op"].as_str(), at.len()), (Some("ui_send"), 6));
        assert!(little.to_string().len() < 1000);
        // The other ways to write the same.
        let text = format!(r#"{{"a":"{}\/\u00e9\uD83D\uDE00\u0000"}}"#, long("\\u0041"));
        let there: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(whole(&text).unwrap(), there);
        // Of two with the same name the last counts, and as a name it is only a name.
        let text = format!(
            r#"{{"a":"{}","a":"{}","{}":1}}"#,
            long("1"),
            long("2"),
            long("3")
        );
        let req = whole(&text).unwrap();
        assert!(req["a"].as_str().unwrap().starts_with('2'));
        assert_eq!(req.as_object().unwrap().len(), 2);
    }

    #[test]
    fn pictures_of_a_line_stay_in_it() {
        let long = "a\n".repeat(LONG);
        let line = |data: &str| {
            json!({ "content": [
                { "type": "image", "source": { "type": "base64", "data": data } },
                { "type": "text", "text": long, "data": long },
            ] })
        };
        let said = without_pictures(&line(&long).to_string()).unwrap();
        assert_eq!(said, line("\0long 0"));
        assert_eq!(without_pictures(&line("x").to_string()), Some(line("x")));
        let bad = format!(r#"["{long}"]"#);
        assert_eq!(without_pictures(&bad), None);
    }

    #[test]
    fn two_files_are_not_there_twice() {
        if !crate::memory::alone("long::tests::two_files_are_not_there_twice") {
            return;
        }
        let file = "eA==".repeat(8 << 20);
        let text = json!({ "files": [{ "data": file }, { "data": file }] }).to_string();
        let (mut req, long) = read(&text).unwrap();
        let before = crate::memory::used();
        let most = std::sync::atomic::AtomicU64::new(0);
        let over = std::sync::atomic::AtomicBool::new(false);
        use std::sync::atomic::Ordering::Relaxed;
        std::thread::scope(|threads| {
            threads.spawn(|| {
                while !over.load(Relaxed) {
                    most.fetch_max(crate::memory::used(), Relaxed);
                }
            });
            fill(&mut req, text.into(), &long).unwrap();
            over.store(true, Relaxed);
        });
        assert!(req["files"][1]["data"] == file && req["files"][0]["data"] == file);
        let more = most.into_inner().saturating_sub(before);
        assert!(more < 24 << 20, "{more}");
    }

    #[test]
    fn what_is_no_json_is_none() {
        let long = "x".repeat(LONG + 1);
        for end in [
            "\"",
            "\"}}",
            "\\\"}",
            "\\x\"}",
            "\\u12\"}",
            "\\u12g4\"}",
            "\\ud800\"}",
            "\\ud800\\u0041\"}",
            "\\udc00\"}",
            "\n\"}",
            "\u{0}\"}",
            "",
        ] {
            let text = format!(r#"{{"a":"{long}{end}"#);
            assert!(serde_json::from_str::<Value>(&text).is_err(), "{end:?}");
            assert_eq!(whole(&text), None, "{end:?}");
        }
    }

    #[test]
    fn any_text_is_read_as_serde_reads_it() {
        let parts = [
            "\\\\",
            "\\\"",
            "\\n",
            "\\u0041",
            "\\u00e9",
            "\\ud83d\\ude00",
            "\\ud83d",
            "\\ude00",
            "\\/",
            "\\q",
            "\\u00",
            "a",
            "bc",
            "\u{e9}",
            "\u{1f600}",
            "\t",
        ];
        let mut any = rand::thread_rng();
        let (mut good, mut bad) = (0, 0);
        for _ in 0..20_000 {
            // Those that are wrong are rare enough.
            let from = if any.gen_bool(0.5) { 6 } else { parts.len() };
            let many = any.gen_range(0..12);
            let text: String = (0..many).map(|_| parts[any.gen_range(0..from)]).collect();
            let there = serde_json::from_str::<String>(&format!("\"{text}\"")).ok();
            let mut own = text.clone().into_bytes();
            let here = unescape(&mut own).map(|()| String::from_utf8(own).unwrap());
            assert_eq!(here, there, "{text:?}");
            *(if there.is_some() { &mut good } else { &mut bad }) += 1;
        }
        assert!(good > 5_000 && bad > 2_000, "{good} {bad}");
    }
}
