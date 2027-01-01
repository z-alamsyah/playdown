//! The `##` sections of an instruction file (CLAUDE.md, AGENTS.md and the
//! like). One section is one "rule" in the Agent setup table.
//!
//! Byte ranges are kept, not copies of the text: a later edit must be able to
//! replace exactly one section and leave every other byte of the file alone.

use std::ops::Range;

pub(crate) const MAX_SECTIONS: usize = 300;

#[derive(Debug)]
pub(crate) struct Section {
    /// The heading text as written, without the `##`.
    pub title: String,
    /// 1-based line of the heading.
    pub line: usize,
    /// Where the heading line starts.
    pub head: usize,
    /// From after the heading line to the next `#` or `##` heading.
    pub body: Range<usize>,
}

#[derive(Debug)]
pub(crate) struct Parsed {
    pub sections: Vec<Section>,
    /// Lines with text that belong to no section.
    pub outside: usize,
    /// Why the sections of this file cannot be trusted, if so.
    pub unmanaged: Option<&'static str>,
}

/// Titles match when they differ only in case and spacing.
pub(crate) fn norm_title(title: &str) -> String {
    title
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// Two bodies are the same rule when they differ only in line endings,
/// spaces at line ends, and blank lines at the start or end.
pub(crate) fn norm_body(body: &str) -> String {
    let lines: Vec<&str> = body.lines().map(str::trim_end).collect();
    let from = lines
        .iter()
        .position(|l| !l.is_empty())
        .unwrap_or(lines.len());
    let to = lines
        .iter()
        .rposition(|l| !l.is_empty())
        .map_or(from, |i| i + 1);
    lines[from..to].join("\n")
}

/// The text of a rule as it is shown and written: the lines as they are,
/// spaces at their ends included (two of them are a line break in Markdown),
/// without the empty lines at its start and end.
pub(crate) fn trim_body(body: &str) -> String {
    let lines: Vec<&str> = body.lines().collect();
    let blank = |l: &&str| l.trim().is_empty();
    let from = lines.iter().position(|l| !blank(l)).unwrap_or(lines.len());
    let to = lines
        .iter()
        .rposition(|l| !blank(l))
        .map_or(from, |i| i + 1);
    lines[from..to].join("\n")
}

/// The length of the byte order mark some editors put at the very start.
fn bom(text: &str) -> usize {
    match text.starts_with('\u{feff}') {
        true => '\u{feff}'.len_utf8(),
        false => 0,
    }
}

/// Where the content starts: after the byte order mark and after a
/// frontmatter block at the very top. A first `---` that is never closed is
/// not frontmatter but an ordinary line, so the rules under it stay rules.
pub(crate) fn front_end(text: &str) -> usize {
    let start = bom(text);
    let mut lines = text[start..].split_inclusive('\n');
    let Some(first) = lines.next() else {
        return start;
    };
    if first.trim_end() != "---" {
        return start;
    }
    let mut pos = start + first.len();
    for line in lines {
        pos += line.len();
        if matches!(line.trim_end(), "---" | "...") {
            return pos;
        }
    }
    start
}

/// `(fence character, length)` when the line opens a fenced code block.
fn opens_fence(body: &str) -> Option<(u8, usize)> {
    let ch = *body.as_bytes().first()?;
    if ch != b'`' && ch != b'~' {
        return None;
    }
    let run = body.bytes().take_while(|&b| b == ch).count();
    // A backtick fence cannot have a backtick after it: that is inline code.
    (run >= 3 && !(ch == b'`' && body[run..].contains('`'))).then_some((ch, run))
}

fn closes_fence(body: &str, ch: u8, len: usize) -> bool {
    let run = body.bytes().take_while(|&b| b == ch).count();
    run >= len && body[run..].trim().is_empty()
}

/// The closing tags of the HTML blocks whose text is kept as it is.
const RAW_TAGS: [&str; 4] = ["</pre>", "</script>", "</style>", "</textarea>"];

/// What ends the HTML block this line opens, if it opens one of the kinds
/// that run until a mark of their own: a comment, `<pre>`, `<script>`,
/// `<style>`, `<textarea>`, `<? ?>`, `<!DOCTYPE >` and CDATA. In those a line
/// that starts with `##` is not a heading. (HTML blocks that end at an empty
/// line, such as `<div>`, are not followed.)
fn opens_html(body: &str) -> Option<&'static [&'static str]> {
    let rest = body.strip_prefix('<')?;
    if rest.starts_with("!--") {
        return Some(&["-->"]);
    }
    if rest.starts_with('?') {
        return Some(&["?>"]);
    }
    if rest.starts_with("![CDATA[") {
        return Some(&["]]>"]);
    }
    if rest
        .strip_prefix('!')
        .is_some_and(|r| r.starts_with(|c: char| c.is_ascii_alphabetic()))
    {
        return Some(&[">"]);
    }
    let bytes = rest.as_bytes();
    let tag = ["pre", "script", "style", "textarea"].iter().any(|tag| {
        bytes.len() >= tag.len()
            && bytes[..tag.len()].eq_ignore_ascii_case(tag.as_bytes())
            && matches!(bytes.get(tag.len()), None | Some(b' ' | b'\t' | b'>'))
    });
    tag.then_some(&RAW_TAGS)
}

