//! `group`: the computers of a group, at a terminal. Letting one in is `pair`
//! (`devices_cli.rs`), as for a phone.

use crate::client::{ask, Talk};
use crate::devices_cli::{ago, digits, lines, listen_for_ctrl_c, now, text, typed, ENOUGH};
use crate::home::Home;
use crate::{is_on, say};
use serde_json::{json, Value};
use std::io::Write;
use std::sync::atomic::Ordering;
use std::time::Duration;

#[derive(Debug, PartialEq)]
pub enum What {
    List,
    /// `args` are those of `group_join`.
    Join {
        args: Value,
        yes: bool,
    },
    Leave,
    Rename(String, String),
    Remove(String),
    Access {
        view: bool,
    },
}

impl What {
    /// What comes after `group`.
    pub fn read(args: &mut dyn Iterator<Item = &str>) -> Result<What, String> {
        let which = "which computer? playdown-engine group shows the IDs, and this one is: this";
        let mut next = |missing: &str| {
            let word = args.next().map(str::trim).filter(|word| !word.is_empty());
            word.map(str::to_string).ok_or(missing.to_string())
        };
        Ok(
            match next("join, leave, rename, remove or access?")?.as_str() {
                "join" => {
                    let to =
                        next("which one? The link, or the address and the code, that pair shows")?;
                    let args = if to.starts_with("playdown:") {
                        json!({ "link": to })
                    } else {
                        json!({ "addr": to, "code": next("and its code?")? })
                    };
                    What::Join { args, yes: false }
                }
                "leave" => What::Leave,
                "rename" => What::Rename(next(which)?, next("what should it be called?")?),
                "remove" => What::Remove(next(which)?),
                "access" => match next("full, or view: the Master may look only")?.as_str() {
                    "full" => What::Access { view: false },
                    "view" => What::Access { view: true },
                    _ => return Err("full, or view: the Master may look only".into()),
                },
                other => return Err(format!("unknown here: {other}")),
            },
        )
    }
}

pub fn group(home: &Home, what: What) -> Result<(), String> {
    if !is_on(home) {
        return Err("playdown-engine is not running: playdown-engine start".into());
    }
    match what {
        What::List => {
            let state = ask(home, "group_state", json!({}))?;
            say(&in_words(&state));
        }
        What::Join { args, yes } => return join(home, args, yes),
        What::Leave => {
            ask(home, "group_leave", json!({}))?;
            say("This computer is in no group any more. No device comes in until you say so: playdown-engine remote on");
        }
        What::Rename(id, name) => {
            let (node, old) = if id == "this" {
                this(home)?
            } else {
                member(home, &id)?
            };
            ask(home, "group_rename", json!({ "node": node, "name": name }))?;
            say(&format!("\"{old}\" is now called \"{name}\"."));
        }
        What::Remove(id) => {
            let (node, name) = member(home, &id)?;
            ask(home, "group_remove", json!({ "node": node }))?;
            say(&format!("\"{name}\" is out of the group."));
        }
        What::Access { view } => {
            ask(home, "group_access", json!({ "view": view }))?;
            say(if view {
                "The Master may look only."
            } else {
                "The Master may do everything here."
            });
        }
    }
    Ok(())
}

/// The ID and name of this computer.
fn this(home: &Home) -> Result<(String, String), String> {
    let state = ask(home, "group_state", json!({}))?;
    let this = &state["computers"][0];
    Ok((text(this, "node").into(), text(this, "name").into()))
}

/// The ID and name of the Member whose ID begins with `id`.
fn member(home: &Home, id: &str) -> Result<(String, String), String> {
    let state = ask(home, "group_state", json!({}))?;
    if state["role"] != "master" {
        return Err("this computer has no Members".into());
    }
    let id = id.to_ascii_lowercase();
    let all = state["computers"].as_array().into_iter().flatten();
    let mut fit = all.filter(|c| c["self"] == false && text(c, "node").starts_with(&id));
    match (fit.next(), fit.next()) {
        (Some(one), None) => Ok((text(one, "node").into(), text(one, "name").into())),
        (None, _) => Err(format!(
            "no computer has the ID {id}: playdown-engine group"
        )),
        _ => Err(format!("more than one ID begins with {id}")),
    }
}

fn in_words(state: &Value) -> String {
    let computers = state["computers"].as_array().into_iter().flatten();
    let mut others = computers.filter(|c| c["self"] == false);
    match text(state, "role") {
        "master" => others.map(in_a_line).collect::<Vec<_>>().join("\n"),
        "member" => {
            let master = others.next().unwrap_or(&Value::Null);
            let may = match text(&state["computers"][0], "access") {
                "view" => "It may look only.",
                _ => "It may do everything here.",
            };
            format!(
                "This computer is a Member of \"{}\" ({}), which is {}. {may}",
                text(master, "name"),
                text(master, "addr"),
                text(master, "status"),
            )
        }
        _ => "This computer is in no group.\n  playdown-engine pair        lets another one in, to open it from here\n  playdown-engine group join  has another one open this one".into(),
    }
}

