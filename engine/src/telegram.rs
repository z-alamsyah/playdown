//! Telegram (CONTRACT.md, K6.6, `telegram`): the person's own bot tells a chat
//! when an agent needs them or is done, and does a few things from there.
//!
//! The bot asks Telegram for what was written to it, so nothing comes in from
//! outside. It listens to one chat, the one in the settings. What it says of a
//! session goes through `redact` first.
//!
//! For the sessions it is a client like any other, only in this process
//! (`sessions.rs`): so it has those of the other computers of the group too.

mod bot;
mod sessions;

use crate::api::Api;
use crate::group::Group;
use crate::remote::devices::now;
use crate::remote::redact::redact;
use crate::remote::web::AppState;
use bot::{listen, Bot, No, Patience};
use serde_json::{json, Value};
use sessions::{Session, Sessions};
use std::collections::VecDeque;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc;
use tokio::task::{JoinHandle, JoinSet};
use tokio::time::{sleep, sleep_until, Instant};

/// For the tests, in development builds only: where Telegram is.
pub const AT_ENV: &str = "PLAYDOWN_ENGINE_TELEGRAM";

/// The token and the chat are set one after the other.
const SETTLED: Duration = Duration::from_millis(500);
/// Telegram keeps what was written while this computer slept. Nothing is typed
/// that somebody asked for so many seconds ago.
const TOO_LATE: u64 = 300;
/// Messages whose buttons still work.
const ASKED: usize = 50;
/// For how long it is said that another program has the bot too, after that was
/// last seen: the two take turns.
const TAKEN_FOR: Duration = Duration::from_secs(300);
/// Of a text, the end: Telegram takes 4,096 characters in a message.
const TEXT: usize = 3200;
const NAME: usize = 80;
const LISTED: usize = 50;

#[derive(Debug, Clone, Default, PartialEq)]
pub enum State {
    #[default]
    Off,
    Starting,
    Ready {
        bot: String,
    },
    Error {
        error: &'static str,
        hint: &'static str,
    },
}

impl State {
    /// The line of `remote_state` and of the event `remote`.
    pub fn line(&self) -> Value {
        let state = match self {
            State::Off => "off",
            State::Starting => "starting",
            State::Ready { .. } => "ready",
            State::Error { .. } => "error",
        };
        let mut line = json!({ "event": "telegram", "state": state });
        match self {
            State::Ready { bot } => line["bot"] = json!(bot),
            State::Error { error, hint } => {
                (line["error"], line["hint"]) = (json!(error), json!(hint));
            }
            _ => {}
        }
        line
    }
}

const WRONG_TOKEN: State = State::Error {
    error: "Telegram does not know this bot.",
    hint: "Copy the token from @BotFather again.",
};
const AWAY: State = State::Error {
    error: "Telegram cannot be reached.",
    hint: "It is tried again by itself.",
};
const NO_CHAT: State = State::Error {
    error: "There is no chat yet.",
    hint: "Send the bot a message: it answers with the ID of the chat.",
};
const WRONG_CHAT: State = State::Error {
    error: "The bot cannot write to this chat.",
    hint: "Send the bot a message in Telegram, and check the ID of the chat.",
};
const TAKEN: State = State::Error {
    error: "Another program uses this bot too.",
    hint: "Messages still come, but not everything you send the bot gets here. \
           Make a bot for each computer with @BotFather.",
};

#[derive(Clone, PartialEq)]
struct Wanted {
    token: String,
    /// Empty: nobody has said it yet.
    chat: String,
}

impl Wanted {
    fn set(api: &Api) -> Option<Wanted> {
        let text = |key| api.settings.get(key).as_str().unwrap_or_default().into();
        let wanted = Wanted {
            token: text("telegramToken"),
            chat: text("telegramChat"),
        };
        Some(wanted).filter(|wanted| !wanted.token.is_empty())
    }

    /// The sessions of a Member are the Master's to tell of.
    fn here(api: &Api) -> Option<Wanted> {
        Wanted::set(api).filter(|_| api.master().is_none())
    }
}

