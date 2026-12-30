//! The real program in a temporary folder, and a client of it. Nothing here goes
//! near ~/.playdown*.

// Each test program takes what it needs of this.
#![allow(dead_code)]

use std::io::{Read, Write};
use std::net::TcpStream;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::time::{Duration, Instant};

/// An engine folder of the test's own. The engine in it is stopped, and the
/// folder removed, when the test ends, also when it fails.
pub struct Place(pub PathBuf);

impl Place {
    pub fn new(name: &str) -> Place {
        let dir = std::env::temp_dir().join(format!("pde-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let place = Place(dir);
        let _ = std::fs::remove_dir_all(place.person());
        std::fs::create_dir(place.person()).unwrap();
        place
    }

    /// The home folder of whoever uses it.
    pub fn person(&self) -> PathBuf {
        self.0.with_extension("person")
    }

    /// What it takes for Tailscale (`tests/remote.rs`).
    pub fn tailnet(&self) -> PathBuf {
        self.0.with_extension("tailnet")
    }

    pub fn command(&self, line: &str) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_playdown-engine"));
        command
            .args(line.split_whitespace())
            .env("HOME", self.person())
            .env("PLAYDOWN_ENGINE_HOME", &self.0)
            // Without a port of a test's own there is no Tailscale either.
            .env("PLAYDOWN_ENGINE_TAILNET", self.tailnet());
        command
    }

    pub fn run(&self, line: &str) -> Output {
        self.command(line).output().unwrap()
    }

    /// It worked: what it said.
    pub fn ok(&self, line: &str) -> String {
        let out = self.run(line);
        let (said, complained) = (
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr),
        );
        assert!(out.status.success(), "{line}: {said}{complained}");
        said.into_owned()
    }

    pub fn status(&self) -> serde_json::Value {
        serde_json::from_str(&self.ok("status --json")).unwrap()
    }

    pub fn pid(&self) -> i32 {
        self.status()["pid"].as_i64().expect("an engine that runs") as i32
    }

    /// The body of a GET on the engine's socket.
    pub fn get(&self, path: &str) -> (String, String) {
        let mut stream = UnixStream::connect(self.0.join("engine.sock")).unwrap();
        write!(
            stream,
            "GET {path} HTTP/1.1\r\nHost: whatever\r\nConnection: close\r\n\r\n"
        )
        .unwrap();
        let mut all = String::new();
        stream.read_to_string(&mut all).unwrap();
        let (head, body) = all.split_once("\r\n\r\n").unwrap();
        (head.lines().next().unwrap().to_string(), body.to_string())
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = self.run("stop");
        let _ = std::fs::remove_dir_all(&self.0);
        let _ = std::fs::remove_dir_all(self.person());
        let _ = std::fs::remove_dir_all(self.tailnet());
    }
}

pub fn alive(pid: i32) -> bool {
    unsafe { libc::kill(pid, 0) == 0 }
}

