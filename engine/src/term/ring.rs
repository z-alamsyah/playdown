//! The last output of one terminal, for everyone who shows it. Each of them
//! reads on from its own place, so there is one copy however many there are, and
//! a client that is slow holds up nobody.

use std::collections::{BTreeMap, VecDeque};

/// What is kept of a terminal.
pub const KEPT: usize = 512 * 1024;

/// What a client gets to begin with, where it is: there can be much of it.
pub struct Replay<'a> {
    last: [&'a [u8]; 2],
    modes: Vec<u8>,
}

impl Replay<'_> {
    pub fn parts(&self) -> [&[u8]; 3] {
        [self.last[0], self.last[1], &self.modes]
    }
}

#[derive(Default)]
pub struct Ring {
    buf: VecDeque<u8>,
    /// How many bytes there ever were: the place after the newest.
    end: u64,
    /// DEC private modes the program set (`ESC [ ? n h/l`): mouse, bracketed
    /// paste, the alternate screen. A program says them once, when it starts, so
    /// they are long gone from `buf` when someone comes to look.
    modes: BTreeMap<u16, bool>,
    /// The end of the last chunk: a sequence can be split across two.
    carry: Vec<u8>,
}

impl Ring {
    pub fn push(&mut self, data: &[u8]) {
        let mut scan = std::mem::take(&mut self.carry);
        scan.extend_from_slice(data);
        scan_modes(&scan, &mut self.modes);
        self.carry = scan[scan.len() - scan.len().min(16)..].to_vec();

        self.end += data.len() as u64;
        let data = &data[data.len().saturating_sub(KEPT)..];
        // Room first: the buffer never grows past what is kept.
        let over = (self.buf.len() + data.len()).saturating_sub(KEPT);
        self.buf.drain(..over);
        let len = self.buf.len() + data.len();
        if len > self.buf.capacity() {
            let room = len.max(self.buf.capacity() * 2).min(KEPT);
            self.buf.reserve_exact(room - self.buf.len());
        }
        self.buf.extend(data);
    }

    pub fn end(&self) -> u64 {
        self.end
    }

    /// What came after `at`, `most` bytes of it. `None`: some of that is gone.
    pub fn after(&self, at: u64, most: usize) -> Option<Vec<u8>> {
        let missing = (self.end - at) as usize;
        let from = self.buf.len().checked_sub(missing)?;
        Some(self.parts(from, missing.min(most)).concat())
    }

    /// The last `most` bytes, and what restores the modes that the program has
    /// set. When older output is left out it begins on a new line, not inside an
    /// escape sequence or a character.
    pub fn replay(&self, most: usize) -> Replay<'_> {
        let mut from = self.buf.len().saturating_sub(most);
        if self.end > (self.buf.len() - from) as u64 {
            let line = self.buf.range(from..).take(8192).position(|&b| b == b'\n');
            from += line.map_or(0, |at| at + 1);
        }
        Replay {
            last: self.parts(from, self.buf.len() - from),
            modes: mode_restore(&self.modes),
        }
    }

    /// Does a full-screen program (vim, less, htop) have the screen?
    pub fn on_alternate_screen(&self) -> bool {
        [1049, 1047, 47]
            .iter()
            .any(|mode| self.modes.get(mode) == Some(&true))
    }

    fn parts(&self, from: usize, len: usize) -> [&[u8]; 2] {
        let (a, b) = self.buf.as_slices();
        let (end, cut) = (from + len, a.len());
        [
            &a[from.min(cut)..end.min(cut)],
            &b[from.saturating_sub(cut)..end.saturating_sub(cut)],
        ]
    }
}

/// Record DEC private mode changes (`ESC [ ? n(;n)* h|l`).
fn scan_modes(buf: &[u8], modes: &mut BTreeMap<u16, bool>) {
    let mut rest = buf;
    while let Some(at) = rest.windows(3).position(|w| w == b"\x1b[?") {
        rest = &rest[at + 3..];
        let digits = rest
            .iter()
            .take_while(|b| b.is_ascii_digit() || **b == b';')
            .count();
        let on = match rest.get(digits) {
            Some(b'h') => true,
            Some(b'l') => false,
            _ => continue,
        };
        for mode in rest[..digits].split(|b| *b == b';') {
            if let Ok(mode) = std::str::from_utf8(mode).unwrap_or_default().parse() {
                modes.insert(mode, on);
            }
        }
    }
}

