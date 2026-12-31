//! `remote`, `pair`, `devices` and `telegram`: who may come in, at a terminal. For a
//! computer without a screen this and `group_cli.rs` is all there is.

use crate::client::{ask, Talk};
use crate::home::Home;
use crate::remote::devices::{Access, DeviceInfo, Devices};
use crate::settings::Settings;
use crate::{complain, is_on, say, turn};
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// How long Tailscale may take to say where this computer is, and to set up an
/// address for browsers.
const UP_WITHIN: Duration = Duration::from_secs(15);
const HTTPS_WITHIN: Duration = Duration::from_secs(45);

/// Change a setting, whether the engine runs or not.
fn set(home: &Home, key: &str, value: Value) -> Result<(), String> {
    home.create()?;
    let _turn = turn(home)?;
    if is_on(home) {
        ask(home, "settings_set", json!({ "key": key, "value": value })).map(drop)
    } else {
        Settings::load(home.settings()).set(key, &value).map(drop)
    }
}

/// `remote`: `wanted` is a setting to change first.
pub fn remote(home: &Home, wanted: Option<(&str, bool)>) -> Result<(), String> {
    if let Some((key, on)) = wanted {
        set(home, key, on.into())?;
    }
    if !is_on(home) {
        let settings = Settings::load(home.settings());
        let word = |key| if settings.is_on(key) { "on" } else { "off" };
        say(&format!(
            "Remote access: {}\nHTTPS address for browsers: {}\nThe engine is not running: playdown-engine start",
            word("remoteAccess"),
            word("remoteHttps"),
        ));
        return Ok(());
    }
    let mut talk = Talk::open(home)?;
    let wants = talk.ask("settings_get", json!({}))?;
    let on = |key: &str| wants[key] == true;
    let network = settled(&mut talk, "network", UP_WITHIN, |state| {
        on("remoteAccess") && state == "off"
    })?;
    let https = settled(&mut talk, "https", HTTPS_WITHIN, |state| {
        on("remoteAccess") && on("remoteHttps") && matches!(state, "off" | "starting")
    })?;
    say(&format!("Remote access: {}", in_words(&network)));
    say(&format!("HTTPS address for browsers: {}", in_words(&https)));
    if network["state"] == "ready" {
        say("Let a phone, tablet or browser in: playdown-engine pair");
    }
    Ok(())
}

/// `telegram`: `on` asks for the bot and the chat first. The token is a secret, so
/// it is not on the command line, where the shell would keep it.
pub fn telegram(home: &Home, on: Option<bool>) -> Result<(), String> {
    match on {
        Some(true) => {
            let token = asks("The token of your bot, from @BotFather: ")?;
            if token.is_empty() {
                return Err("nothing was changed".into());
            }
            let chat = asks("The ID of your chat (empty: write to the bot, it answers with it): ")?;
            set(home, "telegramChat", chat.into())?;
            set(home, "telegramToken", token.into())?;
        }
        Some(false) => {
            set(home, "telegramToken", "".into())?;
            set(home, "telegramChat", "".into())?;
        }
        None => {}
    }
    let there = Settings::load(home.settings()).get("telegramToken") != "";
    if !there || !is_on(home) {
        say(match there {
            true => "Telegram: on\nThe engine is not running: playdown-engine start",
            false => "Telegram: off",
        });
        return Ok(());
    }
    // It waits a moment after a change.
    std::thread::sleep(Duration::from_secs(1));
    let mut talk = Talk::open(home)?;
    let state = settled(&mut talk, "telegram", UP_WITHIN, |state| {
        state == "starting"
    })?;
    say(&format!("Telegram: {}", in_words(&state)));
    Ok(())
}

fn asks(question: &str) -> Result<String, String> {
    let _ = write!(std::io::stdout(), "{question}");
    let _ = std::io::stdout().flush();
    let mut line = String::new();
    let read = std::io::stdin().read_line(&mut line);
    read.map_err(|e| format!("cannot read what you type: {e}"))?;
    Ok(line.trim().to_string())
}