pub fn gone_within(pid: i32, limit: Duration) -> bool {
    let end = Instant::now() + limit;
    while alive(pid) {
        if Instant::now() > end {
            return false;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    true
}

/// Text as `input` takes it.
pub fn b64(text: &str) -> String {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.encode(text)
}

pub fn unb64(data: &str) -> String {
    use base64::Engine;
    let data = base64::engine::general_purpose::STANDARD.decode(data);
    String::from_utf8_lossy(&data.unwrap()).into_owned()
}

/// A client: a WebSocket by hand, so no package is needed for it.
pub struct Client<S>(pub S);

/// Playdown Desktop on the engine's socket. Dropping it is a Desktop that
/// crashed.
pub type Desktop = Client<UnixStream>;
/// A phone or a browser, over the engine's port.
pub type Phone = Client<TcpStream>;

/// What asks for a WebSocket, and then the head of the answer.
fn upgrade(stream: &mut (impl Read + Write), path: &str) -> String {
    write!(
        stream,
        "GET {path} HTTP/1.1\r\nHost: localhost\r\nConnection: Upgrade\r\n\
         Upgrade: websocket\r\nSec-WebSocket-Version: 13\r\n\
         Sec-WebSocket-Key: AAAAAAAAAAAAAAAAAAAAAA==\r\n\r\n"
    )
    .unwrap();
    let mut head = Vec::new();
    while !head.ends_with(b"\r\n\r\n") {
        let mut byte = [0];
        stream.read_exact(&mut byte).unwrap();
        head.push(byte[0]);
    }
    String::from_utf8(head).unwrap()
}

impl Phone {
    /// With its token; or why it does not get in.
    pub fn come_in(mut stream: TcpStream, token: &str) -> Result<Phone, String> {
        let head = upgrade(&mut stream, &format!("/ws?dt={token}"));
        if !head.starts_with("HTTP/1.1 101") {
            return Err(head);
        }
        Ok(Client(stream))
    }
}

impl Desktop {
    pub fn connect(place: &Place) -> Desktop {
        let mut desktop = Client(Desktop::stream(place));
        let hello = desktop.event("hello").unwrap();
        assert_eq!(
            hello["engine"]["caps"],
            serde_json::json!(["engine", "hold", "lost", "remote", "settings", "terminal"])
        );
        desktop
    }

    pub fn open(place: &Place) -> Desktop {
        let mut desktop = Client(Desktop::stream(place));
        desktop.event("hello").unwrap();
        desktop
    }

    pub fn stream(place: &Place) -> UnixStream {
        let mut stream = UnixStream::connect(place.0.join("engine.sock")).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(10)))
            .unwrap();
        let head = upgrade(&mut stream, "/ws?engine=1");
        assert!(head.starts_with("HTTP/1.1 101"));
        stream
    }
}

impl<S: Read + Write> Client<S> {
    /// The next message; `None` when the connection was closed.
    pub fn next(&mut self) -> Option<serde_json::Value> {
        loop {
            let mut head = [0; 2];
            self.0.read_exact(&mut head).ok()?;
            let size = match head[1] {
                126 => {
                    let mut size = [0; 2];
                    self.0.read_exact(&mut size).ok()?;
                    u16::from_be_bytes(size) as usize
                }
                127 => {
                    let mut size = [0; 8];
                    self.0.read_exact(&mut size).ok()?;
                    u64::from_be_bytes(size) as usize
                }
                size => size as usize,
            };
            let mut data = vec![0; size];
            self.0.read_exact(&mut data).ok()?;
            match head[0] & 0x0f {
                1 => return serde_json::from_slice(&data).ok(),
                8 => return None,
                _ => {}
            }
        }
    }

    pub fn event(&mut self, ev: &str) -> Option<serde_json::Value> {
        loop {
            let next = self.next()?;
            if next["ev"] == ev {
                return Some(next);
            }
        }
    }

    /// A command, and what it came to.
    pub fn ask(&mut self, cmd: &str, args: serde_json::Value) -> serde_json::Value {
        self.say(serde_json::json!({ "op": "rpc", "rid": cmd, "cmd": cmd, "args": args }));
        let answer = self.event("rpc_result").expect("an answer");
        assert_eq!((&answer["rid"], &answer["ok"]), (&cmd.into(), &true.into()));
        answer["result"].clone()
    }

    /// A command that is not done, and why.
    pub fn refused(&mut self, cmd: &str, args: serde_json::Value) -> String {
        self.say(serde_json::json!({ "op": "rpc", "rid": cmd, "cmd": cmd, "args": args }));
        let answer = self.event("rpc_result").expect("an answer");
        assert_eq!(
            (&answer["rid"], &answer["ok"]),
            (&cmd.into(), &false.into())
        );
        answer["error"].as_str().unwrap().to_string()
    }

    pub fn say(&mut self, what: serde_json::Value) {
        let text = what.to_string().into_bytes();
        let mut frame = vec![0x81];
        match text.len() {
            size @ ..126 => frame.push(0x80 | size as u8),
            size => {
                frame.push(0x80 | 127);
                frame.extend((size as u64).to_be_bytes());
            }
        }
        // A mask of zeros leaves the text as it is.
        frame.extend([0; 4]);
        frame.extend(text);
        self.0.write_all(&frame).unwrap();
    }
}
