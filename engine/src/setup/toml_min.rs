//! Just enough TOML for a Codex agent file: the string values at the top
//! level. Every other value and every table is stepped over, correctly but
//! unread. No TOML crate: these files hold a handful of plain keys.

#[derive(Debug, Default)]
pub(crate) struct Doc {
    strings: Vec<(String, String)>,
}

impl Doc {
    pub(crate) fn get(&self, key: &str) -> Option<&str> {
        self.strings
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }
}

pub(crate) fn parse(text: &str) -> Result<Doc, String> {
    let s = text.trim_start_matches('\u{feff}');
    let b = s.as_bytes();
    let mut doc = Doc::default();
    let mut top = true;
    let mut i = 0;
    loop {
        // Blank space, line ends and comments between entries.
        while i < b.len() {
            match b[i] {
                b' ' | b'\t' | b'\r' | b'\n' => i += 1,
                b'#' => i = line_end(b, i),
                _ => break,
            }
        }
        if i >= b.len() {
            return Ok(doc);
        }
        if b[i] == b'[' {
            // A table header: what follows is no longer top level.
            top = false;
            i = line_end(b, i);
            continue;
        }
        let (name, after) = key(s, i)?;
        i = skip_blank(b, after);
        if b.get(i) != Some(&b'=') {
            return Err(format!("no '=' after the key {name}"));
        }
        i = skip_blank(b, i + 1);
        let (value, after) = value(s, i)?;
        i = skip_blank(b, after);
        if !matches!(b.get(i), None | Some(b'\n' | b'\r' | b'#')) {
            return Err(format!("unexpected text after the value of {name}"));
        }
        if let (true, Some(v)) = (top, value) {
            doc.strings.push((name, v));
        }
    }
}

fn line_end(b: &[u8], from: usize) -> usize {
    b[from..]
        .iter()
        .position(|&c| c == b'\n')
        .map_or(b.len(), |n| from + n)
}

fn skip_blank(b: &[u8], mut i: usize) -> usize {
    while matches!(b.get(i), Some(b' ' | b'\t')) {
        i += 1;
    }
    i
}

fn key(s: &str, start: usize) -> Result<(String, usize), String> {
    let b = s.as_bytes();
    match b[start] {
        b'"' => basic(s, start, false),
        b'\'' => literal(s, start, false),
        _ => {
            let len = b[start..]
                .iter()
                .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-' | b'.'))
                .count();
            if len == 0 {
                return Err("a line does not start with a key".into());
            }
            Ok((s[start..start + len].to_string(), start + len))
        }
    }
}

/// A string value, or None for any other kind of value. Also where it ends.
fn value(s: &str, start: usize) -> Result<(Option<String>, usize), String> {
    let rest = &s[start..];
    let (text, end) = if rest.starts_with("\"\"\"") {
        basic(s, start, true)?
    } else if rest.starts_with("'''") {
        literal(s, start, true)?
    } else if rest.starts_with('"') {
        basic(s, start, false)?
    } else if rest.starts_with('\'') {
        literal(s, start, false)?
    } else {
        let end = other(s, start)?;
        if end == start {
            return Err("a key has no value".into());
        }
        return Ok((None, end));
    };
    Ok((Some(text), end))
}

/// After the opening quotes of a multi-line string, one line ending is not
/// part of the value.
fn skip_first_newline(b: &[u8], i: usize) -> usize {
    match (b.get(i), b.get(i + 1)) {
        (Some(b'\r'), Some(b'\n')) => i + 2,
        (Some(b'\n'), _) => i + 1,
        _ => i,
    }
}

/// `"..."` or `"""..."""`, with escapes.
fn basic(s: &str, start: usize, multi: bool) -> Result<(String, usize), String> {
    const OPEN: &str = "a string is not closed";
    let b = s.as_bytes();
    let mut out = String::new();
    let mut i = start + if multi { 3 } else { 1 };
    if multi {
        i = skip_first_newline(b, i);
    }
    loop {
        let c = s[i..].chars().next().ok_or(OPEN)?;
        match c {
            '"' if !multi => return Ok((out, i + 1)),
            '"' => {
                let run = b[i..].iter().take_while(|&&q| q == b'"').count();
                if run >= 3 {
                    // Up to two quotes may sit right before the closing three.
                    let extra = (run - 3).min(2);
                    out.push_str(&"\"".repeat(extra));
                    return Ok((out, i + extra + 3));
                }
                out.push_str(&"\"".repeat(run));
                i += run;
            }
            '\\' => {
                let n = s[i + 1..].chars().next().ok_or(OPEN)?;
                match n {
                    'b' => out.push('\u{8}'),
                    't' => out.push('\t'),
                    'n' => out.push('\n'),
                    'f' => out.push('\u{c}'),
                    'r' => out.push('\r'),
                    '"' => out.push('"'),
                    '\\' => out.push('\\'),
                    'u' | 'U' => {
                        let len = if n == 'u' { 4 } else { 8 };
                        let code = s
                            .get(i + 2..i + 2 + len)
                            .and_then(|hex| u32::from_str_radix(hex, 16).ok())
                            .and_then(char::from_u32)
                            .ok_or("a \\u escape is not a character")?;
                        out.push(code);
                        i += len;
                    }
                    ' ' | '\t' | '\r' | '\n' if multi => {
                        // A backslash at the end of a line joins the next
                        // line on, without the blank space in between.
                        let tail = &s[i + 1..];
                        let text = tail.trim_start_matches([' ', '\t', '\r', '\n']);
                        let skipped = tail.len() - text.len();
                        if !tail[..skipped].contains('\n') {
                            return Err("a backslash is followed by a space".into());
                        }
                        i += 1 + skipped;
                        continue;
                    }
                    _ => return Err(format!("unknown escape \\{n}")),
                }
                i += 1 + n.len_utf8();
            }
            '\n' if !multi => return Err(OPEN.into()),
            _ => {
                out.push(c);
                i += c.len_utf8();
            }
        }
    }
}

