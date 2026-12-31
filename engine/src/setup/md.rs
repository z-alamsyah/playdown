//! Markdown files that start with a YAML frontmatter block (subagents). Read
//! line by line, without a YAML crate: only single values are needed.

/// The frontmatter lines and the text after them. No frontmatter: no lines
/// and the whole text. A block that never closes is all frontmatter.
pub(crate) fn split(text: &str) -> (Vec<&str>, &str) {
    let text = text.trim_start_matches('\u{feff}');
    let mut rest = text;
    if next_line(&mut rest).map(str::trim_end) != Some("---") {
        return (Vec::new(), text);
    }
    let mut front = Vec::new();
    while let Some(line) = next_line(&mut rest) {
        if line.trim_end() == "---" {
            return (front, rest);
        }
        front.push(line);
    }
    (front, "")
}

/// Take one line off the front of `rest`, without its line ending.
fn next_line<'a>(rest: &mut &'a str) -> Option<&'a str> {
    if rest.is_empty() {
        return None;
    }
    let (line, tail) = match rest.find('\n') {
        Some(i) => (&rest[..i], &rest[i + 1..]),
        None => (*rest, ""),
    };
    *rest = tail;
    Some(line.strip_suffix('\r').unwrap_or(line))
}

/// One top-level value: plain, quoted, or a block scalar.
pub(crate) fn value(front: &[&str], key: &str) -> Option<String> {
    crate::chat::skills::field(front, key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_frontmatter_from_the_body() {
        let (front, body) = split("---\nname: a\ndescription: b\n---\nPrompt\nmore\n");
        assert_eq!(front, ["name: a", "description: b"]);
        assert_eq!(body, "Prompt\nmore\n");
        assert_eq!(value(&front, "name").as_deref(), Some("a"));
        assert_eq!(value(&front, "mode"), None);
    }

    #[test]
    fn odd_shapes() {
        // No frontmatter: everything is body.
        assert_eq!(split("# Title\ntext"), (vec![], "# Title\ntext"));
        assert_eq!(split(""), (vec![], ""));
        // Windows line endings and a BOM.
        let (front, body) = split("\u{feff}---\r\nname: w\r\n---\r\nBody\r\n");
        assert_eq!((front, body), (vec!["name: w"], "Body\r\n"));
        // Never closed: no body.
        let (front, body) = split("---\nname: open\ntext");
        assert_eq!((front.len(), body), (2, ""));
        // A "---" later in the body is not a second block.
        let (_, body) = split("---\nname: a\n---\nBody\n---\nrest\n");
        assert_eq!(body, "Body\n---\nrest\n");
    }
}