fn closes_html(line: &str, ends: &[&str]) -> bool {
    let line = line.to_ascii_lowercase();
    ends.iter().any(|end| line.contains(end))
}

/// A stretch of lines that is not Markdown.
#[derive(Clone, Copy)]
enum Raw {
    Fence(u8, usize),
    Html(&'static [&'static str]),
}

/// Follows fenced code blocks and HTML blocks from line to line. True when
/// the line belongs to one, its first and its last line included.
fn in_raw(inside: &mut Option<Raw>, line: &str) -> bool {
    let (body, indent) = dedent(line);
    match *inside {
        Some(Raw::Fence(ch, len)) => {
            if indent <= 3 && closes_fence(body, ch, len) {
                *inside = None;
            }
            true
        }
        Some(Raw::Html(ends)) => {
            if closes_html(line, ends) {
                *inside = None;
            }
            true
        }
        None if indent > 3 => false,
        None => {
            if let Some((ch, len)) = opens_fence(body) {
                *inside = Some(Raw::Fence(ch, len));
                return true;
            }
            let Some(ends) = opens_html(body) else {
                return false;
            };
            // A block can open and end on one line.
            if !closes_html(line, ends) {
                *inside = Some(Raw::Html(ends));
            }
            true
        }
    }
}

/// Heading level of a `#`-style heading line (already without its indent).
fn atx_level(body: &str) -> Option<usize> {
    let n = body.bytes().take_while(|&b| b == b'#').count();
    let next = body.as_bytes().get(n);
    ((1..=6).contains(&n) && matches!(next, None | Some(b' ') | Some(b'\t'))).then_some(n)
}

fn atx_title(body: &str) -> String {
    let text = body.trim_start_matches('#').trim();
    // "## Title ##": the closing marks are not part of the title, but the
    // "#" of "C#" is.
    let open = text.trim_end_matches('#');
    if open.len() < text.len() && (open.is_empty() || open.ends_with([' ', '\t'])) {
        return open.trim().to_string();
    }
    text.to_string()
}

/// A line of only `=` or only `-`: under a line of text it turns that text
/// into a heading.
fn is_underline(body: &str) -> bool {
    let t = body.trim_end();
    !t.is_empty() && (t.bytes().all(|b| b == b'=') || t.bytes().all(|b| b == b'-'))
}

/// Plain paragraph text: what an underline would turn into a heading. List
/// items, quotes, table rows and HTML are not.
fn is_paragraph(body: &str) -> bool {
    let t = body.trim();
    if t.is_empty() || t.starts_with(['>', '|', '<']) {
        return false;
    }
    let item = |rest: &str| rest.is_empty() || rest.starts_with([' ', '\t']);
    if let Some(rest) = t.strip_prefix(['-', '*', '+']) {
        if item(rest) {
            return false;
        }
    }
    let digits = t.bytes().take_while(u8::is_ascii_digit).count();
    if digits > 0 {
        if let Some(rest) = t[digits..].strip_prefix(['.', ')']) {
            if item(rest) {
                return false;
            }
        }
    }
    true
}

