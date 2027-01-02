//! A group of real engines: a Master, and computers that join it over their own
//! connections.
#![cfg(feature = "demo")]

mod common;

use common::chat::{with_claude, Chat};
use common::telegram::{Telegram, CHAT, TOKEN};
use common::{b64, caps, network, unb64, until, Client, Desktop, Net};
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

    /// One with a made-up Claude Code, and a folder to work in.
    fn with_claude(name: &str) -> Computer {
        let net = Net::new(name, "127.0.0.1");
        with_claude(&net.place);
        std::fs::create_dir(net.place.person().join("work")).unwrap();
        let mut computer = Computer {
            desktop: Desktop::start(&net),
            net,
        };
        let folder = computer.net.place.person().join("work");
        let open = json!({ "path": folder });
        computer.desktop.ask("workspace_open", open);
        computer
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
    let groups = [
        "agents", "awake", "chat", "detail", "engine", "files", "limits", "lost", "preview",
        "quota", "row", "settings", "setup", "terminal", "usage",
    ];
    assert_eq!(row["caps"], caps(&groups));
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
        (&json!(true), &json!(["detail", "limits", "row", "usage"]))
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

/// The person's folder there, opened in Playdown.
fn project(server: &mut Computer) -> std::path::PathBuf {
    let folder = server.net.place.person().join("work");
    std::fs::create_dir_all(&folder).unwrap();
    server
        .desktop
        .ask("workspace_open", json!({ "path": folder }));
    folder.canonicalize().unwrap()
}

#[test]
fn a_large_file_for_a_member_is_not_in_the_way_of_typing() {
    let (mut mini, mut server) = (Computer::open("mini-big"), Computer::new("srv-big"));
    join(&mut mini, &mut server);
    let folder = project(&mut server);
    let desktop = &mut mini.desktop;
    desktop.ask("nodes_watch", json!({ "on": true }));
    let node = nodes(desktop, "online")["node"].clone();
    let done = |answer: Value| {
        assert_eq!(answer["ok"], true, "{answer}");
        answer["result"].clone()
    };
    let ws = done(there(
        desktop,
        &node,
        "workspace_open",
        json!({ "path": folder }),
    ));
    let term = json!({ "ws": ws["ws"] });
    let id = done(there(desktop, &node, "term_open", term))["id"].clone();
    desktop.say(json!({ "op": "attach", "id": id, "node": node }));

    // It goes out before what is typed, and is there after what that wrote.
    let text = "not a short line\u{2713}\n".repeat(700_000);
    let path = folder.join("large.txt");
    let args = json!({ "path": path, "contents": text });
    let write = json!({ "op": "rpc", "rid": "w", "cmd": "write_file", "args": args, "node": node });
    desktop.say(write);
    let typed = b64("echo qu''ick\r");
    desktop.say(json!({ "op": "input", "id": id, "data": typed, "node": node }));
    let mut screen = String::new();
    while !screen.contains("quick") {
        let event = desktop.next().unwrap();
        assert_ne!(event["rid"], "w", "the file came first");
        if event["data"].is_string() {
            screen += &unb64(event["data"].as_str().unwrap());
        }
    }
    done(desktop.event("rpc_result").unwrap());
    let args = json!({ "path": path });
    assert_eq!(done(there(desktop, &node, "read_file", args.clone())), text);
    // The largest there is.
    std::fs::write(folder.join("a.png"), vec![7; 25 << 20]).unwrap();
    let picture = json!({ "path": folder.join("a.png") });
    let picture = done(there(desktop, &node, "read_image_data_url", picture));
    assert!(picture.as_str().unwrap().len() > (25 << 20) / 3 * 4);

    // What else there is to know of its files, and how busy it is.
    let git = |args: &str| {
        let mut git = std::process::Command::new("git");
        let git = git.current_dir(&folder).args(args.split(' '));
        assert!(git.output().unwrap().status.success(), "git {args}");
    };
    git("init -q -b main");
    let status = done(there(
        desktop,
        &node,
        "git_status",
        json!({ "root": folder }),
    ));
    assert_eq!(status["branch"], "main", "{status}");
    let cpu = done(there(desktop, &node, "sys_sample", json!({})));
    assert!(cpu["mem_total"].as_u64() > Some(1 << 28), "{cpu}");
    let rows = done(there(desktop, &node, "top_processes", json!({})));
    assert!(rows["rows"][0]["pid"].is_u64(), "{rows}");
    done(there(desktop, &node, "fs_watch", json!({ "path": folder })));
    std::fs::write(folder.join("new.txt"), "x").unwrap();
    let changed = desktop.event("fs_change").unwrap();
    assert_eq!(changed["node"], node, "{changed}");

    // From a Member that may only be looked at: no more than what is open there.
    server.desktop.ask("group_access", json!({ "view": true }));
    nodes(desktop, "online");
    assert_eq!(done(there(desktop, &node, "read_file", args)), text);
    let outside = json!({ "path": server.net.place.person().join("work/..") });
    let no = there(desktop, &node, "list_dir", outside);
    assert_eq!(no["error"], "outside the folders open in Playdown");
    let write = json!({ "path": path, "contents": "" });
    let no = there(desktop, &node, "write_file", write);
    assert_eq!(no["error"], "this device is view-only");
}

/// What is on its way to a computer that takes nothing in: others have to wait,
/// and are told when it takes too long.
#[test]
#[ignore = "takes 20 seconds"]
fn a_member_that_hangs_does_not_hold_up_the_others() {
    let (mut mini, mut server) = (Computer::open("mini-hang"), Computer::new("srv-hang"));
    join(&mut mini, &mut server);
    let home = json!({ "path": mini.net.place.person() });
    let ws = mini.desktop.ask("workspace_open", home)["ws"].clone();
    let id = mini.desktop.ask("term_open", json!({ "ws": ws }))["id"].clone();
    mini.desktop.say(json!({ "op": "attach", "id": id }));
    let mut sends = [(); 2].map(|()| Desktop::connect(&mini.net.place));
    let mut node = Value::Null;
    for client in &mut sends {
        client.ask("nodes_watch", json!({ "on": true }));
        node = nodes(client, "online")["node"].clone();
        // Both its connections are there before nothing goes on any more.
        for (cmd, args) in [
            ("default_shell", json!({})),
            ("is_dir", json!({ "path": "/" })),
        ] {
            let there = there(client, &node, cmd, args);
            assert_eq!(there["ok"], true, "{there}");
        }
    }
    let pid = server.net.place.pid();
    // SAFETY: only signals the engine that this test started.
    let signal = |signal| assert_eq!(unsafe { libc::kill(pid, signal) }, 0);
    signal(libc::SIGSTOP);
    let path = server.net.place.person().join("a.txt");
    let args = json!({ "path": path, "contents": "x".repeat(15 << 20) });
    // What it is comes first: of one that is refused only the start is read.
    let start = r#"{"op":"rpc","rid":1,"cmd":"write_file""#;
    let write = format!(r#"{start},"node":{node},"args":{args}}}"#);
    let [one, two] = &mut sends;
    one.send(write.clone());
    // Once that is on its way, there is no room for another one.
    std::thread::sleep(std::time::Duration::from_secs(1));
    std::thread::scope(|all| {
        let answer = all.spawn(|| {
            two.wait(30);
            two.send(write);
            two.event("rpc_result").unwrap()
        });
        let typed = b64("echo he''re\r");
        mini.desktop
            .say(json!({ "op": "input", "id": id, "data": typed }));
        let mut screen = String::new();
        while !screen.contains("here") {
            let event = mini.desktop.event("output").unwrap();
            screen += &unb64(event["data"].as_str().unwrap());
        }
        let no = answer.join().unwrap();
        let why = "too much is being sent at the same time: try again";
        assert_eq!((&no["rid"], &no["error"]), (&json!(1), &json!(why)));
        assert_eq!(no["node"], node);
    });
    signal(libc::SIGCONT);
    assert_eq!(one.event("rpc_result").unwrap()["ok"], true);
    assert_eq!(std::fs::metadata(path).unwrap().len(), 15 << 20);
    let again = there(two, &node, "stat", json!({ "path": args["path"] }));
    assert_eq!(again["ok"], true, "it is still connected: {again}");
}

/// A client of the Master, and the chats that it shows of its only Member.
struct Shows<'a> {
    client: &'a mut Desktop,
    node: Value,
    rows: Vec<Value>,
    chat: Chat,
}

impl Shows<'_> {
    fn new(client: &mut Desktop) -> Shows<'_> {
        // Off first: the list comes when that is switched on, and not to a client
        // that has it on already. What came meanwhile went by unseen.
        client.ask("nodes_watch", json!({ "on": false }));
        client.ask("nodes_watch", json!({ "on": true }));
        let node = nodes(client, "online")["node"].clone();
        Shows {
            client,
            node,
            rows: Vec::new(),
            chat: Chat::default(),
        }
    }

    fn say(&mut self, mut what: Value) {
        what["node"] = self.node.clone();
        self.client.say(what);
    }

    fn hear(&mut self) -> Value {
        loop {
            let event = self.client.next().expect("a message");
            if event["node"] != self.node {
                continue;
            }
            match event["ev"].as_str().unwrap() {
                "sessions" => self.rows = event["sessions"].as_array().unwrap().clone(),
                "ui" => self.chat.take(&event),
                _ => {}
            }
            return event;
        }
    }

    fn until(&mut self, what: &str, is: impl Fn(&Shows) -> bool) {
        let end = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while !is(self) {
            assert!(std::time::Instant::now() < end, "waited in vain: {what}");
            self.hear();
        }
    }

    fn ask(&mut self, cmd: &str, args: Value) -> Value {
        self.say(json!({ "op": "rpc", "rid": cmd, "cmd": cmd, "args": args }));
        loop {
            let event = self.hear();
            if event["ev"] == "rpc_result" {
                assert_eq!((&event["rid"], &event["ok"]), (&json!(cmd), &json!(true)));
                return event["result"].clone();
            }
        }
    }

    fn says(&mut self, id: &Value, text: &str) {
        self.say(json!({ "op": "ui_send", "id": id, "text": text }));
    }

    fn has_said(&mut self, text: &str) {
        self.until(text, |shows| {
            shows.chat.last() == text && shows.chat.rests()
        });
    }
}

