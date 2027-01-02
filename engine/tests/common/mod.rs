//! The real program in a temporary folder, and a client of it. Nothing here goes
//! near ~/.playdown*.

// Each test program takes what it needs of this.
#![allow(dead_code)]

pub mod chat;
pub mod telegram;

use serde_json::{json, Value};
use std::ffi::OsStr;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::{Child, ChildStdin, ChildStdout, Command, Output, Stdio};
use std::sync::{Arc, Mutex};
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

    /// What it takes for Tailscale ([`Net`]).
    pub fn tailnet(&self) -> PathBuf {
        self.0.with_extension("tailnet")
    }

    pub fn command(&self, line: &str) -> Command {
        self.command_of(env!("CARGO_BIN_EXE_playdown-engine"), line)
    }

    /// Of an engine that is somewhere else.
    pub fn command_of(&self, program: impl AsRef<OsStr>, line: &str) -> Command {
        let mut command = Command::new(program);
        command
            .args(line.split_whitespace())
            .env("HOME", self.person())
            // Never those of whoever runs the tests.
            .env_remove("CLAUDE_CONFIG_DIR")
            .env_remove("CODEX_HOME")
            .env_remove("COPILOT_HOME")
            .env_remove("XDG_CONFIG_HOME")
            .env_remove("XDG_DATA_HOME")
            .env("PLAYDOWN_ENGINE_HOME", &self.0)
            // Without a port of a test's own there is no Tailscale either.
            .env("PLAYDOWN_ENGINE_TAILNET", self.tailnet())
            // Nor the real Telegram: nobody listens there.
            .env("PLAYDOWN_ENGINE_TELEGRAM", "http://127.0.0.1:9")
            // Nor a real browser, GitHub, or an app that is opened.
            .env("PLAYDOWN_ENGINE_BROWSER", self.0.join("browser"))
            .env("PLAYDOWN_ENGINE_UPDATES", "http://127.0.0.1:9")
            .env("PLAYDOWN_ENGINE_OPEN", "/usr/bin/false");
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

/// What GitHub has: its answer about releases, and the one file in them.
pub type Published = Arc<Mutex<(Value, Vec<u8>)>>;

/// A GitHub that answers with what is published now.
pub fn github() -> (String, Published) {
    let published = Published::default();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let at = format!("http://{}", listener.local_addr().unwrap());
    let all = published.clone();
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let mut lines = BufReader::new(&stream).lines().map_while(Result::ok);
            let asked = lines.next().unwrap_or_default();
            while lines.next().is_some_and(|line| !line.is_empty()) {}
            let all = all.lock().unwrap();
            let body = match asked.contains("/file ") {
                true => all.1.clone(),
                false => all.0.to_string().into_bytes(),
            };
            let head = "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length:";
            let _ = write!(stream, "{head} {}\r\n\r\n", body.len());
            let _ = stream.write_all(&body);
        }
    });
    (at, published)
}

/// A release with this file, as GitHub describes it.
pub fn released(tag: &str, name: &str, file: &[u8], at: &str) -> Value {
    let sum = ring::digest::digest(&ring::digest::SHA256, file);
    let sum: String = sum.as_ref().iter().map(|b| format!("{b:02x}")).collect();
    json!({ "tag_name": tag, "assets": [{
        "name": name, "size": file.len(),
        "digest": format!("sha256:{sum}"), "browser_download_url": format!("{at}/file"),
    }] })
}

/// Knows what it is asked here: where the computer is, and one HTTPS address.
const TAILSCALE: &str = r#"#!/bin/sh
cd "$(dirname "$0")"
echo "$*" >> asked
case "$*" in
'status --json')
  printf '{"BackendState":"Running","CertDomains":["mac.example.ts.net"],"TailscaleIPs":[""'
  while read -r ip; do printf ',"%s"' "$ip"; done < addresses
  echo ']}' ;;
'serve status --json') cat serve ;;
'serve --bg --https=443 '*)
  printf '{"TCP":{"443":{"HTTPS":true}},"Web":{"mac.example.ts.net:443":{"Handlers":{"/":{"Proxy":"%s"}}}}}' "$4" > serve ;;
'serve --https=443 --set-path=/ off') echo '{}' > serve ;;
*) echo "not known here: $*" >&2; exit 1 ;;
esac
"#;

