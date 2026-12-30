//! A group of real engines: a Master, and computers that join it over their own
//! connections.
#![cfg(feature = "demo")]

mod common;

use common::{b64, network, unb64, until, Client, Desktop, Net};
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;

/// An engine that runs, with a Desktop at it.
struct Computer {
    net: Net,
    desktop: Desktop,
}

impl Computer {
    fn new(name: &str) -> Computer {
        let net = Net::new(name, "127.0.0.1");
        net.ok("start");
        let desktop = Desktop::connect(&net.place);
        Computer { net, desktop }
    }

    /// One where devices and other computers can come in.
    fn open(name: &str) -> Computer {
        let mut computer = Computer::new(name);
        let on = json!({ "key": "remoteAccess", "value": true });
        computer.desktop.ask("settings_set", on);
        network(&mut computer.desktop, "ready");
        computer
    }

    fn addr(&self) -> String {
        format!("127.0.0.1:{}", self.net.port)
    }

    /// The code and link of a new pairing window.
    fn invites(&mut self) -> (String, String) {
        self.desktop.ask("remote_pair", json!({ "open": true }));
        loop {
            // It comes before the answer, too.
            let state = self.desktop.ask("remote_state", json!({}));
            let lines = state["lines"].as_array().unwrap();
            let open = |l: &&Value| l["event"] == "pairing" && l["open"] == true;
            if let Some(line) = lines.iter().find(open) {
                let text = |key: &str| line["computer"][key].as_str().unwrap().to_string();
                return (text("code"), text("link"));
            }
        }
    }

    fn state(&mut self) -> Value {
        self.desktop.ask("group_state", json!({}))
    }

    /// The next event `group` with this in it.
    fn hears(&mut self, what: &str) -> Value {
        loop {
            let event = self.desktop.event("group").unwrap();
            if let Some(said) = event.get(what) {
                return said.clone();
            }
        }
    }

    /// Until its attempt to join comes to `state`.
    fn joins(&mut self, state: &str) -> Value {
        loop {
            let join = self.hears("join");
            if join["state"] == state {
                return join;
            }
            let on_its_way = ["connecting", "waiting"].map(Value::from);
            assert!(on_its_way.contains(&join["state"]), "not {state}: {join}");
        }
    }

    fn answers(&mut self, approve: bool) -> Value {
        let request = self.hears("request");
        let args = json!({ "req": request["req"], "approve": approve });
        self.desktop.ask("group_decide", args);
        request
    }

    /// Until the only Member is this.
    fn sees(&mut self, status: &str) -> Value {
        let mut row = Value::Null;
        until(status, || {
            row = self.state()["computers"][1].clone();
            row["status"] == status
        });
        row
    }

    fn restart(&mut self) {
        self.net.ok("start");
        self.desktop = Desktop::connect(&self.net.place);
    }
}

/// `member` joins `master` with its link.
fn join(master: &mut Computer, member: &mut Computer) {
    let (_, link) = master.invites();
    member.desktop.ask("group_join", json!({ "link": link }));
    master.answers(true);
    member.joins("approved");
    master.sees("online");
}

/// A command for another computer.
fn there(desktop: &mut Client<UnixStream>, node: &Value, cmd: &str, args: Value) -> Value {
    desktop.say(json!({ "op": "rpc", "rid": cmd, "cmd": cmd, "args": args, "node": node }));
    loop {
        let answer = desktop.event("rpc_result").unwrap();
        if answer["rid"] == cmd {
            return answer;
        }
    }
}

/// Until `nodes` says this of the only Member.
fn nodes(desktop: &mut Client<UnixStream>, status: &str) -> Value {
    loop {
        let row = desktop.event("nodes").unwrap()["nodes"][1].clone();
        if row["status"] == status {
            return row;
        }
    }
}

