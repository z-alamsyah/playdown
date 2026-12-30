//! How long the texts of a chat may be. They are counted as JavaScript does
//! (UTF-16), which is how they were cut before 2.0.

/// The longest texts that a client gets (CONTRACT.md, K4.5).
#[derive(Debug, PartialEq, Eq)]
pub struct Limits {
    pub answer: usize,
    /// What the person wrote, and a plan.
    pub message: usize,
    /// What a subagent reports.
    pub report: usize,
    pub output: usize,
    /// What a tool answers that is no command.
    pub result: usize,
    pub command: usize,
    pub diff_lines: usize,
    pub diff_line: usize,
}

pub const SHORT: Limits = Limits {
    answer: 8_000,
    message: 6_000,
    report: 3_000,
    output: 2_500,
    result: 1_500,
    command: 1_200,
    diff_lines: 60,
    diff_line: 300,
};

/// Nothing longer is kept in memory either: `ui_row` reads it from the files of
/// Claude Code.
pub const LONG: Limits = Limits {
    answer: 200_000,
    message: 64_000,
    report: 64_000,
    output: 16_000,
    result: 16_000,
    command: 16_000,
    diff_lines: 2_000,
    diff_line: 2_000,
};

/// For a text that is asked for as a whole.
pub const ALL: Limits = Limits {
    answer: usize::MAX,
    message: usize::MAX,
    report: usize::MAX,
    output: usize::MAX,
    result: usize::MAX,
    command: usize::MAX,
    diff_lines: usize::MAX,
    diff_line: usize::MAX,
};

/// The first `most` of a text. Never half a character.
pub fn head(text: &str, most: usize) -> &str {
    if text.len() <= most {
        return text;
    }
    let mut left = most;
    for (at, c) in text.char_indices() {
        match left.checked_sub(c.len_utf16()) {
            Some(rest) => left = rest,
            None => return &text[..at],
        }
    }
    text
}

pub fn clip(text: &str, most: usize) -> String {
    let head = head(text, most);
    if head.len() == text.len() {
        text.into()
    } else {
        format!("{head}…")
    }
}

/// A text as far as a client can get it, and whether it goes on.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Text {
    kept: String,
    /// How long `kept` is.
    len: usize,
    more: bool,
}

impl Text {
    pub fn new(text: &str, most: usize) -> Text {
        let mut new = Text::default();
        new.push(text, most);
        new
    }

    /// `most` is for the whole text, not for what is added.
    pub fn push(&mut self, text: &str, most: usize) {
        if self.more {
            return;
        }
        let head = head(text, most - self.len.min(most));
        self.kept.push_str(head);
        self.len += head.chars().map(char::len_utf16).sum::<usize>();
        self.more = head.len() < text.len();
    }

    pub fn cut(&self, most: usize) -> String {
        let head = head(&self.kept, most);
        if head.len() < self.kept.len() || self.more {
            format!("{head}…")
        } else {
            head.into()
        }
    }

    pub fn as_str(&self) -> &str {
        &self.kept
    }

    pub fn is_empty(&self) -> bool {
        self.kept.is_empty()
    }

    /// There is more of it than what is kept.
    pub fn goes_on(&self) -> bool {
        self.more
    }

    pub fn bytes(&self) -> usize {
        self.kept.capacity()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_is_cut_where_javascript_cuts_it() {
        assert_eq!(clip("hello", 5), "hello");
        assert_eq!(clip("hello!", 5), "hello…");
        // Two each in UTF-16, four in UTF-8.
        assert_eq!(clip("🙂🙂🙂", 6), "🙂🙂🙂");
        assert_eq!(clip("🙂🙂🙂", 4), "🙂🙂…");
        assert_eq!(clip("🙂🙂🙂", 5), "🙂🙂…", "never half of one");
        assert_eq!(clip("ééé", 2), "éé…");
        assert_eq!(clip("", 0), "");
    }

    #[test]
    fn a_text_that_grows_is_kept_up_to_its_limit() {
        let mut text = Text::new("abc", 6);
        text.push("de", 6);
        assert_eq!((text.cut(6), text.goes_on()), ("abcde".into(), false));
        text.push("fgh", 6);
        assert_eq!(text.as_str(), "abcdef");
        assert_eq!((text.cut(6), text.cut(2)), ("abcdef…".into(), "ab…".into()));
        text.push("i", 6);
        assert_eq!(text.as_str(), "abcdef", "nothing after a gap");
        assert_eq!(Text::new("🙂🙂", 3).cut(9), "🙂…");
    }
}
