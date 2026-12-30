//! `start --demo --scenario <name>`: the demo in trouble, or in a group, so
//! that a client can be tried there. Every run begins the same: in a folder of
//! its own, which is made anew each time.

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Scenario {
    /// Every connection breaks after a while, without a goodbye.
    Drop,
    /// The engine dies in the middle of the first turn.
    Crash,
    /// Whatever a client asks gets there late.
    Slow,
    /// Everyone is at work.
    Busy,
    /// An engine that can hardly do more than run.
    FewCaps,
    /// Nothing was ever opened.
    Empty,
    /// A chat of thousands of turns.
    Long,
    /// The engine crashed before: its sessions can be opened again.
    Lost,
    /// A Master with one Member.
    Group,
    /// The same, and the Member lets it only look.
    View,
    /// A Member.
    Member,
    /// A Member whose Master is off.
    MasterOff,
    /// A Member that is taken out while someone looks.
    Removed,
}

const NAMES: &[(&str, Scenario)] = &[
    ("drop", Scenario::Drop),
    ("crash", Scenario::Crash),
    ("slow", Scenario::Slow),
    ("busy", Scenario::Busy),
    ("few-caps", Scenario::FewCaps),
    ("empty", Scenario::Empty),
    ("long", Scenario::Long),
    ("lost", Scenario::Lost),
    ("group", Scenario::Group),
    ("view", Scenario::View),
    ("member", Scenario::Member),
    ("master-off", Scenario::MasterOff),
    ("removed", Scenario::Removed),
];

impl Scenario {
    pub fn named(name: &str) -> Result<Scenario, String> {
        let known = NAMES.iter().find(|(known, _)| *known == name);
        known.map(|(_, scenario)| *scenario).ok_or_else(|| {
            let names: Vec<_> = NAMES.iter().map(|(name, _)| *name).collect();
            format!("--scenario needs one of: {}", names.join(", "))
        })
    }

    pub fn name(self) -> &'static str {
        NAMES
            .iter()
            .find(|(_, scenario)| *scenario == self)
            .map_or("", |(name, _)| name)
    }
}

/// What the made-up Playdown has to be told for it (`tests/fake_bridge.py`).
#[cfg(feature = "demo")]
pub fn switches(scenario: Option<Scenario>) -> &'static [(&'static str, &'static str)] {
    match scenario {
        Some(Scenario::Crash) => &[("FAKE_CRASH", "1")],
        Some(Scenario::Busy) => &[("FAKE_BUSY", "1")],
        Some(Scenario::Empty) => &[("FAKE_EMPTY", "1")],
        Some(Scenario::Long) => &[("FAKE_LONG", "3000")],
        Some(Scenario::Lost) => &[("FAKE_LOST", "1")],
        _ => &[],
    }
}

/// A connection on the engine's socket that is made worse on purpose.
#[cfg(feature = "demo")]
pub mod line {
    use super::Scenario;
    use std::collections::VecDeque;
    use std::future::Future;
    use std::io::{Error, ErrorKind, Result};
    use std::pin::Pin;
    use std::task::{ready, Context, Poll};
    use std::time::Duration;
    use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
    use tokio::net::UnixStream;
    use tokio::time::{sleep_until, Instant, Sleep};

    /// Long enough for a client to have shown everything, and to be at work.
    const BREAKS_AFTER: Duration = Duration::from_secs(8);
    const LATE: Duration = Duration::from_millis(1500);

    pub struct Line {
        stream: UnixStream,
        breaks: Option<Pin<Box<Sleep>>>,
        late: Option<Late>,
    }

    /// What came in and when it may be read. All of it equally late, so nothing
    /// changes places, and ten questions take no longer than one.
    struct Late {
        parts: VecDeque<(Instant, Vec<u8>)>,
        wait: Pin<Box<Sleep>>,
        closed: bool,
    }

    pub fn line(stream: UnixStream, scenario: Option<Scenario>) -> Line {
        let breaks = (scenario == Some(Scenario::Drop))
            .then(|| Box::pin(sleep_until(Instant::now() + BREAKS_AFTER)));
        let late = (scenario == Some(Scenario::Slow)).then(|| Late {
            parts: VecDeque::new(),
            wait: Box::pin(sleep_until(Instant::now())),
            closed: false,
        });
        Line {
            stream,
            breaks,
            late,
        }
    }

    impl AsyncRead for Line {
        fn poll_read(
            mut self: Pin<&mut Self>,
            cx: &mut Context<'_>,
            buf: &mut ReadBuf<'_>,
        ) -> Poll<Result<()>> {
            let line = &mut *self;
            if let Some(breaks) = &mut line.breaks {
                if breaks.as_mut().poll(cx).is_ready() {
                    return Poll::Ready(Err(Error::from(ErrorKind::ConnectionReset)));
                }
            }
            let Some(late) = &mut line.late else {
                return Pin::new(&mut line.stream).poll_read(cx, buf);
            };
            while !late.closed {
                let mut part = [0; 16 * 1024];
                let mut part = ReadBuf::new(&mut part);
                match Pin::new(&mut line.stream).poll_read(cx, &mut part) {
                    Poll::Ready(Ok(())) if part.filled().is_empty() => late.closed = true,
                    Poll::Ready(Ok(())) => {
                        let at = Instant::now() + LATE;
                        late.parts.push_back((at, part.filled().to_vec()));
                    }
                    Poll::Ready(Err(e)) => return Poll::Ready(Err(e)),
                    Poll::Pending => break,
                }
            }
            let Some((at, part)) = late.parts.front_mut() else {
                return match late.closed {
                    true => Poll::Ready(Ok(())),
                    false => Poll::Pending,
                };
            };
            if *at > Instant::now() {
                late.wait.as_mut().reset(*at);
                ready!(late.wait.as_mut().poll(cx));
            }
            let fits = part.len().min(buf.remaining());
            buf.put_slice(&part[..fits]);
            part.drain(..fits);
            if part.is_empty() {
                late.parts.pop_front();
            }
            Poll::Ready(Ok(()))
        }
    }

    impl AsyncWrite for Line {
        fn poll_write(
            mut self: Pin<&mut Self>,
            cx: &mut Context<'_>,
            data: &[u8],
        ) -> Poll<Result<usize>> {
            Pin::new(&mut self.stream).poll_write(cx, data)
        }
        fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Result<()>> {
            Pin::new(&mut self.stream).poll_flush(cx)
        }
        fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Result<()>> {
            Pin::new(&mut self.stream).poll_shutdown(cx)
        }
    }
}