#[test]
fn the_master_opens_a_terminal_on_a_member_and_never_the_other_way() {
    let (mut mini, mut server) = (Computer::open("mini"), Computer::open("srv"));
    assert!(server.net.connect().is_ok());
    let (_, link) = mini.invites();
    server.desktop.ask("group_join", json!({ "link": link }));
    let request = mini.hears("request");
    let waits = server.joins("waiting");
    assert_eq!(request["confirm"], waits["confirm"], "the same digits");
    assert_eq!(request["confirm"].as_str().unwrap().len(), 6);
    let yes = json!({ "req": request["req"], "approve": true });
    mini.desktop.ask("group_decide", yes);
    server.joins("approved");
    let row = mini.sees("online");
    assert_eq!(mini.state()["role"], "master");
    assert_eq!(row["access"], "full");
    assert!(row["latency_ms"].is_u64());

    // It lets no device in any more: nobody answers there, not even with a no.
    until("its port is closed", || server.net.connect().is_err());
    let state = server.state();
    assert_eq!(state["role"], "member");
    let (own, master) = (&state["computers"][0], &state["computers"][1]);
    assert_eq!(own["node"], row["node"]);
    assert_eq!(
        (&master["addr"], &master["status"]),
        (&json!(mini.addr()), &json!("online"))
    );
    let on = json!({ "key": "remoteAccess", "value": true });
    let why = server.desktop.refused("settings_set", on);
    assert!(why.starts_with("this computer is a Member of "), "{why}");

    // A terminal there, from here.
    mini.desktop.ask("nodes_watch", json!({ "on": true }));
    let row = nodes(&mut mini.desktop, "online");
    let node = row["node"].clone();
    assert_eq!(
        row["caps"],
        json!(["detail", "engine", "files", "lost", "quota", "settings", "terminal", "usage"])
    );
    let home = server.net.place.person();
    assert_eq!(row["home"], json!(home));
    let folder = there(
        &mut mini.desktop,
        &node,
        "workspace_open",
        json!({ "path": home }),
    );
    let folder = json!({ "ws": folder["result"]["ws"] });
    let opened = there(&mut mini.desktop, &node, "term_open", folder.clone());
    let id = opened["result"]["id"].clone();
    assert!(id.is_string(), "{opened}");
    let to = |op: &str| json!({ "op": op, "id": id, "node": node });
    mini.desktop.say(to("attach"));
    let mut typed = to("input");
    typed["data"] = json!(b64("echo he''re $((6 * 7))\r"));
    mini.desktop.say(typed);
    let mut screen = String::new();
    while !screen.contains("here 42") {
        let event = mini.desktop.next().unwrap();
        if event["node"] == node && event["data"].is_string() {
            screen += &unb64(event["data"].as_str().unwrap());
        }
    }
    let mut size = to("resize");
    (size["cols"], size["rows"]) = (json!(100), json!(30));
    mini.desktop.say(size);
    let owner = server.desktop.event("term_owner").unwrap();
    let names = mini.state()["computers"][0]["name"].clone();
    assert_eq!((&owner["id"], &owner["by"]), (&id, &names));

    // A Desktop gets all that is kept, as at its own terminals.
    let mut typed = to("input");
    typed["data"] = json!(b64("seq 1 40000; echo th''ere\r"));
    mini.desktop.say(typed);
    let mut screen = String::new();
    while !screen.contains("there\r\n") {
        let event = mini.desktop.next().unwrap();
        if event["node"] == node && event["data"].is_string() {
            screen += &unb64(event["data"].as_str().unwrap());
        }
    }
    mini.desktop.say(to("attach"));
    let whole = mini.desktop.event("scrollback").unwrap();
    let whole = unb64(whole["data"].as_str().unwrap());
    assert!(whole.contains("1\r\n2\r\n3\r\n") && whole.contains("\n40000\r\n"));

    // What it takes of that computer is measured there.
    let of = json!({ "id": id, "on": true });
    let done = there(&mut mini.desktop, &node, "usage_watch", of);
    assert_eq!(done["ok"], true, "{done}");
    let usage = mini.desktop.event("usage").unwrap();
    assert_eq!((&usage["node"], &usage["id"]), (&node, &id));
    assert!(usage["point"]["mem"].as_u64() > Some(100_000));
    let detail = there(
        &mut mini.desktop,
        &node,
        "session_detail",
        json!({ "id": id }),
    );
    assert_eq!(detail["result"]["id"], id);

    let list = server.desktop.ask("engine_status", json!({}));
    assert_eq!(list["sessions"], 1, "it runs there");
    assert_eq!(mini.desktop.ask("engine_status", json!({}))["sessions"], 0);

    // From the Member there is no way to the Master.
    server.desktop.ask("nodes_watch", json!({ "on": true }));
    let list = server.desktop.event("nodes").unwrap();
    assert_eq!(
        list["nodes"].as_array().unwrap().len(),
        1,
        "only itself: {list}"
    );
    let other = mini.state()["computers"][0]["node"].clone();
    let no = there(&mut server.desktop, &other, "engine_status", json!({}));
    assert_eq!(no["why"], "unknown");

    // What belongs to a computer is not done from another one.
    for (cmd, args) in [
        ("engine_stop", json!({ "force": true })),
        ("group_leave", json!({})),
        ("group_access", json!({ "view": false })),
        ("remote_pair", json!({ "open": true })),
    ] {
        let no = there(&mut mini.desktop, &node, cmd, args);
        assert_eq!(no["error"], "only on the computer itself", "{cmd}");
    }

    // It lets its Master only look from now on, also who is there already.
    server.desktop.ask("group_access", json!({ "view": true }));
    let row = nodes(&mut mini.desktop, "online");
    assert_eq!(
        (&row["view_only"], &row["caps"]),
        (&json!(true), &json!(["detail", "usage"]))
    );
    let no = there(&mut mini.desktop, &node, "term_open", folder);
    assert_eq!(no["error"], "this device is view-only");

    // It leaves: nothing is left of the group on either side.
    server.desktop.ask("group_leave", json!({}));
    until("the Master hears of it", || {
        mini.state()["role"] == "standalone"
    });
    assert_eq!(server.state()["role"], "standalone");
    assert!(
        server.net.connect().is_err(),
        "off until someone switches it on"
    );
    let on = json!({ "key": "remoteAccess", "value": true });
    server.desktop.ask("settings_set", on);
    network(&mut server.desktop, "ready");
    assert!(server.net.connect().is_ok());
}