/// An engine on a made-up tailnet, with a port of its own.
pub struct Net {
    pub place: Place,
    pub port: u16,
}

impl Net {
    pub fn new(name: &str, addresses: &str) -> Net {
        let place = Place::new(name);
        let dir = place.tailnet();
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(dir.join("tailscale"), TAILSCALE).unwrap();
        let may_run = std::fs::Permissions::from_mode(0o755);
        std::fs::set_permissions(dir.join("tailscale"), may_run).unwrap();
        std::fs::write(dir.join("serve"), "{}").unwrap();
        let port = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = port.local_addr().unwrap().port();
        let net = Net { place, port };
        net.is_at(addresses);
        net
    }

    /// Tailscale gives this computer these addresses from now on.
    pub fn is_at(&self, addresses: &str) {
        let file = self.place.tailnet().join("addresses");
        std::fs::write(file, format!("{addresses}\n").trim_start()).unwrap();
    }

    pub fn command(&self, line: &str) -> Command {
        let mut command = self.place.command(line);
        command.env("PLAYDOWN_ENGINE_PORT", self.port.to_string());
        command
    }

    /// A command that asks the person something.
    pub fn at_a_terminal(&self, line: &str) -> Terminal {
        let mut command = self.command(line);
        let command = command.stdin(Stdio::piped()).stdout(Stdio::piped());
        let mut runs = command.stderr(Stdio::null()).spawn().unwrap();
        Terminal {
            keys: runs.stdin.take().unwrap(),
            screen: BufReader::new(runs.stdout.take().unwrap()),
            runs,
        }
    }

    pub fn ok(&self, line: &str) -> String {
        let out = self.command(line).output().unwrap();
        let said = String::from_utf8_lossy(&out.stdout).into_owned();
        assert!(out.status.success(), "{line}: {said}{out:?}");
        said
    }

    pub fn connect(&self) -> std::io::Result<TcpStream> {
        let stream = TcpStream::connect(("127.0.0.1", self.port))?;
        stream.set_read_timeout(Some(Duration::from_secs(10)))?;
        Ok(stream)
    }

    pub fn post(&self, path: &str, body: Value) -> TcpStream {
        let mut stream = self.connect().unwrap();
        let body = body.to_string();
        let size = body.len();
        write!(stream, "POST {path} HTTP/1.1\r\nHost: x\r\nConnection: close\r\nContent-Length: {size}\r\n\r\n{body}").unwrap();
        stream
    }

    /// The head and the body of a GET at the port.
    pub fn get(&self, path: &str, more: &str) -> (String, Vec<u8>) {
        let mut stream = self.asks(path, more);
        let mut all = Vec::new();
        stream.read_to_end(&mut all).unwrap();
        let end = all.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
        let body = all.split_off(end + 4);
        (String::from_utf8(all).unwrap(), body)
    }

    /// `more`: lines for its head.
    pub fn asks(&self, path: &str, more: &str) -> TcpStream {
        let mut stream = self.connect().unwrap();
        let head = format!("GET {path} HTTP/1.1\r\nHost: x\r\nConnection: close\r\n{more}\r\n");
        stream.write_all(head.as_bytes()).unwrap();
        stream
    }

    /// A phone that was let in, and may only look from then on. `more`: what its
    /// address ends with.
    pub fn who_looks(&self, more: &str) -> Phone {
        let (id, token) = self.lets_in();
        self.ok(&format!("devices access {id} view"));
        self.phone(&format!("{token}{more}")).unwrap()
    }

    /// The ID and the token of a phone that was let in.
    pub fn lets_in(&self) -> (String, String) {
        let mut pair = self.at_a_terminal("pair");
        let code = pair.line("IN THE PLAYDOWN APP, code ");
        let code = code.split_whitespace().nth(5).unwrap().to_string();
        let phone = json!({ "code": code, "deviceName": "Phone", "platform": "x", "nonce": "0123456789abcdef" });
        let asks = self.post("/pair", phone);
        pair.line("asks to be let in");
        pair.types("y\n");
        let mut answer = String::new();
        std::io::Read::read_to_string(&mut { asks }, &mut answer).unwrap();
        let answer: Value = serde_json::from_str(answer.split_once("\r\n\r\n").unwrap().1).unwrap();
        assert!(pair.worked());
        let text = |key: &str| answer[key].as_str().unwrap().to_string();
        (text("deviceId"), text("token"))
    }