/// Have the bot at work as the settings say, until the task is aborted.
pub fn keep(api: Arc<Api>, group: Arc<Group>, state: AppState) -> JoinHandle<()> {
    tokio::spawn(async move {
        let (mut access, mut role) = (api.access(), group.watch());
        // The chat hears of a change, not of every start of the engine.
        let mut known = Wanted::set(&api);
        loop {
            let (wanted, set) = (Wanted::here(&api), Wanted::set(&api));
            let is_new = set != known;
            known = set;
            let works = async {
                match &wanted {
                    Some(wanted) => work(&api, &state, wanted, is_new).await,
                    None => api.set_telegram(State::Off),
                }
                std::future::pending::<()>().await
            };
            let changes = async {
                while Wanted::here(&api) == wanted {
                    tokio::select! {
                        Ok(()) = access.changed() => {}
                        Ok(()) = role.changed() => {}
                        else => return std::future::pending().await,
                    }
                }
            };
            tokio::select! {
                () = works => {}
                () = changes => {}
            }
            sleep(SETTLED).await;
        }
    })
}

/// Until this bot can do nothing any more.
async fn work(api: &Api, state: &AppState, wanted: &Wanted, is_new: bool) {
    api.set_telegram(State::Starting);
    let bot = Arc::new(Bot::new(&wanted.token));
    let mut patience = Patience::default();
    let name = loop {
        match bot.call("getMe", json!({})).await {
            Ok(it) => break it["username"].as_str().unwrap_or_default().to_string(),
            Err(No::Token) => return api.set_telegram(WRONG_TOKEN),
            Err(no) => {
                api.set_telegram(AWAY);
                sleep(patience.after(&no)).await;
            }
        }
    };
    let mut work = Work {
        bot: bot.clone(),
        name,
        chat: wanted.chat.clone(),
        sessions: Sessions::new(state.clone()),
        listed: Vec::new(),
        asked: VecDeque::new(),
        run: rand::random(),
        number: 0,
        refused: false,
        away: false,
        taken: None,
        patience,
        again: Instant::now(),
    };
    if !wanted.chat.is_empty() {
        work.begin(is_new).await;
    }
    let (to, mut heard) = mpsc::channel(4);
    let mut listens = JoinSet::new();
    listens.spawn(listen(bot, to));
    loop {
        api.set_telegram(work.state());
        let (again, over) = (work.again, work.taken.unwrap_or(work.again));
        tokio::select! {
            Some(said) = heard.recv() => match said {
                Err(No::Token) => return api.set_telegram(WRONG_TOKEN),
                said => work.hears(said).await,
            },
            () = work.sessions.news() => {}
            () = sleep_until(again), if work.sessions.to_tell().is_some() => {}
            () = sleep_until(over), if work.taken.is_some() => work.taken = None,
        }
        work.tell().await;
    }
}

struct Work {
    bot: Arc<Bot>,
    /// How people find it in Telegram.
    name: String,
    chat: String,
    sessions: Sessions,
    /// The list that the numbers of `/tail` and `/send` are from.
    listed: Vec<Session>,
    /// What the buttons are about that were sent, until one was pressed.
    asked: VecDeque<(u32, Option<Session>)>,
    /// Buttons of an engine before this one are not for this one.
    run: u32,
    number: u32,
    /// The chat does not take the bot's messages.
    refused: bool,
    away: bool,
    /// Another program has the bot too: said until then.
    taken: Option<Instant>,
    patience: Patience,
    /// Before this nothing is sent once more.
    again: Instant,
}

/// Text of a session as part of a message.
fn safe(text: &str) -> String {
    in_html(&redact(text))
}

fn in_html(text: &str) -> String {
    let text = text.replace('&', "&amp;").replace('<', "&lt;");
    text.replace('>', "&gt;")
}

/// The end of a text, from the start of a line if there is one.
fn end_of(text: &str) -> &str {
    let text = text.trim();
    let Some(cut) = text.len().checked_sub(TEXT).filter(|cut| *cut > 0) else {
        return text;
    };
    let cut = (cut..text.len()).find(|at| text.is_char_boundary(*at));
    let end = &text[cut.unwrap_or(text.len())..];
    end.split_once('\n').map_or(end, |(_, whole)| whole)
}

fn block(text: &str) -> String {
    format!("<pre>{}</pre>", in_html(end_of(text)))
}

/// What a button types, with its name.
const KEYS: [(&str, &str, &str); 6] = [
    ("enter", "Enter", "\r"),
    ("esc", "Esc", "\x1b"),
    ("1", "1", "1"),
    ("2", "2", "2"),
    ("3", "3", "3"),
    ("ctrlc", "^C", "\x03"),
];
const YES: (&str, &str) = ("yes", "Allow");
const NO: (&str, &str) = ("no", "Deny");