#[test]
fn a_chat_of_a_member_goes_on_from_the_master() {
    let (mut mini, mut server) = (
        Computer::open("mini-chat"),
        Computer::with_claude("srv-chat"),
    );
    join(&mut mini, &mut server);
    let mut shows = Shows::new(&mut mini.desktop);
    let id = shows.ask("chat_open", json!({}))["id"].clone();
    shows.say(json!({ "op": "ui_attach", "id": id }));
    shows.says(&id, "run echo $((40 + 2))");
    let row = |shows: &Shows| shows.rows.iter().find(|row| row["id"] == id).cloned();
    shows.until("a question", |shows| {
        row(shows).is_some_and(|row| row["status"] == "blocked")
    });
    let ask = row(&shows).unwrap()["pv"]["r"].clone();
    shows.say(json!({ "op": "ui_allow", "id": id, "req": ask }));
    shows.has_said("It ran.");
    assert_eq!(shows.chat.turns[&0]["rows"][0]["out"], "42");

    // Pictures go another way than what is small. What comes after them waits, and
    // is not there before them.
    let files =
        [json!({ "name": "a.png", "mime": "image/png", "data": b64(&"x".repeat(600_000)) })];
    shows.say(
        json!({ "op": "ui_send", "id": id, "cid": "m-1", "text": "Look", "files": files, "queue": true }),
    );
    shows.say(json!({ "op": "ui_send", "id": id, "cid": "m-2", "text": "Hello", "queue": true }));
    shows.until("both", |shows| {
        shows.chat.turns.len() == 3 && shows.chat.rests()
    });
    assert_eq!(shows.chat.last(), "You said: Hello");
    let detail = shows.ask("session_detail", json!({ "id": id }));
    let session = detail["claude"]["session_id"].clone();
    assert_eq!(detail["kind"], "chat");
    let whole = json!({ "id": id, "ix": 0, "path": [0], "part": "out" });
    assert_eq!(shows.ask("ui_row", whole)["text"], "42");

    // Its past is there after its engine was away.
    drop(shows);
    server.net.ok("stop");
    mini.sees("offline");
    server.desktop = Desktop::start(&server.net);
    let mut shows = Shows::new(&mut mini.desktop);
    let lost = shows.ask("sessions_lost", json!({}));
    assert_eq!(lost["sessions"][0]["session_id"], session);
    shows.ask("sessions_reopen", json!({ "ids": [id] }));
    shows.say(json!({ "op": "ui_attach", "id": id }));
    shows.until("its turns", |shows| shows.chat.turns.len() == 3);
    assert_eq!(shows.chat.last(), "You said: Hello");
    shows.says(&id, "And on");
    shows.has_said("You said: And on");
    shows.say(json!({ "op": "ui_history", "q": "Look" }));
    let found = loop {
        let event = shows.hear();
        if event["ev"] == "ui_history" {
            break event;
        }
    };
    assert!(found.to_string().contains(session.as_str().unwrap()));
    let args = json!({ "id": id, "range": "1h" });
    assert!(shows.ask("usage_history", args).is_object());

    // Who may only look sees it, and says nothing there.
    let mut phone = mini.net.who_looks("&engine=1");
    phone.ask("nodes_watch", json!({ "on": true }));
    let node = loop {
        let node = phone.event("nodes").unwrap()["nodes"][1].clone();
        if node["status"] == "online" {
            break node["node"].clone();
        }
    };
    phone.say(json!({ "op": "ui_attach", "id": id, "node": node }));
    assert_eq!(phone.event("ui").unwrap()["n"], 4);
    phone.say(json!({ "op": "ui_send", "id": id, "cid": "p-1", "text": "No", "node": node }));
    let no = phone.event("ui_ack").unwrap();
    assert_eq!((&no["ok"], &no["why"]), (&json!(false), &json!("readonly")));
}