/// Split a line into its text without indent, and the indent width.
fn dedent(line: &str) -> (&str, usize) {
    let body = line.trim_start_matches(' ');
    (body, line.len() - body.len())
}

/// The lines outside fenced code blocks and HTML blocks such as comments,
/// for things that only count there (such as `@file` imports).
pub(crate) fn plain_lines(text: &str) -> Vec<&str> {
    let mut raw: Option<Raw> = None;
    text[bom(text)..]
        .lines()
        .filter(|line| !in_raw(&mut raw, line))
        .collect()
}

pub(crate) fn parse(text: &str) -> Parsed {
    let mut out = Parsed {
        sections: Vec::new(),
        outside: 0,
        unmanaged: None,
    };
    // A frontmatter block at the very top is not content.
    let mut pos = front_end(text);
    let mut line_no = text[..pos].matches('\n').count();
    let mut raw: Option<Raw> = None;
    // Title, heading line, heading start and body start of the section
    // being read.
    let mut open: Option<(String, usize, usize, usize)> = None;
    let mut after_text = false;

    while pos < text.len() {
        let start = pos;
        pos = text[start..]
            .find('\n')
            .map_or(text.len(), |i| start + i + 1);
        line_no += 1;
        let line = text[start..pos].trim_end_matches(['\n', '\r']);

        let was_text = std::mem::replace(&mut after_text, false);
        let (body, indent) = dedent(line);
        let mut level = None;
        if in_raw(&mut raw, line) {
            // Code or HTML: no heading here, and no paragraph text.
        } else if indent > 3 {
            // Indented: more of a paragraph, or a code block.
            after_text = was_text && !body.trim().is_empty();
        } else if let Some(n) = atx_level(body) {
            level = Some(n);
        } else if is_underline(body) {
            if was_text {
                out.unmanaged = Some("it uses underlined headings");
            }
        } else {
            after_text = is_paragraph(body);
        }

        let title = if level == Some(2) {
            atx_title(body)
        } else {
            String::new()
        };
        if matches!(level, Some(1 | 2)) {
            if let Some((title, line, head, from)) = open.take() {
                out.sections.push(Section {
                    title,
                    line,
                    head,
                    body: from..start,
                });
            }
        }
        if !title.is_empty() {
            open = Some((title, line_no, start, pos));
        } else if open.is_none() && !line.trim().is_empty() {
            out.outside += 1;
        }
    }
    if let Some((title, line, head, from)) = open {
        out.sections.push(Section {
            title,
            line,
            head,
            body: from..text.len(),
        });
    }
    if out.sections.len() > MAX_SECTIONS {
        out.unmanaged = Some("it has more than 300 sections");
    }
    out
}

// ---- editing ---------------------------------------------------------------

pub(crate) const MAX_TITLE: usize = 120;
/// Longer than any rule written by hand.
const MAX_BODY: usize = 64 * 1024;
pub(crate) const CHECK_FAILED: &str = "The edit check failed, so nothing was changed.";

/// The title as it will be written, or why it cannot be a heading.
pub(crate) fn check_title(title: &str) -> Result<&str, String> {
    let title = title.trim();
    if title.is_empty() {
        return Err("Give the rule a title.".into());
    }
    if title.contains(['\n', '\r']) || title.chars().count() > MAX_TITLE {
        return Err(format!(
            "A title is one line of at most {MAX_TITLE} characters."
        ));
    }
    // What is written must read back as this very title: "Title ##" would
    // lose its marks, for one.
    let probe = parse(&format!("## {title}\n"));
    if probe.sections.len() != 1 || probe.sections[0].title != title {
        return Err("That title cannot be written as a heading.".into());
    }
    Ok(title)
}

/// Why this text cannot be the text of one section, if so.
pub(crate) fn check_body(body: &str) -> Result<(), String> {
    if body.trim().is_empty() {
        return Err("Write the text of the rule.".into());
    }
    if body.len() > MAX_BODY {
        return Err("The text is too long for one rule.".into());
    }
    // Between two headings the text must stay one section, and the heading
    // after it must still be seen.
    let probe = parse(&format!("## a\n\n{body}\n\n## b\n"));
    if probe.unmanaged.is_some() {
        return Err("A line of only --- or === right under a line of text turns that text into a heading. Put an empty line between them.".into());
    }
    match probe.sections.len() {
        1 => Err("The text has a code block or an HTML comment that is never closed.".into()),
        2 if probe.outside == 0 => Ok(()),
        _ => Err("The text has a # or ## heading, which would split the rule in two. Use ### for headings inside a rule.".into()),
    }
}