/// One line of `remote_state`, once it is not on its way any more.
fn settled(
    talk: &mut Talk,
    event: &str,
    within: Duration,
    on_its_way: impl Fn(&str) -> bool,
) -> Result<Value, String> {
    let end = Instant::now() + within;
    loop {
        let line = lines(talk)?
            .into_iter()
            .find(|line| line["event"] == event)
            .unwrap_or_default();
        let moving = on_its_way(line["state"].as_str().unwrap_or_default());
        if !moving || Instant::now() > end {
            return Ok(line);
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

pub fn lines(talk: &mut Talk) -> Result<Vec<Value>, String> {
    let mut state = talk.ask("remote_state", json!({}))?;
    Ok(state["lines"]
        .as_array_mut()
        .map(std::mem::take)
        .unwrap_or_default())
}

pub fn text<'a>(line: &'a Value, key: &str) -> &'a str {
    line[key].as_str().unwrap_or_default()
}

fn in_words(line: &Value) -> String {
    match text(line, "state") {
        "ready" if line["event"] == "telegram" => format!("@{}", text(line, "bot")),
        "ready" => text(line, "url").to_string(),
        "error" => format!("not there. {} {}", text(line, "error"), text(line, "hint")),
        other => other.to_string(),
    }
}

/// Ctrl+C was pressed.
pub static ENOUGH: AtomicBool = AtomicBool::new(false);

extern "C" fn enough(_: libc::c_int) {
    ENOUGH.store(true, Ordering::Relaxed);
}

/// From here on that ends nothing by itself, but is told by `ENOUGH`.
pub fn listen_for_ctrl_c() {
    // SAFETY: the handler only sets a flag.
    unsafe { libc::signal(libc::SIGINT, enough as *const () as libc::sighandler_t) };
}

/// `pair`: open pairing, show the codes, and ask the person here about whoever
/// comes, a device or a computer. Ends with the first one that was let in.
pub fn pair(home: &Home) -> Result<(), String> {
    if !is_on(home) {
        return Err("playdown-engine is not running: playdown-engine start".into());
    }
    let mut talk = Talk::open(home)?;
    let known = ids(&lines(&mut talk)?);
    talk.ask("remote_pair", json!({ "open": true }))?;
    // From here on pairing is closed again, however this ends.
    listen_for_ctrl_c();
    let done = wait_for_one(&mut talk, &known);
    let _ = talk.ask("remote_pair", json!({ "open": false }));
    done
}

fn ids(lines: &[Value]) -> Vec<String> {
    let devices = lines.iter().find(|line| line["event"] == "devices");
    let devices = devices.and_then(|line| line["devices"].as_array());
    let ids = devices.into_iter().flatten().map(|d| text(d, "id").into());
    ids.collect()
}

/// Someone who asks to be let in, by number.
#[derive(Debug, PartialEq)]
enum Who {
    Device(u64),
    Computer(u64),
}

struct Asks {
    who: Who,
    in_words: String,
}

impl Asks {
    fn read(who: Who, line: &Value) -> Asks {
        let on = match text(line, "platform") {
            "" => String::new(),
            platform => format!(" ({platform})"),
        };
        let wants = match who {
            Who::Device(_) => "asks to be let in",
            Who::Computer(_) => "asks to join the group of this computer",
        };
        let in_words = format!(
            "\n\"{}\"{on} {wants}. It has to show the same number: {}",
            text(line, "name"),
            digits(line)
        );
        Asks { who, in_words }
    }

    fn question(&self) {
        let _ = write!(
            std::io::stdout(),
            "{}",
            match self.who {
                Who::Device(_) => "Let it in? y = yes, v = yes, but it may look only, n = no: ",
                Who::Computer(_) => "Let it in? y = yes, n = no: ",
            }
        );
        let _ = std::io::stdout().flush();
    }

    fn show(&self) {
        say(&self.in_words);
        self.question();
    }

    /// `false`: that is no answer.
    fn answer(&self, talk: &mut Talk, typed: &str) -> bool {
        let (approve, access) = match (typed.trim().to_lowercase().as_str(), &self.who) {
            ("y" | "yes", _) => (true, "full"),
            ("v" | "view", Who::Device(_)) => (true, "view"),
            ("n" | "no", _) => (false, "view"),
            _ => return false,
        };
        let said = match self.who {
            Who::Device(pid) => {
                let args = json!({ "pid": pid, "approve": approve, "access": access });
                talk.ask("remote_decide", args)
            }
            Who::Computer(req) => {
                talk.ask("group_decide", json!({ "req": req, "approve": approve }))
            }
        };
        if let Err(why) = said {
            complain(&why);
        }
        true
    }
}

/// The number that both sides show, easier to read.
pub fn digits(line: &Value) -> String {
    let digits = text(line, "confirm");
    let (one, two) = digits.split_at_checked(3).unwrap_or((digits, ""));
    format!("{one} {two}")
}

fn wait_for_one(talk: &mut Talk, known: &[String]) -> Result<(), String> {
    let answers = typed();
    // The person is asked about the first one.
    let mut asking: VecDeque<Asks> = VecDeque::new();
    let mut shown = false;
    loop {
        if ENOUGH.load(Ordering::Relaxed) {
            return Err("\nPairing closed.".into());
        }
        if let Some(first) = asking.front() {
            match answers.recv_timeout(Duration::from_millis(100)) {
                Ok(typed) if first.answer(talk, &typed) => {
                    asking.pop_front();
                    if let Some(next) = asking.front() {
                        next.show();
                    }
                }
                Ok(_) => first.question(),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => {
                    return Err("Nobody is here to answer. Pairing closed.".into());
                }
            }
        }
        let wait = Duration::from_millis(if asking.is_empty() { 200 } else { 1 });
        let Some(mut event) = talk.next(wait)? else {
            continue;
        };
        let line = match text(&event, "ev") {
            "engine" if event["stops"] == true => return Err("The engine stopped.".into()),
            "remote" => event["line"].take(),
            "group" => event,
            _ => continue,
        };
        let number = |line: &Value, key: &str| line[key].as_u64().unwrap_or_default();
        let (asks, ended) = match text(&line, "event") {
            "pairing" if line["open"] == true => {
                show(&line, shown);
                shown = true;
                continue;
            }
            // Before it was opened anew, it was closed.
            "pairing" if shown => {
                return Err(match text(&line, "reason") {
                    "expired" => "Nobody came. Pairing closed.",
                    "locked" => "Too many wrong codes. Pairing closed.",
                    _ => "Pairing was closed.",
                }
                .into())
            }
            "request" => {
                let who = Who::Device(number(&line, "pid"));
                match line["end"].as_str() {
                    Some(end) => (None, Some((who, end))),
                    None => (Some(Asks::read(who, &line)), None),
                }
            }
            "devices" => {
                let devices = line["devices"].as_array().cloned().unwrap_or_default();
                let new = devices
                    .iter()
                    .find(|d| !known.contains(&text(d, "id").to_string()));
                let Some(new) = new else { continue };
                let may = match text(new, "access") {
                    "view" => "It may look only.",
                    _ => "It may do everything.",
                };
                say(&format!("\"{}\" is paired. {may}", text(new, "name")));
                if line["saved"] == false {
                    complain(&format!("The list is not saved: {}", text(&line, "error")));
                }
                return Ok(());
            }
            // Of the group.
            _ => {
                let (new, end) = (&line["request"], &line["request_end"]);
                if text(end, "end") == "approved" {
                    say("It is a Member of this computer's group now: playdown-engine group");
                    return Ok(());
                }
                let asks = new
                    .is_object()
                    .then(|| Asks::read(Who::Computer(number(new, "req")), new));
                let ended = end["end"].as_str();
                (
                    asks,
                    ended.map(|how| (Who::Computer(number(end, "req")), how)),
                )
            }
        };
        if let Some(asks) = asks {
            if asking.is_empty() {
                asks.show();
            }
            asking.push_back(asks);
        }
        if let Some((who, end)) = ended {
            let was_first = asking.front().is_some_and(|first| first.who == who);
            asking.retain(|asks| asks.who != who);
            if let Some(why) = turned_away(end) {
                say(why);
            }
            if let Some(next) = asking.front().filter(|_| was_first) {
                next.show();
            }
        }
    }
}

fn turned_away(end: &str) -> Option<&'static str> {
    Some(match end {
        "denied" => "It was turned away. Pairing is still open; Ctrl+C closes it.",
        "left" => "\nIt stopped waiting.",
        "timeout" => "\nNobody answered in time: it was turned away.",
        "full" => "\nThe list is full: remove a device first (playdown-engine devices revoke).",
        _ => return None,
    })
}

