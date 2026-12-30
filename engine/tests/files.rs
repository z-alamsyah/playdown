//! Files, git and changes in folders, on the real program.
#![cfg(feature = "demo")]

mod common;

use common::{b64, Desktop, Net, Phone, Place};
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

/// An engine, and a folder that is spelled as the system does.
fn start(name: &str) -> (Place, PathBuf) {
    let place = Place::new(name);
    place.ok("start");
    let folder = place.person().canonicalize().unwrap().join("p");
    fs::create_dir(&folder).unwrap();
    (place, folder)
}

/// What is told to have changed, until all of these are. Nothing with one of
/// `never` in it may be.
fn changes(client: &mut Desktop, root: &Path, all: &[&str], never: &[&str]) {
    let mut missing: Vec<PathBuf> = all.iter().map(|path| root.join(path)).collect();
    while !missing.is_empty() {
        let event = client.event("fs_change");
        let event = event.unwrap_or_else(|| panic!("nothing about {missing:?}"));
        assert_eq!(event["root"], json!(root));
        for path in event["paths"].as_array().unwrap() {
            let path = path.as_str().unwrap();
            assert!(!never.iter().any(|no| path.contains(no)), "{path}");
            missing.retain(|there| there != Path::new(path));
        }
    }
}

#[test]
fn large_files_arrive_whole_there_and_back() {
    let (place, folder) = start("files-large");
    let mut desktop = Desktop::connect(&place);
    let file = folder.join("a.txt");
    // About 12 MB in the file, and more on the way: quotes and line ends.
    let text = "\"\u{e4}\u{1f600}\n".repeat(1_500_000);
    let saved = desktop.ask(
        "fs_write_stamped",
        json!({ "path": file, "contents": text }),
    );
    assert!(fs::read_to_string(&file).unwrap() == text);
    // Several at the same time, for more than one client.
    let ask = json!({ "op": "rpc", "rid": 1, "cmd": "fs_read_stamped", "args": { "path": file } });
    let several = |mut client: Desktop| {
        for _ in 0..3 {
            client.say(ask.clone());
        }
        client.say(json!({ "op": "rpc", "rid": 2, "cmd": "stat", "args": { "path": file } }));
        let (mut texts, mut stats) = (0, 0);
        while texts < 3 || stats < 1 {
            let answer = client.event("rpc_result").unwrap();
            assert_eq!(answer["ok"], true);
            if answer["rid"] == 2 {
                stats += 1;
            } else {
                texts += 1;
                assert_eq!(answer["result"]["stamp"], saved["stamp"]);
                assert!(answer["result"]["text"] == text);
            }
        }
    };
    std::thread::scope(|s| {
        for _ in 0..2 {
            s.spawn(|| several(Desktop::connect(&place)));
        }
    });

    let picture = folder.join("a.png");
    fs::write(&picture, vec![7; 25 << 20]).unwrap();
    // Someone who asks for it and does not read on is in nobody's way.
    let mut asleep = Desktop::connect(&place);
    asleep.say(
        json!({ "op": "rpc", "rid": 1, "cmd": "read_image_data_url", "args": { "path": picture } }),
    );
    std::thread::sleep(Duration::from_millis(500));
    let usual = folder.join("usual.txt");
    fs::write(&usual, "x".repeat(1 << 20)).unwrap();
    desktop.ask("read_file", json!({ "path": usual }));
    drop(asleep);
    let data = desktop.ask("read_image_data_url", json!({ "path": picture }));
    let data = data.as_str().unwrap();
    assert!(data.starts_with("data:image/png;base64,BwcH") && data.len() > 33 << 20);
    fs::write(&picture, vec![7; (25 << 20) + 1]).unwrap();
    let no = desktop.refused("read_image_data_url", json!({ "path": picture }));
    assert_eq!(no, "Image too large to preview (>25 MB)");
    let up = desktop.ask(
        "import_file",
        json!({ "dir": folder, "name": "up", "dataBase64": b64(&"x".repeat(9 << 20)) }),
    );
    assert_eq!(fs::metadata(up.as_str().unwrap()).unwrap().len(), 9 << 20);
    // More than is taken in: it is told, and the connection stays.
    let huge = "x".repeat(20 << 20);
    desktop.send(format!(
        r#"{{"op":"rpc","rid":9,"cmd":"write_file","args":{{"contents":"{huge}","path":{}}}}}"#,
        json!(usual)
    ));
    let no = desktop.event("rpc_result").unwrap();
    assert_eq!(
        (&no["rid"], &no["error"]),
        (&json!(9), &json!("request too large"))
    );
    desktop.send(format!(
        r#"{{"op":"ui_send","id":"s1","cid":"c1","text":"{huge}"}}"#
    ));
    let no = desktop.event("ui_ack").unwrap();
    assert_eq!(
        no,
        json!({ "ev": "ui_ack", "id": "s1", "cid": "c1", "ok": false, "why": "big" })
    );
    assert_eq!(fs::metadata(&usual).unwrap().len(), 1 << 20);
}