#[test]
fn the_bot_of_the_master_tells_of_a_member_too() {
    let mut telegram = Telegram::new();
    let net = Net::new("mini-bot", "127.0.0.1");
    let mut start = net.command("start");
    start.env("PLAYDOWN_ENGINE_TELEGRAM", &telegram.at);
    assert!(start.output().unwrap().status.success());
    let desktop = Desktop::connect(&net.place);
    let mut mini = Computer { net, desktop };
    let mut set = |key: &str, value: Value| {
        let args = json!({ "key": key, "value": value });
        mini.desktop.ask("settings_set", args);
    };
    set("telegramChat", json!(CHAT.to_string()));
    set("telegramToken", json!(TOKEN));
    set("remoteAccess", json!(true));
    network(&mut mini.desktop, "ready");
    telegram.message();

    let mut server = Computer::with_claude("srv-bot");
    server.net.ok("group rename this server");
    join(&mut mini, &mut server);
    // It has no bot of its own.
    let own = json!({ "key": "telegramToken", "value": TOKEN });
    let no = server.desktop.refused("settings_set", own);
    assert!(no.starts_with("this computer is a Member of"), "{no}");

    let chat = server.desktop.ask("chat_open", json!({}))["id"].clone();
    let says = json!({ "op": "ui_send", "id": chat, "text": "run echo $((40 + 2))" });
    server.desktop.say(says);
    let asks = telegram.message();
    let said = asks["text"].as_str().unwrap();
    assert!(said.contains("</b> on server needs you\n"), "{said}");
    assert_eq!(telegram.presses(&asks, "Allow"), "Sent: Allow");
    let done = telegram.message()["text"].take();
    let done = done.as_str().unwrap();
    assert!(done.ends_with("</b> on server is done"), "{done}");
    let last = telegram.says("/tail 1");
    assert!(last.ends_with("<pre>It ran.</pre>"), "{last}");

    server.net.ok("stop");
    mini.sees("offline");
    until("it to be away", || {
        telegram.says("/status").contains("No session")
    });
}