/// The codes. `again`: the address for browsers came or went, so they are
/// shown once more.
fn show(line: &Value, again: bool) {
    let app = &line["app"];
    let minutes = line["expires"].as_u64().unwrap_or_default();
    let minutes = minutes.saturating_sub(now()).div_ceil(60);
    if !again {
        say(&format!(
            "Pairing is open for {minutes} minutes, for one device or computer. Ctrl+C closes it."
        ));
    }
    if let Some(code) = line["code"].as_str() {
        say(&format!(
            "\nIN A BROWSER, code {code}. Whoever types it is let in at once.\n{}\n{}",
            text(line, "url"),
            text(line, "qr")
        ));
    }
    if again {
        return;
    }
    let addrs = app["addrs"].as_array().into_iter().flatten();
    let addrs: Vec<&str> = addrs.map(|a| text(a, "addr")).collect();
    say(&format!(
        "\nIN THE PLAYDOWN APP, code {} at {}. You are asked here first.\n{}\n{}",
        text(app, "code"),
        addrs.join(" or "),
        text(app, "link"),
        text(app, "qr")
    ));
    if let Some(link) = line["computer"]["link"].as_str() {
        say(&format!(
            "ON ANOTHER COMPUTER, to open it from here. You are asked here first.\nplaydown-engine group join '{link}'\n"
        ));
    }
    if line["code"].is_null() {
        say("For a browser: playdown-engine remote https on");
    }
}

pub fn now() -> u64 {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    now.map_or(0, |d| d.as_secs())
}