/// The line ending this file uses.
fn eol(text: &str) -> &'static str {
    if text.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    }
}

/// The one section with this title. A title that is there twice cannot be
/// edited: which of the two is meant is not known.
fn one<'a>(parsed: &'a Parsed, key: &str) -> Result<Option<&'a Section>, String> {
    if let Some(why) = parsed.unmanaged {
        return Err(format!("The file is not managed here: {why}."));
    }
    let mut hits = parsed
        .sections
        .iter()
        .filter(|s| norm_title(&s.title) == key);
    match (hits.next(), hits.next()) {
        (Some(s), Some(_)) => Err(format!("The title \"{}\" is there twice.", s.title)),
        (hit, _) => Ok(hit),
    }
}

/// `text` with the section `title` holding `body`. A section that is there
/// gets the new text under its heading line, which stays as written. One
/// that is not is added at the end. Every other byte stays.
pub(crate) fn put_section(text: &str, title: &str, body: &str) -> Result<String, String> {
    let title = check_title(title)?;
    check_body(body)?;
    let nl = eol(text);
    let body = trim_body(body).replace('\n', nl);
    let parsed = parse(text);
    let out = match one(&parsed, &norm_title(title))? {
        Some(s) => {
            let mut new = String::new();
            // The heading can be the last line, without a line ending.
            if !text[..s.body.start].ends_with('\n') {
                new.push_str(nl);
            }
            new.push_str(nl);
            new.push_str(&body);
            new.push_str(nl);
            if s.body.end < text.len() {
                new.push_str(nl);
            }
            format!("{}{new}{}", &text[..s.body.start], &text[s.body.end..])
        }
        None => {
            let mut out = text.to_string();
            if text.trim_start_matches('\u{feff}').trim().is_empty() {
                // Nothing but spaces: the section is the whole file.
                out.truncate(text.len() - text.trim_start_matches('\u{feff}').len());
            } else {
                // One empty line before the new heading.
                let end = out.trim_end_matches(['\n', '\r']).len();
                for _ in out[end..].matches('\n').count()..2 {
                    out.push_str(nl);
                }
            }
            out.push_str(&format!("## {title}{nl}{nl}{body}{nl}"));
            out
        }
    };
    checked(text, out, title, Some(&body))
}

/// `text` without the section `title`: its heading line and its text go, and
/// every other byte stays.
pub(crate) fn remove_section(text: &str, title: &str) -> Result<String, String> {
    let parsed = parse(text);
    let Some(s) = one(&parsed, &norm_title(title))? else {
        return Ok(text.to_string());
    };
    let mut out = format!("{}{}", &text[..s.head], &text[s.body.end..]);
    if s.body.end == text.len() {
        // It was the last one: no empty lines are left hanging at the end.
        // The line before them stays as written, spaces at its end included.
        let mut keep = 0;
        let mut pos = 0;
        for line in out.split_inclusive('\n') {
            pos += line.len();
            if !line.trim().is_empty() {
                keep = pos;
            }
        }
        out.truncate(keep);
        if !out[bom(&out)..].is_empty() && !out.ends_with('\n') {
            out.push_str(eol(text));
        }
    }
    checked(text, out, title, None)
}

/// The net under every edit: the result is read again, and what is not the
/// section meant to change must be as it was.
fn checked(old: &str, new: String, title: &str, body: Option<&str>) -> Result<String, String> {
    if same_but(old, &new, &norm_title(title), body) {
        Ok(new)
    } else {
        Err(CHECK_FAILED.into())
    }
}

/// The lines with text that are not in the section `key`.
fn outside<'a>(text: &'a str, parsed: &Parsed, key: &str) -> Vec<&'a str> {
    let mut parts = Vec::new();
    // A mark at the very start is not a line of its own.
    let mut from = bom(text);
    for s in &parsed.sections {
        if norm_title(&s.title) == key {
            parts.push(&text[from..s.head]);
            from = s.body.end;
        }
    }
    parts.push(&text[from..]);
    parts
        .into_iter()
        .flat_map(str::lines)
        .filter(|l| !l.trim().is_empty())
        .collect()
}