/// `GET /file` on the engine's own socket, and a file the other way.
#[test]
fn playdown_desktop_copies_files_of_a_member() {
    let (mut mini, mut server) = (Computer::open("mini-copy"), Computer::new("srv-copy"));
    join(&mut mini, &mut server);
    let folder = project(&mut server);
    let node = mini.sees("online")["node"].clone();
    let own = mini.state()["computers"][0]["node"].clone();
    let of = |path: &std::path::Path, node: &Value| {
        let path = path.display().to_string().replace(' ', "%20");
        format!("/file?path={path}&node={}", node.as_str().unwrap())
    };
    let data: String = ('a'..='z').cycle().take(20_000_000).collect();
    std::fs::write(folder.join("the log.txt"), &data).unwrap();
    let (status, body) = mini.net.place.get(&of(&folder.join("the log.txt"), &node));
    assert!(status.contains(" 200 ") && body == data, "{status}");

    // Its own, whether it is named or not.
    let here = mini.net.place.person().join("here.txt");
    std::fs::write(&here, "here").unwrap();
    for path in [of(&here, &own), format!("/file?path={}", here.display())] {
        let (status, body) = mini.net.place.get(&path);
        assert!(
            status.contains(" 200 ") && body == "here",
            "{path}: {status}"
        );
    }
    let no = |computer: &Computer, path: &str| {
        let (status, body) = computer.net.place.get(path);
        (status.split(' ').nth(1).unwrap().to_string(), body)
    };
    let is = |status: &str, why: &str| (status.to_string(), why.to_string());
    let missing = of(&folder.join("nothing"), &node);
    assert_eq!(no(&mini, &missing), is("404", "no such file"));
    // A Member never reaches into its Master.
    assert_eq!(no(&server, &of(&here, &own)), is("404", "no such computer"));

    // The other way: about as much as one message takes.
    mini.desktop.ask("nodes_watch", json!({ "on": true }));
    nodes(&mut mini.desktop, "online");
    let args = json!({ "dir": folder, "name": "big.bin", "dataBase64": b64(&data[..11_500_000]) });
    let answer = there(&mut mini.desktop, &node, "import_file", args);
    assert_eq!(answer["ok"], true, "{}", answer["error"]);
    let size = std::fs::metadata(folder.join("big.bin")).unwrap().len();
    assert_eq!(size, 11_500_000);

    server.net.ok("stop");
    mini.sees("offline");
    let gone = of(&folder.join("the log.txt"), &node);
    assert_eq!(no(&mini, &gone), is("502", "that computer is offline"));
}