/// Lines from the keyboard. Reading blocks, so it is done beside the rest.
pub fn typed() -> Receiver<String> {
    let (tell, told) = mpsc::channel();
    std::thread::spawn(move || {
        for line in std::io::stdin().lines().map_while(Result::ok) {
            if tell.send(line).is_err() {
                return;
            }
        }
    });
    told
}

/// What to do with the list of devices.
#[derive(Debug, PartialEq)]
pub enum Change {
    Revoke,
    Rename(String),
    Access(Access),
}

/// `devices`: the list, or a change of one that is in it.
pub fn devices(home: &Home, change: Option<(String, Change)>) -> Result<(), String> {
    let Some((id, change)) = change else {
        let list = list(home)?;
        if list.is_empty() {
            say("No device is paired: playdown-engine pair");
        }
        for device in &list {
            say(&in_a_line(device));
        }
        return Ok(());
    };
    home.create()?;
    let _turn = turn(home)?;
    let list = list(home)?;
    let mut fit = list.iter().filter(|d| text(d, "id").starts_with(&id));
    let device = match (fit.next(), fit.next()) {
        (Some(device), None) => device,
        (None, _) => {
            return Err(format!(
                "no device has the ID {id}: playdown-engine devices"
            ))
        }
        _ => return Err(format!("more than one ID begins with {id}")),
    };
    let (id, name) = (text(device, "id"), text(device, "name"));
    if is_on(home) {
        let (cmd, args) = match &change {
            Change::Revoke => ("remote_revoke", json!({ "id": id })),
            Change::Rename(name) => ("remote_rename", json!({ "id": id, "name": name })),
            Change::Access(access) => {
                let access = access.as_str();
                ("remote_access", json!({ "id": id, "access": access }))
            }
        };
        ask(home, cmd, args)?;
    } else {
        let devices = Devices::load(home.devices());
        match &change {
            Change::Revoke => devices.revoke(id).is_some(),
            Change::Rename(name) => devices.rename(id, name),
            Change::Access(access) => devices.set_access(id, *access),
        };
        if let Some(why) = devices.unsaved() {
            return Err(format!("the list is not saved: {why}"));
        }
    }
    say(&match change {
        Change::Revoke => format!("\"{name}\" was removed."),
        Change::Rename(new) => format!("\"{name}\" is now called \"{new}\"."),
        Change::Access(Access::View) => format!("\"{name}\" may look only."),
        Change::Access(Access::Full) => format!("\"{name}\" may do everything."),
    });
    Ok(())
}

fn list(home: &Home) -> Result<Vec<Value>, String> {
    if is_on(home) {
        let lines = lines(&mut Talk::open(home)?)?;
        let devices = lines.into_iter().find(|line| line["event"] == "devices");
        let devices =
            devices.and_then(|mut line| line["devices"].as_array_mut().map(std::mem::take));
        return Ok(devices.unwrap_or_default());
    }
    if !home.devices().exists() {
        return Ok(Vec::new());
    }
    let devices = Devices::load(home.devices()).snapshot();
    Ok(devices.iter().map(DeviceInfo::to_json).collect())
}

fn in_a_line(device: &Value) -> String {
    let mut facts = vec![text(device, "kind").to_string()];
    facts.extend(Some(text(device, "platform").to_string()).filter(|p| !p.is_empty()));
    if text(device, "access") == Access::View.as_str() {
        facts.push("may look only".into());
    }
    facts.push(match (device["online"] == true, device["seen"].as_u64()) {
        (true, _) => "online".into(),
        (_, Some(seen)) if seen > 0 => format!("last here {}", ago(now().saturating_sub(seen))),
        _ => "never here yet".into(),
    });
    format!(
        "{}  {}  ({})",
        text(device, "id"),
        text(device, "name"),
        facts.join(", ")
    )
}

pub fn ago(seconds: u64) -> String {
    let of = |n: u64, what: &str| format!("{n} {what}{} ago", if n == 1 { "" } else { "s" });
    match seconds {
        0..60 => "just now".into(),
        60..3600 => of(seconds / 60, "minute"),
        3600..86400 => of(seconds / 3600, "hour"),
        _ => of(seconds / 86400, "day"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_device_is_one_line() {
        let phone = json!({
            "id": "00aa11bb22cc33dd", "name": "Pixel 8", "kind": "app",
            "platform": "Android 14", "access": "view", "online": false, "seen": now() - 7300,
        });
        assert_eq!(
            in_a_line(&phone),
            "00aa11bb22cc33dd  Pixel 8  (app, Android 14, may look only, last here 2 hours ago)"
        );
        assert_eq!(ago(59), "just now");
        assert_eq!(ago(61), "1 minute ago");
        assert_eq!(ago(3 * 86400), "3 days ago");
    }
}