const HELP: &str = "\
/status - the sessions, and how they are
/tail 1 - what session 1 shows, or its last answer
/send 1 text - type the text into session 1, or send it to Claude there

The numbers are those of /status.";

impl Work {
    fn state(&self) -> State {
        match () {
            () if self.chat.is_empty() => NO_CHAT,
            () if self.away => AWAY,
            () if self.refused => WRONG_CHAT,
            () if self.taken.is_some() => TAKEN,
            () => State::Ready {
                bot: self.name.clone(),
            },
        }
    }

    async fn begin(&mut self, is_new: bool) {
        let chat = json!({ "chat_id": self.chat });
        self.refused = matches!(self.bot.call("getChat", chat).await, Err(No::Refused));
        let commands = json!([
            { "command": "status", "description": "The sessions, and how they are" },
            { "command": "tail", "description": "What a session shows: /tail 1" },
            { "command": "send", "description": "Type into a session: /send 1 text" },
            { "command": "help", "description": "What this bot does" },
        ]);
        let commands = json!({ "commands": commands });
        let _ = self.bot.call("setMyCommands", commands).await;
        if is_new && !self.refused {
            let name = in_html(&crate::remote::computer_name());
            let text = format!(
                "Playdown on <b>{name}</b> writes here from now on when an agent needs you, \
                 and when it is done.\n\n{HELP}"
            );
            let _ = self.send(text, None).await;
        }
    }

    async fn send(&mut self, text: String, buttons: Option<Value>) -> Result<(), No> {
        let mut body = json!({ "chat_id": self.chat, "text": text, "parse_mode": "HTML" });
        if let Some(buttons) = buttons {
            body["reply_markup"] = json!({ "inline_keyboard": buttons });
        }
        let sent = self.bot.call("sendMessage", body).await;
        match &sent {
            Err(No::Refused) => self.refused = true,
            Err(_) => self.away = true,
            Ok(_) => (self.refused, self.away) = (false, false),
        }
        sent.map(drop)
    }

    /// Everything that is still so. What cannot be sent now is sent later, if it
    /// is still so then.
    async fn tell(&mut self) {
        if self.chat.is_empty() || Instant::now() < self.again {
            return;
        }
        while let Some(session) = self.sessions.to_tell() {
            let (text, buttons) = self.news_of(&session).await;
            match self.send(text, buttons).await {
                Err(no @ No::Later(_)) => {
                    self.again = Instant::now() + self.patience.after(&no);
                    return;
                }
                _ => self.sessions.told(&session),
            }
            self.patience = Patience::default();
        }
    }

    fn title(&self, session: &Session) -> String {
        let name: String = session.name.chars().take(NAME).collect();
        let mut title = format!("<b>{}</b>", safe(&name));
        if let Some(computer) = self.sessions.computer(session) {
            title += &format!(" on {}", in_html(computer));
        }
        title
    }

    async fn news_of(&mut self, session: &Session) -> (String, Option<Value>) {
        let title = self.title(session);
        if !session.waits() {
            return (format!("{title} is done"), None);
        }
        let mut text = format!("{title} needs you");
        let rows: Vec<Vec<(&str, &str)>> = if session.is_chat {
            let (what, may_answer) = question(&session.ask);
            text += &format!("\n{what}");
            may_answer.then(|| vec![YES, NO]).into_iter().collect()
        } else {
            if let Some(screen) = self.sessions.screen(session, 8).await {
                text += &format!("\n{}", block(&redact(&screen)));
            }
            let keys = KEYS.map(|(key, name, _)| (key, name));
            vec![keys[..2].to_vec(), keys[2..].to_vec()]
        };
        if rows.is_empty() || self.sessions.only_looks(session) {
            return (text, None);
        }
        self.number += 1;
        self.asked.push_back((self.number, Some(session.clone())));
        if self.asked.len() > ASKED {
            self.asked.pop_front();
        }
        let of = format!("{:x}:{}", self.run, self.number);
        let button = |(key, name)| json!({ "text": name, "callback_data": format!("{of}:{key}") });
        let rows = rows.into_iter().map(|row| row.into_iter().map(button));
        (text, Some(rows.map(Iterator::collect::<Value>).collect()))
    }