fn in_a_line(computer: &Value) -> String {
    let ram = computer["ram"].as_u64().unwrap_or_default();
    let mut facts = vec![
        text(computer, "platform").to_string(),
        format!("{} cores", computer["cores"]),
        format!("{} GB", (ram + (1 << 29)) >> 30),
    ];
    if text(computer, "access") == "view" {
        facts.push("look only".into());
    }
    let seen = computer["last_seen"].as_u64().unwrap_or_default();
    facts.push(match text(computer, "status") {
        "online" => format!("online, {} ms away", computer["latency_ms"]),
        "update" => "its Playdown has to be updated".into(),
        _ => format!("last here {}", ago(now().saturating_sub(seen))),
    });
    format!(
        "{}  {}  ({})",
        text(computer, "node"),
        text(computer, "name"),
        facts.join(", ")
    )
}

fn join(home: &Home, args: Value, yes: bool) -> Result<(), String> {
    let mut talk = Talk::open(home)?;
    let devices = lines(&mut talk)?;
    let devices = devices.iter().find(|line| line["event"] == "devices");
    let devices = devices.and_then(|line| line["devices"].as_array());
    let devices: Vec<String> = devices
        .into_iter()
        .flatten()
        .map(|device| format!("\"{}\"", text(device, "name")))
        .collect();
    say("This computer becomes a Member of the other one, its Master:\n- The Master can open the terminals, chats and files here.\n- Playdown here opens no other computer.\n- Phones, tablets, browsers and Telegram come in at the Master only, not here.");
    if !devices.is_empty() {
        say(&format!(
            "  These cannot come in here any more: {}",
            devices.join(", ")
        ));
    }
    if !yes {
        let _ = write!(std::io::stdout(), "Join? y = yes, n = no: ");
        let _ = std::io::stdout().flush();
        let answer = typed().recv().unwrap_or_default();
        if !matches!(answer.trim().to_lowercase().as_str(), "y" | "yes") {
            return Err("Nothing was changed.".into());
        }
    }
    listen_for_ctrl_c();
    talk.ask("group_join", args)?;
    loop {
        if ENOUGH.load(Ordering::Relaxed) {
            let _ = talk.ask("group_join_cancel", json!({}));
            return Err("\nGiven up.".into());
        }
        let Some(event) = talk.next(Duration::from_millis(200))? else {
            continue;
        };
        if event["ev"] == "engine" && event["stops"] == true {
            return Err("The engine stopped.".into());
        }
        let join = &event["join"];
        match text(join, "state") {
            "" | "connecting" => {}
            "waiting" => say(&format!(
                "\"{}\" has to show the same number: {}. Say yes there.",
                text(join, "name"),
                digits(join)
            )),
            "approved" => {
                say("Done: this computer is a Member now.");
                return Ok(());
            }
            other => return Err(why(other).into()),
        }
    }
}

/// `join.state` for a person.
fn why(state: &str) -> &'static str {
    match state {
        "denied" => "It was turned away.",
        "timeout" => "Nobody answered there in time.",
        "full" => "That group is full.",
        "busy" => "Another computer is asking there at this moment: try again.",
        "code" => "The code is wrong, or has run out.",
        "fingerprint" => "That is not the computer that the link was made for.",
        "self" => "That is this computer.",
        "update" => "The two have different versions of Playdown: update both.",
        "unreachable" => "Nobody answers at that address. Both need Tailscale, and the other one remote access: playdown-engine remote on",
        _ => "It was given up.",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(line: &str) -> Result<What, String> {
        What::read(&mut line.split_whitespace())
    }

    #[test]
    fn a_group_is_joined_with_a_link_or_an_address_and_a_code() {
        let link = json!({ "link": "playdown://pair?c=K7Q29XMF&a=100.64.0.7" });
        let to = |args: Value| Ok(What::Join { args, yes: false });
        assert_eq!(
            read("join playdown://pair?c=K7Q29XMF&a=100.64.0.7"),
            to(link)
        );
        let code = json!({ "addr": "100.64.0.7", "code": "K7Q2-9XMF" });
        assert_eq!(read("join 100.64.0.7 K7Q2-9XMF"), to(code));
        assert_eq!(read("access view"), Ok(What::Access { view: true }));
        let renamed = What::Rename("this".into(), "Desk".into());
        assert_eq!(read("rename this Desk"), Ok(renamed));
        let renamed = What::Rename("ab12".into(), "Server".into());
        assert_eq!(read("rename ab12 Server"), Ok(renamed));
        for bad in [
            "join",
            "join 100.64.0.7",
            "rename ab12",
            "remove",
            "access",
            "access all",
            "dance",
        ] {
            assert!(read(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_computer_is_one_line() {
        let server = json!({
            "node": "00aa11bb22cc33dd", "name": "Server", "platform": "linux", "cores": 8,
            "ram": 33_285_996_544u64, "status": "online", "latency_ms": 18, "access": "view",
        });
        assert_eq!(
            in_a_line(&server),
            "00aa11bb22cc33dd  Server  (linux, 8 cores, 31 GB, look only, online, 18 ms away)"
        );
    }
}