/// `GET /file` and `GET /files` of a phone, for another computer than the one it
/// knows.
#[test]
fn a_phone_keeps_a_file_of_a_member() {
    let (mut mini, mut server) = (Computer::open("mini-get"), Computer::new("srv-get"));
    join(&mut mini, &mut server);
    let folder = project(&mut server);
    let node = mini.sees("online")["node"].as_str().unwrap().to_string();
    let own = mini.state()["computers"][0]["node"].clone();
    let data: Vec<u8> = (0..30_000_000u32).map(|n| (n % 251) as u8).collect();
    std::fs::write(folder.join("video.mp4"), &data).unwrap();
    let (id, token) = mini.net.lets_in();
    let of = |path: &std::path::Path, node: &str| {
        format!("/file?dt={token}&path={}&node={node}", path.display())
    };
    let video = of(&folder.join("video.mp4"), &node);

    let (head, body) = mini.net.get(&video, "");
    assert!(head.starts_with("HTTP/1.1 200"), "{head}");
    assert!(head.contains("content-type: application/octet-stream\r\n"));
    assert!(body == data, "{} bytes", body.len());
    let tag = head.split("etag: ").nth(1).unwrap();
    let tag = tag.lines().next().unwrap();
    // The rest of one that broke off.
    let rest = format!("Range: bytes=29999990-\r\nIf-Range: {tag}\r\n");
    let (head, body) = mini.net.get(&video, &rest);
    assert!(head.starts_with("HTTP/1.1 206"), "{head}");
    assert!(head.contains("content-range: bytes 29999990-29999999/30000000\r\n"));
    assert_eq!(body, data[29_999_990..]);

    let list = format!("/files?dt={token}&root={}&node={node}", folder.display());
    let (head, body) = mini.net.get(&list, "");
    assert!(
        head.contains("content-type: application/json\r\n"),
        "{head}"
    );
    let body: Value = serde_json::from_slice(&body).unwrap();
    assert!(body.to_string().contains("video.mp4"), "{body}");

    let Computer { net, .. } = &mini;
    let no = |path: &str| {
        let (head, body) = net.get(path, "");
        let status = head.split(' ').nth(1).unwrap().to_string();
        (
            status,
            String::from_utf8_lossy(&body[..body.len().min(100)]).into_owned(),
        )
    };
    let is = |status: &str, why: &str| (status.to_string(), why.to_string());
    let missing = of(&folder.join("nothing"), &node);
    assert_eq!(no(&missing), is("404", "no such file"));
    let nobody = of(&folder, "0123456789abcdef");
    assert_eq!(no(&nobody), is("404", "no such computer"));
    let here = of(&folder.join("video.mp4"), own.as_str().unwrap());
    assert_eq!(no(&here).0, "200", "both are on this computer");

    // Its owner takes the phone out while it reads: it does not get the rest.
    let mut stream = mini.net.asks(&video, "");
    stream.read_exact(&mut [0; 1000]).unwrap();
    mini.net.ok(&format!("devices revoke {id}"));
    let mut rest = Vec::new();
    let _ = stream.read_to_end(&mut rest);
    assert!(rest.len() < data.len() - 1000, "{}", rest.len());
    assert_eq!(no(&video), is("401", "not paired"));

    // One that may only look: what is in the folders that are open there.
    let (id, token) = mini.net.lets_in();
    mini.net.ok(&format!("devices access {id} view"));
    let of =
        |path: &std::path::Path| format!("/file?dt={token}&path={}&node={node}", path.display());
    assert_eq!(no(&of(&folder.join("video.mp4"))).0, "200");
    let person = server.net.place.person();
    std::fs::write(person.join("own.txt"), "x").unwrap();
    let outside = is("403", "outside the folders open in Playdown");
    assert_eq!(no(&of(&person.join("own.txt"))), outside);
    server.net.ok("stop");
    let offline = is("502", "that computer is offline");
    assert_eq!(no(&of(&folder.join("video.mp4"))), offline);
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

/// The name of a computer is the same everywhere, whoever changed it.
#[test]
fn a_computer_has_one_name_on_all_of_them() {
    let (mut mini, mut server) = (Computer::open("mini-name"), Computer::new("srv-name"));
    let named = |computer: &mut Computer, at: usize, name: &str| {
        until(name, || computer.state()["computers"][at]["name"] == name);
    };
    server.net.ok("group rename this Rack");
    join(&mut mini, &mut server);
    let node = mini.state()["computers"][1]["node"].clone();
    named(&mut mini, 1, "Rack");

    // Changed at itself, and at its Master.
    let rename = |name: &str| json!({ "node": node, "name": name });
    server.desktop.ask("group_rename", rename("Build"));
    named(&mut mini, 1, "Build");
    mini.desktop.ask("group_rename", rename("Server"));
    named(&mut server, 0, "Server");
    // While it is off, and while its Master is.
    server.net.ok("stop");
    mini.sees("offline");
    mini.desktop.ask("group_rename", rename("Away"));
    server.restart();
    named(&mut server, 0, "Away");
    mini.net.ok("stop");
    server.desktop.ask("group_rename", rename("Alone"));
    mini.restart();
    named(&mut mini, 1, "Alone");

    // The Master itself: its Member is told, and whoever comes with a phone.
    let own = mini.state()["computers"][0]["node"].clone();
    let args = json!({ "node": own, "name": "Desk" });
    mini.desktop.ask("group_rename", args);
    named(&mut mini, 0, "Desk");
    named(&mut server, 1, "Desk");
    let mut stream = mini.net.connect().unwrap();
    let ask = b"GET /info HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n";
    stream.write_all(ask).unwrap();
    let mut said = String::new();
    stream.read_to_string(&mut said).unwrap();
    assert!(said.contains(r#""name":"Desk""#), "{said}");
    // It is its own, also without the group.
    server.net.ok("group leave");
    server.net.ok("stop");
    server.restart();
    named(&mut server, 0, "Alone");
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