    async fn hears(&mut self, said: Result<Vec<Value>, No>) {
        let updates = match said {
            Ok(updates) => updates,
            Err(No::Taken) => return self.taken = Some(Instant::now() + TAKEN_FOR),
            Err(_) => return self.away = true,
        };
        self.away = false;
        for update in updates {
            if update["callback_query"].is_object() {
                self.pressed(&update["callback_query"]).await;
                continue;
            }
            let message = &update["message"];
            let (Some(chat), Some(text)) =
                (message["chat"]["id"].as_i64(), message["text"].as_str())
            else {
                continue;
            };
            if self.chat.is_empty() {
                let text = format!(
                    "The ID of this chat is <code>{chat}</code>. Enter it in Playdown on your \
                     computer, where you entered the token of this bot."
                );
                let body = json!({ "chat_id": chat, "text": text, "parse_mode": "HTML" });
                let _ = self.bot.call("sendMessage", body).await;
            } else if chat.to_string() == self.chat {
                let age = now().saturating_sub(message["date"].as_u64().unwrap_or_default());
                if let Some(answer) = self.command(text, chat > 0, age).await {
                    let _ = self.send(answer, None).await;
                }
            }
            // Someone else found the bot: they get no answer.
        }
    }

    /// `alone`: nobody but the person writes in this chat. `age`: how many seconds
    /// ago it was written.
    async fn command(&mut self, text: &str, alone: bool, age: u64) -> Option<String> {
        let (word, rest) = cut(text);
        // In a group it can be `/status@name_of_the_bot`.
        let (word, bot) = word.split_once('@').unwrap_or((word, &self.name));
        if !bot.eq_ignore_ascii_case(&self.name) {
            return None;
        }
        Some(match word {
            "/start" | "/help" => HELP.into(),
            "/status" => self.status(),
            "/tail" => match self.numbered(rest) {
                Err(why) => why,
                Ok((session, _)) => {
                    let shown = match session.is_chat {
                        true => self.sessions.last_answer(&session).await,
                        false => self.sessions.screen(&session, 25).await,
                    };
                    let title = self.title(&session);
                    match shown {
                        Some(shown) => format!("{title}\n{}", block(&redact(&shown))),
                        None => format!("{title} shows nothing"),
                    }
                }
            },
            "/send" => match self.numbered(rest) {
                Err(why) => why,
                Ok((_, "")) => "What should be sent? /send 1 text".into(),
                Ok(_) if age > TOO_LATE => format!(
                    "This came {} minutes late, so nothing was sent. Send it again if you still \
                     want it.",
                    age / 60
                ),
                Ok((session, _)) if self.sessions.only_looks(&session) => ONLY_LOOKS.into(),
                Ok((session, text)) => {
                    let title = self.title(&session);
                    match self.sessions.send(&session, text).await {
                        Ok(()) => format!("Sent to {title}"),
                        Err(why) => format!("Not sent to {title}: {why}"),
                    }
                }
            },
            _ if alone => HELP.into(),
            _ => return None,
        })
    }

    fn status(&mut self) -> String {
        self.listed = self.sessions.open();
        if self.listed.is_empty() {
            return "No session is open in Playdown.".into();
        }
        let mut lines: Vec<String> = (self.listed.iter().take(LISTED).enumerate())
            .map(|(at, session)| format!("{}. {}: {}", at + 1, self.title(session), session.status))
            .collect();
        if self.listed.len() > LISTED {
            lines.push(format!("and {} more", self.listed.len() - LISTED));
        }
        lines.join("\n")
    }