#[test]
fn a_computer_that_is_not_let_in_joins_nothing() {
    let (mut mini, mut server) = (Computer::open("mini-no"), Computer::new("srv-no"));
    let addr = mini.addr();
    let with = |code: &str| json!({ "addr": addr, "code": code });

    // Nobody is there, or no pairing is open.
    let nobody = json!({ "addr": "127.0.0.1:1", "code": "K7Q29XMF" });
    server.desktop.ask("group_join", nobody);
    server.joins("unreachable");
    server.desktop.ask("group_join", with("K7Q29XMF"));
    server.joins("code");

    let (code, link) = mini.invites();
    server.desktop.ask("group_join", with("AAAAAAAA"));
    server.joins("code");
    // A link that was made for another computer: this one gets no code.
    let (other, _) = link.split_once("&f=").unwrap();
    let other = json!({ "link": format!("{other}&f={}", "0".repeat(64)) });
    server.desktop.ask("group_join", other);
    server.joins("fingerprint");
    assert_eq!(mini.state()["request"], Value::Null);

    server.desktop.ask("group_join", with(&code));
    mini.answers(false);
    server.joins("denied");
    assert_eq!(mini.hears("request_end")["end"], "denied");

    // Given up on the one side, and on the other.
    server.desktop.ask("group_join", with(&code));
    server.joins("waiting");
    server.desktop.ask("group_join_cancel", json!({}));
    assert_eq!(mini.hears("request_end")["end"], "left");
    server.joins("cancelled");
    server.desktop.ask("group_join", with(&code));
    server.joins("waiting");
    mini.desktop.ask("remote_pair", json!({ "open": false }));
    assert_eq!(mini.hears("request_end")["end"], "cancelled");
    server.joins("denied");

    // Its own link.
    let (_, link) = mini.invites();
    mini.desktop.ask("group_join", json!({ "link": link }));
    mini.joins("self");
    for computer in [&mut mini, &mut server] {
        let state = computer.state();
        assert_eq!(state["role"], "standalone");
        assert_eq!(
            (&state["join"], &state["request"]),
            (&json!(null), &json!(null))
        );
    }
}

