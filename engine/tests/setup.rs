//! Skills and rules of the agents on the real program, in a made-up home folder,
//! with skills from a repository that is reached through a made-up ssh.
#![cfg(feature = "demo")]

mod common;

use common::{alive, gone_within, network, until, Desktop, Net, Place};
use serde_json::{json, Value};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

/// Whatever the address, it leads to a folder here. With a file `slow` it takes
/// its time.
const SSH: &str = r#"#!/bin/sh
[ -e "$HOME/slow" ] && { sleep 60 & echo $! >"$HOME/slow"; wait; }
exec git upload-pack "$HOME/origin"
"#;

fn put(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

/// A person whose agents are set up a little, and whose shell knows that ssh.
fn set_up(person: &Path) {
    let ssh = person.join("programs/ssh");
    put(&ssh, SSH);
    fs::set_permissions(&ssh, fs::Permissions::from_mode(0o755)).unwrap();
    let shell = "export GIT_SSH_COMMAND=\"$HOME/programs/ssh\"\n";
    put(&person.join(".profile"), shell);
    let skill = "---\nname: tidy\ndescription: Tidies up\n---\nDo it.\n";
    put(&person.join(".agents/skills/tidy/SKILL.md"), skill);
    let rules = "# Mine\n\n## Style\n\nPlain words.\n";
    put(&person.join(".claude/CLAUDE.md"), rules);
    fs::create_dir(person.join(".codex")).unwrap();
}

fn git(folder: &Path, what: &[&str]) {
    let done = Command::new("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
        .args(["-c", "commit.gpgsign=false"])
        .args(what)
        .current_dir(folder)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output();
    assert!(done.unwrap().status.success(), "{what:?}");
}

/// The state of an item for each agent, in the order of the columns.
fn states(scan: &Value, kind: &str, name: &str) -> Vec<String> {
    let rows = scan[kind].as_array().unwrap().iter();
    let row = rows.clone().find(|row| row["name"] == name);
    let cells = row.unwrap_or_else(|| panic!("no {name}"))["cells"].as_array();
    let state = |cell: &Value| cell["state"].as_str().unwrap().to_string();
    cells.unwrap().iter().map(state).collect()
}

fn change(desktop: &mut Desktop, intent: Value) -> Value {
    let plan = desktop.ask("agentcfg_plan", json!({ "intent": intent }));
    assert_eq!(plan["blocked"], json!(null), "{plan}");
    let token = &plan["token"];
    let args = json!({ "intent": intent, "token": token });
    desktop.ask("agentcfg_apply", args)
}

#[test]
fn what_the_agents_read_is_seen_changed_and_taken_back() {
    let net = Net::new("setup", "127.0.0.1");
    let place = &net.place;
    let person = fs::canonicalize(place.person()).unwrap();
    set_up(&person);
    let mut desktop = Desktop::start(&net);
    desktop.wait(20);
    let scan = desktop.ask("agentcfg_scan", json!({}));
    // Nothing below may touch the folders of whoever runs the tests.
    assert_eq!(scan["home"], json!(place.person()));
    let present = |agent: usize| scan["agents"][agent]["present"] == true;
    assert!(present(0) && present(1), "{}", scan["agents"]);
    assert_eq!(scan["supported"], true);
    assert_eq!(states(&scan, "skills", "tidy")[..2], ["off", "on"]);
    assert_eq!(states(&scan, "rules", "Style")[..2], ["on", "off"]);

    let to_claude = json!({ "do": "skill_set", "name": "tidy", "agent": "claude", "on": true });
    let done = change(&mut desktop, to_claude);
    assert_eq!(states(&done["scan"], "skills", "tidy")[0], "on");
    let link = person.join(".claude/skills/tidy");
    assert!(link.is_symlink() && link.join("SKILL.md").is_file());

    let claude = person.join(".claude/CLAUDE.md");
    let before = fs::read_to_string(&claude).unwrap();
    let rule = json!({
        "do": "rule_put", "title": "Style", "body": "Short words.", "agents": ["claude", "codex"],
    });
    let done = change(&mut desktop, rule.clone());
    assert_eq!(states(&done["scan"], "rules", "Style")[..2], ["on", "on"]);
    let touched = done["touched"].as_array().unwrap();
    assert!(touched.contains(&json!(claude)), "{touched:?}");
    let text = fs::read_to_string(&claude).unwrap();
    assert!(text.starts_with("# Mine") && text.contains("Short words."));

    // Something else writes there between the plan and the change.
    let away = json!({ "do": "rule_delete", "title": "Style" });
    let plan = desktop.ask("agentcfg_plan", json!({ "intent": away }));
    fs::write(&claude, format!("{text}\n## Tests\n\nRun them.\n")).unwrap();
    let args = json!({ "intent": away, "token": plan["token"] });
    assert_eq!(desktop.refused("agentcfg_apply", args), "changed-on-disk");

    // A second change, and back to before it.
    let shorter =
        json!({ "do": "rule_put", "title": "Style", "body": "Few words.", "agents": ["claude"] });
    change(&mut desktop, shorter);
    let kept = desktop.ask("agentcfg_backups", json!({}));
    let kept = kept.as_array().unwrap();
    assert_eq!(kept.len(), 2);
    let path = place.person().join(".claude/CLAUDE.md");
    assert_eq!(kept[0]["files"], json!([path]));
    let what = kept[0]["what"].as_str().unwrap();
    assert!(what.starts_with("~/.claude/CLAUDE.md: "), "{what}");
    let done = desktop.ask("agentcfg_restore", json!({ "id": kept[0]["id"] }));
    assert_eq!(done["message"], "Restored ~/.claude/CLAUDE.md.");
    let now = fs::read_to_string(&claude).unwrap();
    assert!(now.contains("Short words.") && now.contains("## Tests"));
    assert_ne!(now, before);

    // A project that is not there is not taken for the person's own files.
    let gone = json!({ "root": person.join("gone") });
    let no = "The project folder is not there any more.";
    assert_eq!(desktop.refused("agentcfg_scan", gone), no);
    for bad in [json!({}), json!({ "intent": { "do": "x" } })] {
        assert_eq!(desktop.refused("agentcfg_plan", bad), "bad arguments");
    }

    // A phone that may do everything may do this too, and one that may look not.
    let on = json!({ "key": "remoteAccess", "value": true });
    desktop.ask("settings_set", on);
    network(&mut desktop, "ready");
    let (_, token) = net.lets_in();
    let mut phone = net.phone(&format!("{token}&engine=1")).unwrap();
    let scan = phone.ask("agentcfg_scan", json!({}));
    assert_eq!(states(&scan, "rules", "Tests")[0], "on");
    let mut phone = net.who_looks("&engine=1");
    let no = phone.refused("agentcfg_scan", json!({}));
    assert_eq!(no, "this device is view-only");
}

#[test]
fn skills_come_from_a_repository() {
    let place = Place::new("setup-repo");
    let person = fs::canonicalize(place.person()).unwrap();
    set_up(&person);
    let origin = person.join("origin");
    let skill = "---\nname: notes\ndescription: Writes notes\n---\nWrite.\n";
    put(&origin.join("skills/notes/SKILL.md"), skill);
    put(&origin.join("skills/notes/scripts/run.sh"), "echo hi\n");
    git(&origin, &["init", "-q"]);
    git(&origin, &["add", "-A"]);
    git(&origin, &["commit", "-q", "-m", "one"]);
    let started = place.command("start").env("SHELL", "/bin/sh").output();
    assert!(started.unwrap().status.success());
    let mut desktop = Desktop::connect(&place);
    desktop.wait(20);

    let from = json!({ "source": "git@example.invalid:team/skills.git" });
    let list = desktop.ask("agentcfg_repo_fetch", from.clone());
    assert_eq!(list["url"], from["source"]);
    let one = &list["skills"][0];
    assert_eq!(
        (&one["name"], &one["installed"]),
        (&json!("notes"), &json!(null))
    );
    assert_eq!(one["files"][1]["script"], true);
    let pick = json!({ "session": list["session"], "picks": ["notes"], "replace": false });
    let done = desktop.ask("agentcfg_repo_install", pick.clone());
    assert_eq!(done["message"], "Installed notes.");
    assert_eq!(states(&done["scan"], "skills", "notes"), ["on"; 5]);
    assert!(person.join(".claude/skills/notes/scripts/run.sh").is_file());
    let gone = desktop.refused("agentcfg_repo_install", pick);
    assert_eq!(gone, "That list is not there any more. Fetch again.");
    let copies = place.0.join("tmp/agentcfg");
    assert!(!copies.exists());

    // Not wanted after all.
    let list = desktop.ask("agentcfg_repo_fetch", from.clone());
    assert_eq!(list["skills"][0]["installed"]["changed"], json!([]));
    let session = json!({ "session": list["session"] });
    desktop.ask("agentcfg_repo_cancel", session);
    assert!(!copies.exists());
    for bad in ["file:///etc", "skills", "-x"] {
        let no = desktop.refused("agentcfg_repo_fetch", json!({ "source": bad }));
        assert!(no.ends_with('.'), "{no}");
    }

    // Stopped by the person, and then by the end of the engine.
    let slow = person.join("slow");
    let mut other = Desktop::open(&place);
    other.wait(20);
    let fetch = |desktop: &mut Desktop| -> i32 {
        fs::write(&slow, "").unwrap();
        let fetch = json!({ "op": "rpc", "rid": 1, "cmd": "agentcfg_repo_fetch", "args": from });
        desktop.say(fetch);
        let mut pid = String::new();
        until("ssh to be at it", || {
            pid = fs::read_to_string(&slow).unwrap();
            pid.ends_with('\n')
        });
        pid.trim().parse().unwrap()
    };
    let ssh = fetch(&mut desktop);
    let busy = other.refused("agentcfg_repo_fetch", json!({ "source": "a/b" }));
    assert_eq!(busy, "Another fetch or install is still running.");
    other.ask("agentcfg_repo_cancel", json!({}));
    let said = desktop.event("rpc_result").unwrap();
    assert_eq!(
        (&said["rid"], &said["error"]),
        (&json!(1), &json!("stopped"))
    );
    assert!(gone_within(ssh, Duration::from_secs(3)));

    let ssh = fetch(&mut desktop);
    assert!(alive(ssh));
    place.ok("stop");
    assert!(gone_within(ssh, Duration::from_secs(3)));
    assert!(!copies.exists());
}