    /// The session with the number that `rest` starts with, and what follows.
    /// `Err`: what is wrong with it.
    fn numbered<'a>(&mut self, rest: &'a str) -> Result<(Session, &'a str), String> {
        if self.listed.is_empty() {
            self.listed = self.sessions.open();
        }
        let (number, rest) = cut(rest);
        let at = number.parse::<usize>().ok().and_then(|n| n.checked_sub(1));
        let meant = at.and_then(|at| self.listed.get(at));
        let meant = meant.ok_or("Which session? /status has their numbers.")?;
        let now = self.sessions.now(meant);
        let now = now.ok_or("That session is not open any more. /status has those that are.")?;
        Ok((now, rest))
    }

    async fn pressed(&mut self, press: &Value) {
        let chat = press["message"]["chat"]["id"].as_i64();
        if self.chat.is_empty() || chat.map(|chat| chat.to_string()).as_ref() != Some(&self.chat) {
            return;
        }
        let said = self
            .answered(press["data"].as_str().unwrap_or_default())
            .await;
        let body = json!({ "callback_query_id": press["id"], "text": said });
        let _ = self.bot.call("answerCallbackQuery", body).await;
    }

    /// Do what a button says, but only while the session waits for just that.
    async fn answered(&mut self, data: &str) -> String {
        let mut parts = data.splitn(3, ':');
        let run = parts.next() == Some(&format!("{:x}", self.run));
        let number = parts.next().and_then(|n| n.parse::<u32>().ok());
        let key = parts.next().unwrap_or_default();
        let mut asked = self.asked.iter_mut();
        let Some((_, asked)) = asked.find(|(n, _)| run && Some(*n) == number) else {
            return "This message is too old.".into();
        };
        let still = asked.clone().filter(|session| self.sessions.still(session));
        let Some(session) = still else {
            return "It does not wait for this any more.".into();
        };
        if self.sessions.only_looks(&session) {
            return ONLY_LOOKS.into();
        }
        if session.is_chat {
            let named = [YES, NO].into_iter().find(|(name, _)| *name == key);
            let Some((_, name)) = named else {
                return String::new();
            };
            *asked = None;
            self.sessions.answer(&session, key == YES.0).await;
            return format!("Sent: {name}");
        }
        let Some((_, name, types)) = KEYS.into_iter().find(|(name, ..)| *name == key) else {
            return String::new();
        };
        // The list of sessions follows a moment later. Twice is not meant.
        *asked = None;
        self.sessions.types(&session, types).await;
        format!("Sent: {name}")
    }
}

const ONLY_LOOKS: &str = "That computer lets others only look.";

/// The first word, and what follows it.
fn cut(text: &str) -> (&str, &str) {
    let text = text.trim();
    let (word, rest) = text.split_once(char::is_whitespace).unwrap_or((text, ""));
    (word, rest.trim())
}

/// What a chat waits for, from its `pv` in the list of sessions. `true`: yes or
/// no is an answer to it.
fn question(ask: &Value) -> (String, bool) {
    let text = |key: &str| ask[key].as_str().unwrap_or_default();
    if ask["plan"] == true {
        return ("Its plan is ready. Read it in Playdown.".into(), false);
    }
    if let Some(question) = ask["q"][0]["q"].as_str() {
        let options = ask["q"][0]["o"].as_array().into_iter().flatten();
        let options = options.filter_map(|o| o["l"].as_str());
        let options: String = options.map(|o| format!("\n- {}", safe(o))).collect();
        let text = format!("{}{options}\nAnswer it in Playdown.", safe(question));
        return (text, false);
    }
    let what = match text("cmd") {
        "" => safe(format!("{} {}", text("v"), text("d")).trim()),
        command => format!("{}\n{}", safe(text("d")), block(&redact(command))),
    };
    (what.trim().into(), ask["r"].is_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_chat_waits_for_is_said_without_secrets() {
        let run = json!({ "r": "1", "n": "Bash", "v": "Run", "d": "Log in <here>",
                          "cmd": "curl -H 'Authorization: Bearer abcdefgh12345678IJKLMNOP'" });
        let (text, may) = question(&run);
        assert!(may, "{text}");
        assert!(text.starts_with("Log in &lt;here&gt;\n<pre>curl"), "{text}");
        assert!(!text.contains("abcdefgh"), "{text}");
        let edit = json!({ "r": "2", "n": "Edit", "v": "Edit", "d": "src/cart.ts" });
        assert_eq!(question(&edit), ("Edit src/cart.ts".into(), true));
        let asks = json!({ "r": "3", "n": "AskUserQuestion",
                           "q": [{ "q": "Which one?", "o": [{ "l": "A & B" }, { "l": "C" }] }] });
        let (text, may) = question(&asks);
        assert_eq!(
            (text.as_str(), may),
            (
                "Which one?\n- A &amp; B\n- C\nAnswer it in Playdown.",
                false
            )
        );
        assert!(!question(&json!({ "r": "4", "plan": true })).1);
    }

    #[test]
    fn of_a_long_text_the_end_is_sent_from_the_start_of_a_line() {
        assert_eq!(end_of(" short \n"), "short");
        let long = format!("{}\nthe end é", "é".repeat(TEXT));
        assert_eq!(end_of(&long), "the end é");
        let one_line = "é".repeat(TEXT);
        assert!(end_of(&one_line).len() <= TEXT);
    }

    #[test]
    fn a_command_is_a_word_and_the_rest_as_it_was_written() {
        assert_eq!(
            cut(" /send  2  yes,\nand  go "),
            ("/send", "2  yes,\nand  go")
        );
        assert_eq!(cut("/status"), ("/status", ""));
    }
}