#[test]
fn a_member_comes_back_and_one_that_was_removed_does_not() {
    let (mut mini, mut server) = (Computer::open("mini-back"), Computer::new("srv-back"));
    join(&mut mini, &mut server);
    mini.desktop.ask("nodes_watch", json!({ "on": true }));
    nodes(&mut mini.desktop, "online");
    server.net.ok("stop");
    let row = nodes(&mut mini.desktop, "offline");
    assert_eq!(row["caps"], json!([]));
    let no = there(&mut mini.desktop, &row["node"], "engine_status", json!({}));
    assert_eq!(no["why"], "offline");
    assert!(mini.sees("offline")["last_seen"].is_u64());
    server.restart();
    nodes(&mut mini.desktop, "online");

    // The Master goes, and comes back with the same group.
    mini.net.ok("stop");
    server.sees("offline");
    assert_eq!(server.state()["role"], "member", "also without its Master");
    mini.restart();
    server.sees("online");
    let node = mini.sees("online")["node"].clone();

    // Members come in where phones do.
    for (on, status) in [(false, "offline"), (true, "online")] {
        let args = json!({ "key": "remoteAccess", "value": on });
        mini.desktop.ask("settings_set", args);
        mini.sees(status);
    }

    // Removed while it is off: it hears of it when it comes back.
    server.net.ok("stop");
    mini.sees("offline");
    mini.desktop.ask("group_remove", json!({ "node": node }));
    assert_eq!(mini.state()["role"], "standalone");
    server.restart();
    until("it is no Member", || server.state()["role"] == "standalone");
}

/// All of it without a Desktop, as between two servers.
#[test]
fn a_group_is_made_at_two_terminals() {
    let (mini, server) = (
        Net::new("mini-cli", "127.0.0.1"),
        Net::new("srv-cli", "127.0.0.1"),
    );
    for net in [&mini, &server] {
        net.ok("start");
        assert!(net.ok("group").starts_with("This computer is in no group."));
    }
    mini.ok("remote on");
    let mut pair = mini.at_a_terminal("pair");
    let join = pair.line("playdown-engine group join 'playdown://pair?");
    let link = join.trim().split('\'').nth(1).unwrap().to_string();
    // Not without a yes here.
    let mut joins = server.at_a_terminal(&format!("group join {link}"));
    joins.types("n\n");
    joins.line("Phones, tablets, browsers and Telegram come in at the Master only");
    assert!(!joins.worked());
    let mut joins = server.at_a_terminal(&format!("group join {link} --yes"));
    let shows = joins.line(" has to show the same number: ");
    let asks =
        pair.line(" asks to join the group of this computer. It has to show the same number: ");
    let digits = |line: &str| {
        let digits = line.split("number: ").nth(1).unwrap();
        digits
            .chars()
            .filter(char::is_ascii_digit)
            .collect::<String>()
    };
    assert_eq!(digits(&asks), digits(&shows));
    // A computer is no phone: it cannot be let in to look only.
    pair.types("v\ny\n");
    joins.line("Done: this computer is a Member now.");
    assert!(joins.worked());
    pair.line("It is a Member of this computer's group now");
    assert!(pair.worked());

    until("it is online", || mini.ok("group").contains(" online, "));
    let list = mini.ok("group");
    assert_eq!(list.lines().count(), 1, "{list}");
    let id = &list[..16];
    mini.ok(&format!("group rename {} Server", &id[..5]));
    assert!(mini.ok("group").starts_with(&format!("{id}  Server  (")));
    let master = server.ok("group");
    assert!(
        master.contains(&format!("(127.0.0.1:{}), which is online", mini.port)),
        "{master}"
    );
    server.ok("group access view");
    until("it may look only", || {
        mini.ok("group").contains("look only")
    });
    for refused in ["pair", "remote on", "group rename 0 x"] {
        assert!(
            !server.command(refused).output().unwrap().status.success(),
            "{refused}"
        );
    }
    server.ok("group leave");
    until("it left", || {
        mini.ok("group")
            .starts_with("This computer is in no group.")
    });
}

/// Devices speak HTTP at the same port, whether or not there is a group.
#[test]
fn a_device_gets_in_beside_the_computers() {
    let (mut mini, mut server) = (Computer::open("mini-dev"), Computer::new("srv-dev"));
    join(&mut mini, &mut server);
    let mut stream = mini.net.connect().unwrap();
    // The first byte alone, and the rest later.
    stream.write_all(b"G").unwrap();
    std::thread::sleep(std::time::Duration::from_millis(100));
    stream
        .write_all(b"ET /info HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n")
        .unwrap();
    let mut said = String::new();
    stream.read_to_string(&mut said).unwrap();
    assert!(said.starts_with("HTTP/1.1 200"), "{said}");
    // Nothing that is not TLS after its first byte, and no answer to it.
    let mut stream = mini.net.connect().unwrap();
    stream.write_all(b"\x16GET / HTTP/1.1\r\n\r\n").unwrap();
    let mut said = Vec::new();
    let _ = stream.read_to_end(&mut said);
    assert!(!said.starts_with(b"HTTP"));
    assert_eq!(mini.sees("online")["status"], "online");
}
