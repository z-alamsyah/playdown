//! Bounded per-session output history, replayed when a client reattaches.

use std::collections::{BTreeMap, VecDeque};

pub struct Ring {
    buf: VecDeque<u8>,
    cap: usize,
    /// Older output has been dropped, so the front may be mid-line.
    cut: bool,
    /// DEC private modes the program set (`ESC [ ? n h/l`): mouse tracking,
    /// bracketed paste, the alternate screen. A program sets them once at
    /// start, so they scroll out of the history long before a replay.
    modes: BTreeMap<u16, bool>,
    /// Tail of the last chunk: a sequence can split across reads.
    carry: Vec<u8>,
}

impl Ring {
    pub fn new(cap: usize) -> Self {
        Ring {
            buf: VecDeque::with_capacity(cap.min(64 * 1024)),
            cap,
            cut: false,
            modes: BTreeMap::new(),
            carry: Vec::new(),
        }
    }

    pub fn push(&mut self, data: &[u8]) {
        let mut scan = std::mem::take(&mut self.carry);
        scan.extend_from_slice(data);
        scan_modes(&scan, &mut self.modes);
        self.carry = scan[scan.len() - scan.len().min(16)..].to_vec();

        if data.len() >= self.cap {
            self.buf.clear();
            self.buf.extend(&data[data.len() - self.cap..]);
            self.cut = true;
            return;
        }
        let over = (self.buf.len() + data.len()).saturating_sub(self.cap);
        if over > 0 {
            self.buf.drain(..over);
            self.cut = true;
        }
        self.buf.extend(data);
    }

    /// The kept output, then a sequence restoring the modes the program set.
    /// Once the oldest part has been dropped, start after the first newline
    /// so a replay doesn't begin inside an escape sequence or a multi-byte
    /// character.
    pub fn snapshot(&self) -> Vec<u8> {
        let all: Vec<u8> = self.buf.iter().copied().collect();
        let mut out = match all.iter().take(8192).position(|&b| b == b'\n') {
            Some(i) if self.cut => all[i + 1..].to_vec(),
            _ => all,
        };
        out.extend(mode_restore(&self.modes));
        out
    }
}

/// Record DEC private mode changes (`ESC [ ? n(;n)* h|l`).
fn scan_modes(buf: &[u8], modes: &mut BTreeMap<u16, bool>) {
    let mut i = 0;
    while i + 3 < buf.len() {
        if buf[i] == 0x1b && buf[i + 1] == b'[' && buf[i + 2] == b'?' {
            let mut j = i + 3;
            let mut params: Vec<u16> = Vec::new();
            let mut cur: u32 = 0;
            let mut has = false;
            while j < buf.len() {
                match buf[j] {
                    b'0'..=b'9' => {
                        cur = (cur * 10 + (buf[j] - b'0') as u32).min(65535);
                        has = true;
                    }
                    b';' => {
                        if has {
                            params.push(cur as u16);
                        }
                        cur = 0;
                        has = false;
                    }
                    b'h' | b'l' => {
                        if has {
                            params.push(cur as u16);
                        }
                        for p in params.drain(..) {
                            modes.insert(p, buf[j] == b'h');
                        }
                        i = j;
                        break;
                    }
                    _ => break,
                }
                j += 1;
            }
        }
        i += 1;
    }
}

/// The tracked modes that differ from a fresh terminal, as set sequences.
fn mode_restore(modes: &BTreeMap<u16, bool>) -> Vec<u8> {
    let mut out = Vec::new();
    for (p, on) in modes {
        let default_on = matches!(p, 7 | 12 | 25); // wrap, blink, cursor shown
        if *on != default_on {
            out.extend(format!("\x1b[?{p}{}", if *on { 'h' } else { 'l' }).bytes());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::Ring;

    #[test]
    fn keeps_everything_under_the_cap() {
        let mut r = Ring::new(16);
        r.push(b"abc\n");
        r.push(b"def");
        assert_eq!(r.snapshot(), b"abc\ndef");
    }

    #[test]
    fn drops_the_oldest_and_starts_on_a_new_line() {
        let mut r = Ring::new(10);
        r.push(b"\x1b[31mred\n"); // 9 bytes
        r.push(b"blue\n"); // over the cap: the front is cut mid-sequence
        assert_eq!(r.snapshot(), b"blue\n");
    }

    #[test]
    fn a_chunk_bigger_than_the_cap_keeps_its_tail() {
        let mut r = Ring::new(4);
        r.push(b"0123456789");
        assert_eq!(r.buf.iter().copied().collect::<Vec<_>>(), b"6789");
        // no newline in the cut buffer: hand back what there is
        assert_eq!(r.snapshot(), b"6789");
    }

    #[test]
    fn replay_restores_modes_set_long_ago() {
        let mut r = Ring::new(8);
        // mouse + bracketed paste on, cursor hidden, split across reads
        r.push(b"\x1b[?1000;20");
        r.push(b"04h\x1b[?25l");
        r.push(b"\x1b[?1000l");
        r.push(b"later\nnow"); // pushes all of that out of the history
        assert_eq!(r.snapshot(), b"now\x1b[?25l\x1b[?2004h");
    }
}