#[test]
fn a_folder_tells_what_changes_in_it() {
    let (place, folder) = start("files-watch");
    let git = |what: &[&str]| {
        let mut git = Command::new("git");
        let git = git.current_dir(&folder).args(what);
        let git = git.env("GIT_CONFIG_GLOBAL", "/dev/null").output().unwrap();
        assert!(git.status.success(), "{git:?}");
    };
    git(&["init", "-q", "-b", "main"]);
    for there in ["src/deep", "node_modules/a"] {
        fs::create_dir_all(folder.join(there)).unwrap();
    }
    let link = place.person().join("link");
    std::os::unix::fs::symlink(&folder, &link).unwrap();

    let mut one = Desktop::connect(&place);
    let mut two = Desktop::connect(&place);
    let watching = one.ask("fs_watch", json!({ "path": folder }));
    assert_eq!(watching, json!({ "watching": [folder] }));
    // The same one by another name, which is the one it is told by.
    two.ask(
        "fs_watch",
        json!({ "path": format!("{}/", link.display()) }),
    );
    // macOS may still tell of what has just happened.
    std::thread::sleep(Duration::from_millis(1500));

    let never = ["node_modules/", "objects", "target/", "logs"];
    fs::write(folder.join("node_modules/a/x.js"), "x").unwrap();
    fs::write(folder.join("src/deep/a.rs"), "a").unwrap();
    fs::write(folder.join("b.txt"), "b").unwrap();
    let all = ["src/deep/a.rs", "b.txt"];
    changes(&mut one, &folder, &all, &never);
    changes(&mut two, &link, &all, &never);
    // In folders that are new, however fast it goes.
    fs::create_dir_all(folder.join("new/er/est")).unwrap();
    fs::create_dir_all(folder.join("target/debug")).unwrap();
    fs::write(folder.join("new/er/est/c.txt"), "c").unwrap();
    fs::write(folder.join("target/debug/c"), "c").unwrap();
    changes(&mut one, &folder, &["new/er/est/c.txt"], &never);
    fs::write(folder.join("new/er/est/d.txt"), "d").unwrap();
    changes(&mut one, &folder, &["new/er/est/d.txt"], &never);
    fs::rename(folder.join("new"), folder.join("old")).unwrap();
    fs::remove_file(folder.join("b.txt")).unwrap();
    changes(&mut one, &folder, &["new", "old", "b.txt"], &never);
    fs::write(folder.join("old/er/e.txt"), "e").unwrap();
    changes(&mut one, &folder, &["old/er/e.txt"], &never);
    // Another commit is checked out.
    git(&["checkout", "-q", "-b", "other"]);
    changes(&mut one, &folder, &[".git/HEAD"], &never);

    // One leaves, the other is still told; and then stops.
    drop(one);
    fs::write(folder.join("f.txt"), "f").unwrap();
    changes(&mut two, &link, &["f.txt"], &never);
    let keep = json!({ "path": folder.join("src"), "keep": true });
    let both = json!({ "watching": [link, folder.join("src")] });
    assert_eq!(two.ask("fs_watch", keep.clone()), both);
    let src = json!({ "watching": [folder.join("src")] });
    assert_eq!(two.ask("fs_unwatch", json!({ "path": link })), src);
    std::thread::sleep(Duration::from_millis(1500));
    fs::write(folder.join("g.txt"), "g").unwrap();
    fs::write(folder.join("src/g.txt"), "g").unwrap();
    changes(&mut two, &folder.join("src"), &["g.txt"], &["p/g.txt"]);
    let none = json!({ "watching": [] });
    assert_eq!(two.ask("fs_unwatch", json!({})), none);
    let no = two.refused("fs_watch", json!({ "path": folder.join("none") }));
    assert_eq!(no, "no such folder");
}