/// The modes that are not as in a fresh terminal, as sequences that set them.
fn mode_restore(modes: &BTreeMap<u16, bool>) -> Vec<u8> {
    let mut out = String::new();
    for (mode, on) in modes {
        let at_first = matches!(mode, 7 | 12 | 25); // wrap, blink, cursor shown
        if *on != at_first {
            out += &format!("\x1b[?{mode}{}", if *on { 'h' } else { 'l' });
        }
    }
    out.into_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with(chunks: &[&[u8]]) -> Ring {
        let mut ring = Ring::default();
        for chunk in chunks {
            ring.push(chunk);
        }
        ring
    }

    fn replay(ring: &Ring, most: usize) -> Vec<u8> {
        ring.replay(most).parts().concat()
    }

    #[test]
    fn everyone_reads_on_from_their_own_place() {
        let mut ring = with(&[b"abc\n", b"def"]);
        assert_eq!(replay(&ring, KEPT), b"abc\ndef");
        let at = ring.end();
        assert_eq!(ring.after(at, 10).unwrap(), b"");
        ring.push(b"ghi");
        ring.push(b"jkl");
        assert_eq!(ring.after(at, 4).unwrap(), b"ghij");
        assert_eq!(ring.after(at + 4, 4).unwrap(), b"kl");
        assert_eq!(ring.after(0, 100).unwrap(), b"abc\ndefghijkl");
    }

    #[test]
    fn what_is_kept_is_bounded_and_who_is_too_far_behind_is_told() {
        let mut ring = with(&[b"first\n"]);
        let line = [b"0123456789abcde\n".as_slice(); 64].concat();
        for _ in 0..(KEPT / line.len() + 3) {
            ring.push(&line);
        }
        assert_eq!(ring.buf.len(), KEPT);
        assert!(ring.buf.capacity() <= KEPT, "{}", ring.buf.capacity());
        assert_eq!(ring.after(0, 10), None);
        let oldest = ring.end() - KEPT as u64;
        assert!(ring.after(oldest, 10).is_some());
        assert_eq!(ring.after(oldest - 1, 10), None);
        // More at once than is kept.
        ring.push(&vec![b'x'; KEPT + 10]);
        assert_eq!(replay(&ring, KEPT).len(), KEPT, "no new line: as it is");
    }

    #[test]
    fn a_replay_that_leaves_something_out_begins_on_a_new_line() {
        let ring = with(&[b"\x1b[31mred\n", b"blue\nlast"]);
        assert_eq!(replay(&ring, 12), b"blue\nlast");
        assert_eq!(replay(&ring, KEPT), b"\x1b[31mred\nblue\nlast");
        assert_eq!(replay(&ring, 4), b"last", "no new line in it");
    }

    #[test]
    fn the_two_halves_of_the_buffer_are_one_text() {
        let mut ring = Ring::default();
        for n in 0..(KEPT / 7 + 100_000) {
            ring.push(format!("{n:06}\n").as_bytes());
        }
        let all = String::from_utf8(replay(&ring, KEPT)).unwrap();
        let numbers: Vec<usize> = all.lines().map(|line| line.parse().unwrap()).collect();
        assert!(numbers.windows(2).all(|pair| pair[1] == pair[0] + 1));
        assert_eq!(numbers.last(), Some(&(KEPT / 7 + 99_999)));
        let at = ring.end() - 300_000;
        assert_eq!(ring.after(at, KEPT).unwrap().len(), 300_000);
    }

    #[test]
    fn modes_that_were_set_long_ago_are_restored() {
        let mut ring = with(&[b"\x1b[?1000;20", b"04h\x1b[?25l\x1b[?1049h", b"\x1b[?1000l"]);
        assert!(ring.on_alternate_screen());
        ring.push(&vec![b'.'; KEPT]);
        ring.push(b"\nnow");
        assert!(replay(&ring, 100).ends_with(b"now\x1b[?25l\x1b[?1049h\x1b[?2004h"));
        ring.push(b"\x1b[?1049l");
        assert!(!ring.on_alternate_screen());
    }

    #[test]
    fn what_only_looks_like_a_mode_is_none() {
        let mut modes = BTreeMap::new();
        scan_modes(
            b"\x1b[?25$p \x1b[?;h \x1b[?99999999h \x1b[?7m \x1b[?1h\x1b[?",
            &mut modes,
        );
        assert_eq!(modes.into_iter().collect::<Vec<_>>(), [(1, true)]);
    }
}