/// `'...'` or `'''...'''`: no escapes.
fn literal(s: &str, start: usize, multi: bool) -> Result<(String, usize), String> {
    const OPEN: &str = "a string is not closed";
    let b = s.as_bytes();
    if !multi {
        let from = start + 1;
        let len = s[from..].find(['\'', '\n']).ok_or(OPEN)?;
        if b[from + len] == b'\n' {
            return Err(OPEN.into());
        }
        return Ok((s[from..from + len].to_string(), from + len + 1));
    }
    let from = skip_first_newline(b, start + 3);
    let at = from + s[from..].find("'''").ok_or(OPEN)?;
    // Up to two quotes may sit right before the closing three.
    let run = b[at..].iter().take_while(|&&q| q == b'\'').count();
    let extra = (run - 3).min(2);
    Ok((s[from..at + extra].to_string(), at + extra + 3))
}

/// Step over a value that is not a string: a number, a boolean, a date, an
/// array or an inline table (these two may span lines and hold strings).
fn other(s: &str, start: usize) -> Result<usize, String> {
    let b = s.as_bytes();
    let mut depth = 0usize;
    let mut i = start;
    while i < b.len() {
        match b[i] {
            b'[' | b'{' => depth += 1,
            b']' | b'}' => depth = depth.checked_sub(1).ok_or("a bracket closes nothing")?,
            b'"' => {
                i = basic(s, i, s[i..].starts_with("\"\"\""))?.1;
                continue;
            }
            b'\'' => {
                i = literal(s, i, s[i..].starts_with("'''"))?.1;
                continue;
            }
            b'#' | b'\n' if depth == 0 => return Ok(i),
            b'#' => {
                i = line_end(b, i);
                continue;
            }
            _ => {}
        }
        i += 1;
    }
    if depth > 0 {
        return Err("a bracket is not closed".into());
    }
    Ok(i)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_top_level_strings() {
        let doc = parse(
            "# an agent\nname = \"reviewer\"\ndescription = 'Reads code'   # note\n\"quoted key\" = \"v\"\nmodel = \"gpt-5\"\n",
        )
        .unwrap();
        assert_eq!(doc.get("name"), Some("reviewer"));
        assert_eq!(doc.get("description"), Some("Reads code"));
        assert_eq!(doc.get("quoted key"), Some("v"));
        assert_eq!(doc.get("missing"), None);
    }

    #[test]
    fn multi_line_strings() {
        let text = "developer_instructions = \"\"\"\nLine one.\nSay \"hi\" and \\\"quote\\\".\nJoined \\\n    here.\nTab\\there \\u00e9.\n\"\"\"\nraw = '''\nC:\\path\\n stays\n'''\nends = \"\"\"two\"\"\"\"\"\n";
        let doc = parse(text).unwrap();
        assert_eq!(
            doc.get("developer_instructions"),
            Some("Line one.\nSay \"hi\" and \"quote\".\nJoined here.\nTab\there \u{e9}.\n")
        );
        assert_eq!(doc.get("raw"), Some("C:\\path\\n stays\n"));
        assert_eq!(doc.get("ends"), Some("two\"\""));
        // Windows line endings.
        let doc = parse("a = \"\"\"\r\nx\r\n\"\"\"\r\nb = \"y\"\r\n").unwrap();
        assert_eq!((doc.get("a"), doc.get("b")), (Some("x\r\n"), Some("y")));
    }

    #[test]
    fn other_values_and_tables_are_stepped_over() {
        let text = "name = \"a\"\nn = 3\nflag = true\nlist = [\n  \"x\", # why\n  \"]\",\n]\ninline = { k = \"}\" }\nfeatures.web = false\ndescription = \"after\"\n\n[features]\nname = \"not the agent name\"\n\n[[skills.config]]\ndescription = \"nor this\"\n";
        let doc = parse(text).unwrap();
        assert_eq!(doc.get("name"), Some("a"));
        assert_eq!(doc.get("description"), Some("after"));
        assert_eq!(doc.get("n"), None);
    }

    #[test]
    fn broken_files_are_errors() {
        for bad in [
            "name = \"open\n",
            "name = \"\"\"never closed\n",
            "name\n",
            "name =\n",
            "name = \"a\" extra\n",
            "list = [1, 2\n",
            "= \"x\"\n",
            "name = \"bad \\q escape\"\n",
        ] {
            assert!(parse(bad).is_err(), "{bad:?}");
        }
        assert!(parse("").unwrap().get("name").is_none());
    }
}
