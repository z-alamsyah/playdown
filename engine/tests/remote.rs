//! Remote access on the real program: the port, who gets in, and the command
//! line for it. Tailscale is a made-up one; the real one is never asked.
#![cfg(feature = "demo")]

mod common;

use common::{b64, unb64, Desktop, Phone, Place};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{IpAddr, TcpListener, TcpStream, UdpSocket};
use std::os::unix::fs::PermissionsExt;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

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

struct Net {
    place: Place,
    port: u16,
}

impl Net {
    fn new(name: &str, addresses: &str) -> Net {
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
    fn is_at(&self, addresses: &str) {
        let file = self.place.tailnet().join("addresses");
        std::fs::write(file, format!("{addresses}\n").trim_start()).unwrap();
    }

    fn command(&self, line: &str) -> Command {
        let mut command = self.place.command(line);
        command.env("PLAYDOWN_ENGINE_PORT", self.port.to_string());
        command
    }

    fn ok(&self, line: &str) -> String {
        let out = self.command(line).output().unwrap();
        let said = String::from_utf8_lossy(&out.stdout).into_owned();
        assert!(out.status.success(), "{line}: {said}{out:?}");
        said
    }

    fn connect(&self) -> std::io::Result<TcpStream> {
        let stream = TcpStream::connect(("127.0.0.1", self.port))?;
        stream.set_read_timeout(Some(Duration::from_secs(10)))?;
        Ok(stream)
    }

    fn post(&self, path: &str, body: Value) -> TcpStream {
        let mut stream = self.connect().unwrap();
        let body = body.to_string();
        let size = body.len();
        write!(stream, "POST {path} HTTP/1.1\r\nHost: x\r\nConnection: close\r\nContent-Length: {size}\r\n\r\n{body}").unwrap();
        stream
    }

    /// A phone's connection, with its token.
    fn phone(&self, token: &str) -> Result<Phone, String> {
        Phone::come_in(self.connect().unwrap(), token)
    }
}

fn until(what: &str, mut done: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(15);
    while !done() {
        assert!(Instant::now() < end, "waited in vain: {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// The next `network` line that is like this.
fn network(desktop: &mut Desktop, state: &str) -> Value {
    loop {
        let line = desktop.event("remote").unwrap()["line"].clone();
        if line["event"] == "network" && line["state"] == state {
            return line;
        }
    }
}

fn body(mut stream: TcpStream) -> Value {
    let mut all = String::new();
    stream.read_to_string(&mut all).unwrap();
    serde_json::from_str(all.split_once("\r\n\r\n").unwrap().1).unwrap()
}

/// Reads until the other side ends it.
fn ends(mut stream: TcpStream) -> bool {
    let end = Instant::now() + Duration::from_secs(5);
    let mut rest = [0; 4096];
    while Instant::now() < end {
        if matches!(stream.read(&mut rest), Ok(0) | Err(_)) {
            return Instant::now() < end;
        }
    }
    false
}

/// Where this computer is on the network around it. Nothing is sent for it.
fn on_the_lan() -> Option<IpAddr> {
    let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect("192.0.2.1:9").ok()?;
    let ip = socket.local_addr().ok()?.ip();
    (!ip.is_loopback() && !ip.is_unspecified()).then_some(ip)
}

#[test]
fn the_port_comes_and_goes_with_tailscale() {
    let net = Net::new("port", "");
    net.ok("start");
    let mut desktop = Desktop::connect(&net.place);
    assert!(net.connect().is_err(), "nobody asked for a port");

    let on = json!({ "key": "remoteAccess", "value": true });
    desktop.ask("settings_set", on.clone());
    let why = network(&mut desktop, "error");
    assert_eq!(why["error"], "Tailscale is not running.");
    assert!(net.connect().is_err());
    // Pairing says why, instead of codes that lead nowhere.
    desktop.say(json!({ "op": "rpc", "rid": 1, "cmd": "remote_pair", "args": { "open": true } }));
    let answer = desktop.event("rpc_result").unwrap();
    assert_eq!(answer["error"], "Tailscale is not running.");

    net.is_at("127.0.0.1");
    let there = network(&mut desktop, "ready");
    assert_eq!(there["url"], format!("http://127.0.0.1:{}/", net.port));
    let waiting = net.connect().unwrap();
    // Tailscale is switched off: whoever is connected is cut off too.
    net.is_at("");
    network(&mut desktop, "error");
    assert!(ends(waiting));
    assert!(net.connect().is_err());

    net.is_at("127.0.0.1");
    network(&mut desktop, "ready");
    let waiting = net.connect().unwrap();
    desktop.ask(
        "settings_set",
        json!({ "key": "remoteAccess", "value": false }),
    );
    assert!(ends(waiting));
    assert!(net.connect().is_err());

    // Someone else has the port.
    let other = TcpListener::bind(("127.0.0.1", net.port)).unwrap();
    desktop.ask("settings_set", on);
    let why = network(&mut desktop, "error");
    let what = format!("Port {} is used by another program.", net.port);
    assert_eq!(why["error"], what);
    drop(other);
    network(&mut desktop, "ready");
    // An engine that ends lets go of its port, and of the connections.
    let waiting = net.connect().unwrap();
    net.ok("stop");
    assert!(ends(waiting));
    assert!(net.connect().is_err());
}

/// Rule H5 of the plan: Tailscale and this computer, and nobody else.
#[test]
fn the_network_around_cannot_get_in() {
    let Some(lan) = on_the_lan() else {
        println!("this computer is on no network: nothing to test");
        return;
    };
    let net = Net::new("lan", "127.0.0.1");
    net.ok("start");
    net.ok("remote on");
    assert!(net.connect().is_ok());
    assert!(
        TcpStream::connect((lan, net.port)).is_err(),
        "open at {lan}"
    );

    // Even should the port be open at such an address: who comes over it is
    // not from the tailnet.
    net.is_at(&format!("127.0.0.1\n{lan}"));
    let mut answered = true;
    until("the port at the other address", || {
        let Ok(mut stream) = TcpStream::connect((lan, net.port)) else {
            return false;
        };
        let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
        let _ = write!(
            stream,
            "GET /info HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n"
        );
        let mut said = Vec::new();
        let _ = stream.read_to_end(&mut said);
        answered = !said.is_empty();
        true
    });
    assert!(!answered, "someone on the network got an answer");
}

#[test]
fn a_phone_is_let_in_at_a_terminal_and_removed_there() {
    let net = Net::new("pair", "127.0.0.1");
    let refused = net.command("pair").output().unwrap();
    assert!(!refused.status.success());
    // Before the engine runs: for its next start.
    assert!(net.ok("remote on").starts_with("Remote access: on\n"));
    net.ok("start");
    let there = format!("http://127.0.0.1:{}/", net.port);
    assert!(net.ok("remote").contains(&there));
    assert_eq!(
        net.ok("devices"),
        "No device is paired: playdown-engine pair\n"
    );

    let mut pair = net.command("pair");
    let pair = pair.stdin(Stdio::piped()).stdout(Stdio::piped());
    let mut pair = pair.stderr(Stdio::null()).spawn().unwrap();
    let mut keys = pair.stdin.take().unwrap();
    let mut screen = BufReader::new(pair.stdout.take().unwrap());
    let mut line = |with: &str| loop {
        let mut line = String::new();
        assert!(
            screen.read_line(&mut line).unwrap() > 0,
            "no line with {with}"
        );
        if line.contains(with) {
            return line;
        }
    };
    let code = line("IN THE PLAYDOWN APP, code ");
    let code = code.split_whitespace().nth(5).unwrap().to_string();
    let phone = json!({ "code": code, "deviceName": "Phone", "platform": "Android 14", "nonce": "0123456789abcdef" });
    let asks = net.post("/pair", phone);
    line("\"Phone\" (Android 14) asks to be let in. It has to show the same number: ");
    keys.write_all(b"what?\ny\n").unwrap();
    let answer = body(asks);
    assert_eq!(answer["access"], "full");
    line("\"Phone\" is paired. It may do everything.");
    assert!(pair.wait().unwrap().success());

    // The code was for one device only.
    let mut desktop = Desktop::connect(&net.place);
    let state = desktop.ask("remote_state", json!({}));
    let lines = state["lines"].as_array().unwrap();
    assert!(lines
        .iter()
        .any(|l| l["event"] == "pairing" && l["open"] == false));

    // It opens a terminal and types in it, with no Desktop there.
    drop(desktop);
    let token = answer["token"].as_str().unwrap();
    let mut phone = net.phone(token).unwrap();
    let hello = phone.event("hello").unwrap();
    assert!(hello.get("engine").is_none(), "as before: {hello}");
    let folder = net.place.person();
    let folder = phone.ask("workspace_open", json!({ "path": folder }))["ws"].clone();
    phone.say(json!({ "op": "open", "ws": folder }));
    let term = loop {
        let list = phone.event("sessions").unwrap();
        if let Some(row) = list["sessions"].get(0) {
            break row["id"].clone();
        }
    };
    phone.say(json!({ "op": "attach", "id": term }));
    let typed = b64("echo he''re\r");
    phone.say(json!({ "op": "input", "id": term, "data": typed }));
    let mut screen = String::new();
    while !screen.contains("here") {
        let event = phone.next().unwrap();
        if matches!(event["ev"].as_str(), Some("scrollback" | "output")) {
            screen += &unb64(event["data"].as_str().unwrap());
        }
    }

    // One that knows the new messages gets those that are not for the computer
    // itself only.
    let more = format!("{token}&engine=1");
    let mut new = net.phone(&more).unwrap();
    let hello = new.event("hello").unwrap();
    let groups = json!(["engine", "lost", "settings", "terminal"]);
    assert_eq!(hello["engine"]["caps"], groups);
    let opened = new.ask("term_open", json!({ "ws": folder }));
    assert!(opened["id"].is_string());
    let here = "only on the computer itself";
    for cmd in ["engine_stop", "engine_hold", "remote_pair", "remote_state"] {
        assert_eq!(new.refused(cmd, json!({})), here);
    }
    let on = json!({ "key": "remoteHttps", "value": true });
    assert_eq!(new.refused("settings_set", on.clone()), here);

    let id = answer["deviceId"].as_str().unwrap();
    let list = net.ok("devices");
    assert_eq!(list, format!("{id}  Phone  (app, Android 14, online)\n"));
    net.ok(&format!("devices access {} view", &id[..6]));
    assert_eq!(phone.event("bye").unwrap()["why"], "access");
    assert_eq!(new.event("bye").unwrap()["why"], "access");
    let mut looks = net.phone(&more).unwrap();
    let hello = looks.event("hello").unwrap();
    assert_eq!(hello["view_only"], true);
    assert_eq!(hello["engine"]["caps"], json!([]));
    for (cmd, args) in [
        ("term_open", json!({ "ws": folder })),
        ("settings_set", on),
        ("engine_status", json!({})),
    ] {
        assert_eq!(looks.refused(cmd, args), "this device is view-only");
    }
    assert_eq!(looks.refused("engine_stop", json!({})), here);
    net.ok(&format!("devices rename {id} Tablet"));
    assert!(net
        .ok("devices")
        .contains("Tablet  (app, Android 14, may look only, "));
    // Without an engine too.
    net.ok("stop");
    assert!(net.ok("devices").contains("Tablet"));
    net.ok(&format!("devices revoke {id}"));
    assert_eq!(
        net.ok("devices"),
        "No device is paired: playdown-engine pair\n"
    );
    net.ok("start");
    until("the port", || net.connect().is_ok());
    let refused = net.phone(token).err().unwrap();
    assert!(refused.starts_with("HTTP/1.1 401"), "{refused}");
}

#[test]
fn tailscale_gets_and_loses_an_https_address() {
    let net = Net::new("https", "127.0.0.1");
    net.ok("start");
    let serves = || std::fs::read_to_string(net.place.tailnet().join("serve")).unwrap();
    assert!(net
        .ok("remote on")
        .contains("HTTPS address for browsers: off\n"));
    let said = net.ok("remote https on");
    let line = "HTTPS address for browsers: https://mac.example.ts.net/\n";
    assert!(said.contains(line), "{said}");
    assert!(serves().contains(&format!("http://127.0.0.1:{}", net.port)));
    // A restart leaves it where a phone has it on its home screen.
    net.ok("stop");
    assert!(serves().contains("127.0.0.1"));
    net.ok("start");
    until("the address", || net.ok("remote").contains(line));
    net.ok("remote https off");
    until("the address to go", || !serves().contains("127.0.0.1"));
    net.ok("remote https on");
    net.ok("remote off");
    until("the address to go", || !serves().contains("127.0.0.1"));
    assert!(net.connect().is_err());
}