    /// A phone's connection, with its token.
    pub fn phone(&self, token: &str) -> Result<Phone, String> {
        Phone::come_in(self.connect().unwrap(), token)
    }
}

pub struct Terminal {
    runs: Child,
    keys: ChildStdin,
    screen: BufReader<ChildStdout>,
}

impl Terminal {
    /// The next line with this in it.
    pub fn line(&mut self, with: &str) -> String {
        loop {
            let mut line = String::new();
            let read = self.screen.read_line(&mut line).unwrap();
            assert!(read > 0, "no line with {with}");
            if line.contains(with) {
                return line;
            }
        }
    }

    pub fn types(&mut self, text: &str) {
        self.keys.write_all(text.as_bytes()).unwrap();
    }

    /// It ends, and all went well.
    pub fn worked(mut self) -> bool {
        self.runs.wait().unwrap().success()
    }
}

/// These groups, without those that only a Mac has when this is none.
pub fn caps(all: &[&str]) -> Value {
    let of_a_mac = |group: &str| matches!(group, "awake" | "update");
    let there = |group: &&&str| cfg!(target_os = "macos") || !of_a_mac(group);
    json!(all.iter().filter(there).collect::<Vec<_>>())
}

/// Every process that has `mark` in its command line.
pub fn running(mark: &str) -> Vec<String> {
    let out = Command::new("ps")
        .args(["-axo", "pid=,stat=,command="])
        .output();
    String::from_utf8_lossy(&out.unwrap().stdout)
        .lines()
        .filter(|line| line.contains(mark))
        .map(str::to_string)
        .collect()
}

/// Processes that ended and that the engine did not take note of.
pub fn zombies_of(engine: i32) -> Vec<String> {
    let out = Command::new("ps")
        .args(["-axo", "ppid=,stat=,pid="])
        .output();
    String::from_utf8_lossy(&out.unwrap().stdout)
        .lines()
        .filter(|line| {
            let mut of = line.split_whitespace();
            of.next() == Some(&engine.to_string()) && of.next().is_some_and(|s| s.contains('Z'))
        })
        .map(str::to_string)
        .collect()
}

pub fn until(what: &str, mut done: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(15);
    while !done() {
        assert!(Instant::now() < end, "waited in vain: {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// The next `network` line that is like this.
pub fn network(desktop: &mut Desktop, state: &str) -> Value {
    loop {
        let line = desktop.event("remote").unwrap()["line"].clone();
        if line["event"] == "network" && line["state"] == state {
            return line;
        }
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
    pub fn come_in(stream: TcpStream, token: &str) -> Result<Phone, String> {
        Phone::at(stream, &format!("/ws?dt={token}"))
    }

    pub fn at(mut stream: TcpStream, path: &str) -> Result<Phone, String> {
        let head = upgrade(&mut stream, path);
        if !head.starts_with("HTTP/1.1 101") {
            return Err(head);
        }
        Ok(Client(stream))
    }
}

impl Desktop {
    /// How long something may take from now on, in seconds.
    pub fn wait(&self, seconds: u64) {
        let limit = Some(Duration::from_secs(seconds));
        self.0.set_read_timeout(limit).unwrap();
    }

    /// Of an engine that is started, with a shell that has the made-up programs.
    pub fn start(net: &Net) -> Desktop {
        let started = net.command("start").env("SHELL", "/bin/sh").output();
        assert!(started.unwrap().status.success());
        Desktop::connect(&net.place)
    }

    pub fn connect(place: &Place) -> Desktop {
        let mut desktop = Client(Desktop::stream(place));
        let hello = desktop.event("hello").unwrap();
        let all = [
            "agents", "awake", "chat", "detail", "engine", "files", "group", "hold", "limits",
            "lost", "nodes", "preview", "quota", "remote", "row", "settings", "setup", "telegram",
            "terminal", "update", "usage", "voice",
        ];
        assert_eq!(hello["engine"]["caps"], caps(&all));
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
        self.send(what.to_string());
    }

    pub fn send(&mut self, text: String) {
        let text = text.into_bytes();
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