/// A phone that was let in, and may only look from then on.
fn who_looks(net: &Net) -> Phone {
    let mut pair = net.at_a_terminal("pair");
    let code = pair.line("IN THE PLAYDOWN APP, code ");
    let code = code.split_whitespace().nth(5).unwrap().to_string();
    let phone = json!({ "code": code, "deviceName": "Phone", "platform": "x", "nonce": "0123456789abcdef" });
    let asks = net.post("/pair", phone);
    pair.line("asks to be let in");
    pair.types("y\n");
    let mut answer = String::new();
    std::io::Read::read_to_string(&mut { asks }, &mut answer).unwrap();
    let answer: Value = serde_json::from_str(answer.split_once("\r\n\r\n").unwrap().1).unwrap();
    assert!(pair.worked());
    let id = answer["deviceId"].as_str().unwrap();
    net.ok(&format!("devices access {id} view"));
    net.phone(answer["token"].as_str().unwrap()).unwrap()
}

#[test]
fn who_may_only_look_does_so_where_a_folder_is_open() {
    let net = Net::new("files-view", "127.0.0.1");
    net.ok("start");
    net.ok("remote on");
    let mut phone = who_looks(&net);
    let home = net.place.person().canonicalize().unwrap();
    for (file, text) in [("open/a.txt", "a find"), ("other/b.txt", "b find")] {
        let file = home.join(file);
        fs::create_dir(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }
    let open = home.join("open");
    std::os::unix::fs::symlink(home.join("other"), open.join("out")).unwrap();
    let file = json!({ "path": open.join("a.txt") });
    let outside = "outside the folders open in Playdown";
    assert_eq!(phone.refused("read_file", file.clone()), outside);
    let mut desktop = Desktop::open(&net.place);
    let opened = desktop.ask("workspace_open", json!({ "path": open }));

    assert_eq!(phone.ask("read_file", file.clone()), "a find");
    let through = json!({ "path": open.join("out/b.txt") });
    assert_eq!(phone.refused("read_file", through.clone()), outside);
    assert_eq!(desktop.ask("read_file", through), "b find");
    // Nor does a search lead out of it, or a list of everything.
    let find = json!({ "root": open, "query": "FIND" });
    let found = |found: Value| found.as_array().unwrap().len();
    assert_eq!(found(phone.ask("search_in_files", find.clone())), 1);
    assert_eq!(found(desktop.ask("search_in_files", find)), 2);
    let tree = phone
        .ask("list_dir_tree", json!({ "path": open }))
        .to_string();
    assert!(tree.contains("a.txt") && !tree.contains("b.txt"), "{tree}");
    let watch = json!({ "path": home });
    assert_eq!(phone.refused("fs_watch", watch), outside);
    phone.ask("fs_watch", json!({ "path": open }));
    let write = json!({ "path": open.join("a.txt"), "contents": "" });
    let no = "this device is view-only";
    assert_eq!(phone.refused("write_file", write), no);

    desktop.ask("workspace_close", json!({ "ws": opened["ws"] }));
    assert_eq!(phone.refused("read_file", file), outside);
}