/// `new` is `old` but for the section `key`, which now holds `body`, or is
/// gone when there is none.
fn same_but(old: &str, new: &str, key: &str, body: Option<&str>) -> bool {
    let (a, b) = (parse(old), parse(new));
    let others = |p: &Parsed| -> Vec<String> {
        p.sections
            .iter()
            .filter(|s| norm_title(&s.title) != key)
            .map(|s| s.title.clone())
            .collect()
    };
    if b.unmanaged.is_some() || others(&a) != others(&b) {
        return false;
    }
    if outside(old, &a, key) != outside(new, &b, key) {
        return false;
    }
    let mut mine = b.sections.iter().filter(|s| norm_title(&s.title) == key);
    match (body, mine.next(), mine.next()) {
        (Some(body), Some(s), None) => norm_body(&new[s.body.clone()]) == norm_body(body),
        (None, None, _) => true,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn titles(text: &str) -> Vec<String> {
        parse(text).sections.into_iter().map(|s| s.title).collect()
    }

    fn body<'a>(text: &'a str, title: &str) -> &'a str {
        let p = parse(text);
        let s = p.sections.iter().find(|s| s.title == title).unwrap();
        &text[s.body.clone()]
    }

    #[test]
    fn sections_end_at_the_next_heading_of_level_one_or_two() {
        let text = "# Title\nintro\n\n## One\na\n### Sub\nb\n## Two\nc\n# Other\nd\n## Three\ne";
        let p = parse(text);
        assert_eq!(titles(text), ["One", "Two", "Three"]);
        assert_eq!(body(text, "One"), "a\n### Sub\nb\n");
        assert_eq!(body(text, "Two"), "c\n");
        assert_eq!(body(text, "Three"), "e");
        // "# Title", "intro", "# Other" and "d" belong to no section.
        assert_eq!(p.outside, 4);
        assert_eq!(p.sections[0].line, 4);
        assert!(p.unmanaged.is_none());
    }

    #[test]
    fn headings_inside_code_blocks_are_text() {
        let text = "## Real\n```md\n## Not a heading\n# nor this\n```\n~~~~\n## still code\n~~~\n~~~~\nend\n    ## indented code\n## Next\n";
        assert_eq!(titles(text), ["Real", "Next"]);
        assert!(body(text, "Real").contains("## still code"));
        // Inline code that starts a line is not a fence.
        assert_eq!(titles("## A\n```x``` text\n## B\n"), ["A", "B"]);
    }

    #[test]
    fn frontmatter_bom_and_windows_line_endings() {
        let text = "\u{feff}---\r\npaths: src\r\n---\r\n## One\r\ntext\r\n## Two\r\n";
        let p = parse(text);
        assert_eq!(titles(text), ["One", "Two"]);
        assert_eq!(body(text, "One"), "text\r\n");
        assert_eq!((p.outside, p.sections[0].line), (0, 4));
        // The "---" lines of the frontmatter are not underlines.
        assert!(p.unmanaged.is_none());
    }

    #[test]
    fn a_first_line_of_dashes_that_never_closes_is_not_frontmatter() {
        // Closed by "---" or by "...": not content.
        assert_eq!(front_end("---\na: 1\n---\n## A\n"), 13);
        assert_eq!(front_end("---\na: 1\n...\n## A\n"), 13);
        let to_the_end = "\u{feff}---\r\na: 1\r\n---";
        assert_eq!(front_end(to_the_end), to_the_end.len());
        // Never closed, or not on the first line: the content starts at once.
        assert_eq!(front_end("---\na: 1\n## A\n"), 0);
        assert_eq!(front_end("\u{feff}---\n## A\n"), 3);
        assert_eq!(front_end("\n---\na: 1\n---\n"), 0);
        assert_eq!(front_end(""), 0);

        let text = "---\n\n## One\na\n\n## Two\nb\n";
        let p = parse(text);
        assert_eq!(titles(text), ["One", "Two"]);
        assert_eq!((p.outside, p.sections[0].line), (1, 3));
        assert!(p.unmanaged.is_none());
        // Such a file can be edited like any other.
        let new = put_section(text, "Two", "c").unwrap();
        assert_eq!(new, "---\n\n## One\na\n\n## Two\n\nc\n");
        let new = put_section(text, "Three", "d").unwrap();
        assert_eq!(titles(&new), ["One", "Two", "Three"]);
        assert_eq!(remove_section(text, "One").unwrap(), "---\n\n## Two\nb\n");
    }

    #[test]
    fn heading_shapes() {
        assert_eq!(
            titles("##No space\n## Closed ##\n##\n## C#\n  ## Indented\n"),
            ["Closed", "C#", "Indented"]
        );
        assert_eq!(titles("## Tab\there\n####### seven\n"), ["Tab\there"]);
        assert_eq!(norm_title("  Code   STYLE "), "code style");
    }

    #[test]
    fn underlined_headings_make_the_file_unmanaged() {
        assert!(parse("Title\n=====\n\n## A\n").unmanaged.is_some());
        assert!(parse("## A\nSub title\n---\ntext\n").unmanaged.is_some());
        // A rule line after a blank line, a list item, a heading or a table
        // row is only a line.
        for ok in [
            "## A\n\n---\n\ntext\n",
            "## A\n- item\n---\n",
            "## A\n---\n",
            "| a | b |\n|---|---|\n",
            "## A\n```\ntext\n---\n```\n",
        ] {
            assert!(parse(ok).unmanaged.is_none(), "{ok:?}");
        }
    }

    #[test]
    fn body_comparison_ignores_spacing_only() {
        assert_eq!(norm_body("\r\n\r\n- a  \r\n- b\r\n\r\n"), "- a\n- b");
        assert_eq!(norm_body("- a\n\n- b"), "- a\n\n- b");
        assert_ne!(norm_body("- a\n- b"), norm_body("- a\n- c"));
        assert_eq!(norm_body("\n \n"), "");
    }

    #[test]
    fn plain_lines_skip_code_blocks() {
        let text = "@a.md\n```\n@b.md\n```\ntext @c.md\n";
        assert_eq!(plain_lines(text), ["@a.md", "text @c.md"]);
    }

    #[test]
    fn empty_and_headingless_files() {
        let p = parse("");
        assert!(p.sections.is_empty() && p.outside == 0);
        let p = parse("just\ntext\n");
        assert_eq!((p.sections.len(), p.outside), (0, 2));
    }

    // ---- editing ---------------------------------------------------------

    #[test]
    fn put_replaces_only_the_text_of_its_section() {
        let text = "intro\n\n## One\n\nold a\nold b\n\n## Two\n\nkeep\n";
        let out = put_section(text, "one", "new\n").unwrap();
        assert_eq!(out, "intro\n\n## One\n\nnew\n\n## Two\n\nkeep\n");
        // The same text again changes nothing.
        assert_eq!(put_section(&out, "One", "new").unwrap(), out);

        // The last section, in a file that does not end with a line ending.
        let out = put_section("## One\na\n## Two\nb", "Two", "c\n\nd").unwrap();
        assert_eq!(out, "## One\na\n## Two\n\nc\n\nd\n");
        // A heading that is the very last line.
        let out = put_section("## One\na\n## Two", "Two", "c").unwrap();
        assert_eq!(out, "## One\na\n## Two\n\nc\n");
    }

    #[test]
    fn put_adds_a_new_section_at_the_end() {
        assert_eq!(
            put_section("## One\n\na\n", "Two", "b").unwrap(),
            "## One\n\na\n\n## Two\n\nb\n"
        );
        // No line ending at the end, and too many of them.
        assert_eq!(
            put_section("text", "Two", "b").unwrap(),
            "text\n\n## Two\n\nb\n"
        );
        assert_eq!(
            put_section("text\n\n\n", "Two", "b").unwrap(),
            "text\n\n\n## Two\n\nb\n"
        );
        // Under another "#" title it is still its own section.
        let out = put_section("# A\n\n## One\n\na\n\n# B\n\nb\n", "Two", "c").unwrap();
        assert_eq!(out, "# A\n\n## One\n\na\n\n# B\n\nb\n\n## Two\n\nc\n");
        assert_eq!(titles(&out), ["One", "Two"]);
        // An empty file, and one that does not exist yet.
        assert_eq!(put_section("", "One", "a").unwrap(), "## One\n\na\n");
        assert_eq!(put_section(" \n\n", "One", "a").unwrap(), "## One\n\na\n");
    }

    #[test]
    fn edits_keep_windows_line_endings_and_the_mark_at_the_start() {
        let text = "\u{feff}intro\r\n\r\n## One\r\n\r\na\r\n\r\n## Two\r\n\r\nb\r\n";
        let out = put_section(text, "One", "x\ny").unwrap();
        assert_eq!(
            out,
            "\u{feff}intro\r\n\r\n## One\r\n\r\nx\r\ny\r\n\r\n## Two\r\n\r\nb\r\n"
        );
        let out = put_section(text, "Three", "c").unwrap();
        assert_eq!(out, format!("{text}\r\n## Three\r\n\r\nc\r\n"));
        let out = remove_section(text, "One").unwrap();
        assert_eq!(out, "\u{feff}intro\r\n\r\n## Two\r\n\r\nb\r\n");
        // A file that only has the mark keeps it.
        assert_eq!(
            put_section("\u{feff}", "One", "a").unwrap(),
            "\u{feff}## One\n\na\n"
        );
    }

    #[test]
    fn remove_takes_the_heading_and_the_text_and_nothing_else() {
        let text = "intro\n\n## One\n\na\n\n## Two\n\nb\n\n## Three\n\nc\n";
        assert_eq!(
            remove_section(text, "two").unwrap(),
            "intro\n\n## One\n\na\n\n## Three\n\nc\n"
        );
        // The last one: no empty lines stay behind.
        assert_eq!(
            remove_section(text, "Three").unwrap(),
            "intro\n\n## One\n\na\n\n## Two\n\nb\n"
        );
        assert_eq!(remove_section("## One\n\na\n", "One").unwrap(), "");
        // What follows a "#" title after it is not part of the section.
        assert_eq!(
            remove_section("## One\n\na\n\n# Other\n\nd\n", "One").unwrap(),
            "# Other\n\nd\n"
        );
        // Not there: nothing changes.
        assert_eq!(remove_section(text, "Four").unwrap(), text);
    }

    #[test]
    fn titles_and_texts_that_would_break_the_file_are_refused() {
        for title in ["", "  ", "a\nb", "Title ##", &"x".repeat(121)] {
            assert!(put_section("", title, "text").is_err(), "{title:?}");
        }
        assert_eq!(check_title("  C# and F#  ").unwrap(), "C# and F#");
        assert!(check_title(&"x".repeat(120)).is_ok());

        let bad = [
            "",
            " \n",
            "a\n## Split\nb",
            "# Top\nb",
            "a\n```\nnever closed",
            "Text\n---\nmore",
        ];
        for body in bad {
            assert!(put_section("", "T", body).is_err(), "{body:?}");
        }
        let fine = [
            "### Sub\ntext",
            "```\n## not a heading\n```",
            "a\n\n---\n\nb",
            "- item\n- item",
        ];
        for body in fine {
            assert!(put_section("", "T", body).is_ok(), "{body:?}");
        }
        // A title that is there twice is not touched.
        let twice = "## One\na\n## One\nb\n";
        assert!(put_section(twice, "One", "c").is_err());
        assert!(remove_section(twice, "One").is_err());
        // Nor is a file with underlined headings.
        assert!(put_section("Title\n=====\n\n## One\na\n", "One", "c").is_err());
    }

    #[test]
    fn the_check_catches_an_edit_that_harms_the_rest() {
        let old = "intro\n\n## One\n\na\n\n## Two\n\nb\n";
        let good = "intro\n\n## One\n\nnew\n\n## Two\n\nb\n";
        assert!(same_but(old, good, "one", Some("new")));
        // Another section lost a line, lost its heading, or the text before
        // the first section changed.
        for harmed in [
            "intro\n\n## One\n\nnew\n\n## Two\n\n",
            "intro\n\n## One\n\nnew\n\nb\n",
            "other\n\n## One\n\nnew\n\n## Two\n\nb\n",
            // The section is there twice, or holds another text.
            "intro\n\n## One\n\nnew\n\n## One\n\nnew\n\n## Two\n\nb\n",
            "intro\n\n## One\n\nelse\n\n## Two\n\nb\n",
        ] {
            assert!(!same_but(old, harmed, "one", Some("new")), "{harmed:?}");
        }
        // A removal that left the section in, or took a neighbour too.
        assert!(same_but(old, "intro\n\n## Two\n\nb\n", "one", None));
        assert!(!same_but(old, good, "one", None));
        assert!(!same_but(old, "intro\n", "one", None));
    }

    #[test]
    fn headings_inside_html_blocks_are_text() {
        let text = "## Style\n\nUse plain words.\n\n<!--\n## Draft\n\n```\nNot ready yet.\n-->\n\n## Tests\n\nRun them.\n";
        assert_eq!(titles(text), ["Style", "Tests"]);
        assert!(body(text, "Style").contains("## Draft"));
        // A comment on one line opens nothing, and neither does text that
        // only mentions one.
        assert_eq!(
            titles("## A\n<!-- note -->\n## B\nsee <!-- this\n## C\n"),
            ["A", "B", "C"]
        );
        // The other blocks that run to a mark of their own.
        assert_eq!(titles("## A\n<PRE>\n## no\n</pre>\n## B\n"), ["A", "B"]);
        assert_eq!(
            titles("## A\n<script>\n## no\n</script> <!-- x -->\n## B\n"),
            ["A", "B"]
        );
        assert_eq!(
            titles("## A\n<?php\n## no\n?>\n<![CDATA[\n## no\n]]>\n## B\n"),
            ["A", "B"]
        );
        // "<prefix>" is not "<pre>", and a block four spaces in is code.
        assert_eq!(
            titles("## A\n<prefix>\n## B\n    <!--\n## C\n"),
            ["A", "B", "C"]
        );
        // Never closed: the rest of the file is the comment.
        assert_eq!(titles("## A\n<!--\n## B\n"), ["A"]);

        // Removing a rule takes its comment along, whole.
        assert_eq!(
            remove_section(text, "style").unwrap(),
            "## Tests\n\nRun them.\n"
        );
        // A comment in the text of a rule is fine. One that is left open
        // would swallow the rules after it.
        assert!(check_body("a\n\n<!--\n## hidden\n-->\n\nb").is_ok());
        assert!(check_body("a\n<!--\nb")
            .unwrap_err()
            .contains("never closed"));
        // What only counts outside code does not count in a comment either,
        // and a mark at the start of the file is not part of the first line.
        assert_eq!(
            plain_lines(
                "\u{feff}@a.md\n<!--\n@b.md\n-->\n<!-- @c.md -->\n```\n@d.md\n```\n@e.md\n"
            ),
            ["@a.md", "@e.md"]
        );
    }

    #[test]
    fn an_edit_leaves_spaces_at_line_ends_alone() {
        // In the text that is written.
        let body = "\n\nline one  \nline two\n\n```\ncode   \n```\n\n";
        assert_eq!(trim_body(body), "line one  \nline two\n\n```\ncode   \n```");
        assert_eq!(
            put_section("", "T", body).unwrap(),
            "## T\n\nline one  \nline two\n\n```\ncode   \n```\n"
        );
        assert_eq!(
            put_section("## T\r\n\r\nold\r\n", "t", "a  \nb").unwrap(),
            "## T\r\n\r\na  \r\nb\r\n"
        );
        // In the line before a last section that is removed.
        assert_eq!(
            remove_section("## One\n\nfirst line  \n\n  \n## Two\n\nb\n", "Two").unwrap(),
            "## One\n\nfirst line  \n"
        );
        assert_eq!(remove_section("## Two\n\nb\n", "Two").unwrap(), "");
        // With a mark at the start of the file.
        let bom = "\u{feff}## A\n\na\n\n## B\n\nb\n";
        assert_eq!(remove_section(bom, "A").unwrap(), "\u{feff}## B\n\nb\n");
        assert_eq!(remove_section(bom, "B").unwrap(), "\u{feff}## A\n\na\n");
        assert_eq!(
            remove_section("\u{feff}## A\n\na\n", "A").unwrap(),
            "\u{feff}"
        );
    }
}
