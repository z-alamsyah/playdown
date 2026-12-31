//! A made-up Telegram with one bot and one chat that it may write to.

use super::until;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const TOKEN: &str = "123:made-up";
pub const CHAT: i64 = 42;

#[derive(Default)]
struct There {
    /// What the bot did, but for asking for news.
    calls: Vec<(String, Value)>,
    /// What was written to it, until it says that it has that.
    news: Vec<Value>,
    number: i64,
    /// Something that comes in between: an answer for the next call of a method.
    instead: Option<(&'static str, Value)>,
}

pub struct Telegram {
    pub at: String,
    there: Arc<Mutex<There>>,
    read: usize,
}

fn no(code: u16, more: Value) -> Value {
    json!({ "ok": false, "error_code": code, "description": "No", "parameters": more })
}

impl Telegram {
    pub fn new() -> Telegram {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let at = format!("http://{}", listener.local_addr().unwrap());
        let there = Arc::<Mutex<There>>::default();
        let all = there.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let there = all.clone();
                std::thread::spawn(move || while serve(&stream, &there).is_some() {});
            }
        });
        Telegram { at, there, read: 0 }
    }

    /// The next message that the bot sends.
    pub fn message(&mut self) -> Value {
        self.call("sendMessage")
    }

    /// The next thing of this kind that the bot does.
    pub fn call(&mut self, method: &str) -> Value {
        let mut found = None;
        let so_far = format!("{method} after {:?}", self.there.lock().unwrap().calls);
        until(&so_far, || {
            let there = self.there.lock().unwrap();
            let mut new = there.calls.iter().enumerate().skip(self.read);
            found = new
                .find(|(_, (of, _))| of == method)
                .map(|(at, (_, body))| (at, body.clone()));
            found.is_some()
        });
        let (at, body) = found.unwrap();
        self.read = at + 1;
        body
    }

    /// The bot does nothing more, for a while.
    pub fn is_quiet(&self) {
        std::thread::sleep(Duration::from_millis(700));
        let there = self.there.lock().unwrap();
        let more = &there.calls[self.read..];
        assert!(more.is_empty(), "{more:?}");
    }

    fn comes(&self, mut update: Value) {
        let mut there = self.there.lock().unwrap();
        there.number += 1;
        update["update_id"] = json!(there.number);
        there.news.push(update);
    }

    /// Someone writes to the bot, in this chat and so many seconds ago.
    pub fn writes_in(&self, chat: i64, text: &str, ago: u64) {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
        let message = json!({ "message_id": 1, "date": now.as_secs() - ago, "text": text,
                              "chat": { "id": chat } });
        self.comes(json!({ "message": message }));
    }

    /// The person writes to it, and this is its answer.
    pub fn says(&mut self, text: &str) -> String {
        self.writes_in(CHAT, text, 0);
        self.message()["text"].as_str().unwrap().into()
    }

    /// The person presses this button of a message. What Telegram shows them then.
    pub fn presses(&mut self, message: &Value, button: &str) -> String {
        let rows = message["reply_markup"]["inline_keyboard"].as_array();
        let mut buttons = rows.unwrap().iter().flat_map(|row| row.as_array().unwrap());
        let button = buttons.find(|b| b["text"] == button).expect(button);
        let data = button["callback_data"].as_str().unwrap();
        assert!(data.len() <= 64, "{data}");
        self.comes(json!({ "callback_query": {
            "id": "press", "data": data, "message": { "chat": { "id": CHAT } } } }));
        let answer = self.call("answerCallbackQuery");
        assert_eq!(answer["callback_query_id"], "press");
        answer["text"].as_str().unwrap().into()
    }

    /// The next call of this kind gets another answer.
    pub fn refuses(&self, method: &'static str, code: u16, more: Value) {
        self.there.lock().unwrap().instead = Some((method, no(code, more)));
    }
}

/// One request. `None`: the other end is gone.
fn serve(stream: &TcpStream, there: &Mutex<There>) -> Option<()> {
    let mut from = BufReader::new(stream);
    let mut line = String::new();
    from.read_line(&mut line).ok().filter(|n| *n > 0)?;
    let path = line.split(' ').nth(1)?.to_string();
    let mut size = 0;
    loop {
        line.clear();
        from.read_line(&mut line).ok()?;
        if line.trim().is_empty() {
            break;
        }
        if let Some(n) = line.to_lowercase().strip_prefix("content-length:") {
            size = n.trim().parse().ok()?;
        }
    }
    let mut body = vec![0; size];
    from.read_exact(&mut body).ok()?;
    let body = serde_json::from_slice(&body).ok()?;
    let method = path.strip_prefix(&format!("/bot{TOKEN}/"));
    let answer = match method {
        Some(method) => answer(method, body, there),
        None => no(401, json!({})),
    };
    let answer = answer.to_string();
    let head = "HTTP/1.1 200 OK\r\ncontent-type: application/json";
    let mut to = stream;
    write!(
        to,
        "{head}\r\ncontent-length: {}\r\n\r\n{answer}",
        answer.len()
    )
    .ok()
}

fn answer(method: &str, body: Value, there: &Mutex<There>) -> Value {
    let yes = |result: Value| json!({ "ok": true, "result": result });
    {
        let mut there = there.lock().unwrap();
        if let Some((_, no)) = there.instead.take_if(|(of, _)| *of == method) {
            return no;
        }
        if method != "getUpdates" {
            there.calls.push((method.into(), body.clone()));
        }
    }
    let chat = &body["chat_id"];
    let knows = *chat == CHAT || *chat == CHAT.to_string().as_str();
    match method {
        "getMe" => yes(json!({ "id": 1, "is_bot": true, "username": "made_up_bot" })),
        "getChat" | "sendMessage" if !knows => no(400, json!({})),
        "getUpdates" => {
            // Not as long as it says: the engine may be gone by then.
            let mut waits = body["timeout"].as_u64().unwrap().min(2) * 50;
            loop {
                let mut there = there.lock().unwrap();
                let from = body["offset"].as_i64().unwrap();
                there
                    .news
                    .retain(|update| update["update_id"].as_i64() >= Some(from));
                if !there.news.is_empty() || waits == 0 {
                    return yes(json!(there.news));
                }
                drop(there);
                waits -= 1;
                std::thread::sleep(Duration::from_millis(20));
            }
        }
        _ => yes(json!(true)),
    }
}
