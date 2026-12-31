//! What the bot says to Telegram, and hears from it
//! (<https://core.telegram.org/bots/api>).

use serde_json::{json, Value};
use std::time::Duration;
use tokio::sync::mpsc;
use tokio::time::sleep;

/// How long Telegram holds a question when nobody has written, in seconds.
const HELD: u64 = 50;
/// How long an answer takes at most, besides.
const WITHIN: Duration = Duration::from_secs(15);
const AGAIN_AFTER: Duration = Duration::from_secs(3);
const AGAIN_AT_MOST: Duration = Duration::from_secs(60);

/// Why something was not done.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum No {
    /// There is no bot with this token.
    Token,
    /// Another program asks for the same messages.
    Taken,
    /// Telegram does not do this, now or later.
    Refused,
    /// It could not be asked, or has too much to do: later, and not before this.
    Later(Duration),
}

/// How long to wait before the same is tried once more.
#[derive(Default)]
pub struct Patience(u32);

impl Patience {
    pub fn after(&mut self, no: &No) -> Duration {
        let own = AGAIN_AFTER * 2u32.pow(self.0.min(5));
        self.0 += 1;
        match no {
            No::Later(least) => own.min(AGAIN_AT_MOST).max(*least),
            _ => AGAIN_AT_MOST,
        }
    }
}

pub struct Bot {
    http: reqwest::Client,
    /// With the token in it: it is never written down, nor is an error that has
    /// it.
    at: String,
}

impl Bot {
    pub fn new(token: &str) -> Bot {
        let given = std::env::var(super::AT_ENV).ok();
        let given = given.filter(|_| cfg!(feature = "demo"));
        let at = given.unwrap_or_else(|| "https://api.telegram.org".into());
        let http = reqwest::Client::builder().redirect(reqwest::redirect::Policy::none());
        Bot {
            http: http.build().unwrap_or_default(),
            at: format!("{at}/bot{token}"),
        }
    }

    pub async fn call(&self, method: &str, body: Value) -> Result<Value, No> {
        self.ask(method, body, WITHIN).await
    }

    async fn ask(&self, method: &str, body: Value, within: Duration) -> Result<Value, No> {
        let at = format!("{}/{method}", self.at);
        let asked = self.http.post(at).json(&body).timeout(within);
        let later = |_| No::Later(Duration::ZERO);
        let answer = asked.send().await.map_err(later)?;
        let mut said: Value = answer.json().await.map_err(later)?;
        if said["ok"] == true {
            return Ok(said["result"].take());
        }
        Err(match said["error_code"].as_u64() {
            // 404 is a token that does not look like one.
            Some(401 | 404) => No::Token,
            Some(409) => No::Taken,
            Some(400 | 403) => No::Refused,
            _ => {
                let least = said["parameters"]["retry_after"].as_u64();
                No::Later(Duration::from_secs(least.unwrap_or(0).min(3600)))
            }
        })
    }
}

/// Everything that is written to the bot, for as long as somebody wants it.
pub async fn listen(bot: std::sync::Arc<Bot>, to: mpsc::Sender<Result<Vec<Value>, No>>) {
    let mut next = 0;
    let mut patience = Patience::default();
    let mut failed = false;
    loop {
        // After a failure it is soon known whether that is over.
        let held = if failed { 0 } else { HELD };
        // To ask from `next` on is to say that what was before that got here.
        let question = json!({ "offset": next, "timeout": held, "limit": 20,
                               "allowed_updates": ["message", "callback_query"] });
        let within = WITHIN + Duration::from_secs(held);
        let said = match bot.ask("getUpdates", question, within).await {
            Ok(Value::Array(updates)) => Ok(updates),
            Ok(_) => Err(No::Later(Duration::ZERO)),
            Err(no) => Err(no),
        };
        let wait = match &said {
            Ok(updates) => {
                let ids = updates
                    .iter()
                    .filter_map(|update| update["update_id"].as_i64());
                next = ids.map(|id| id + 1).fold(next, i64::max);
                (failed, patience) = (false, Patience::default());
                None
            }
            Err(no) => Some(patience.after(no)),
        };
        // A computer that wakes up has lost its connections. That is not worth a word.
        let is_news = failed || !matches!(said, Err(No::Later(_)));
        failed = wait.is_some();
        if is_news && to.send(said).await.is_err() {
            return;
        }
        if let Some(wait) = wait {
            sleep(wait).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_waits_longer_each_time_and_as_long_as_telegram_says() {
        let mut patience = Patience::default();
        let mut after = |least| {
            let no = No::Later(Duration::from_secs(least));
            patience.after(&no).as_secs()
        };
        assert_eq!([after(0), after(0), after(100)], [3, 6, 100]);
        assert_eq!([after(0), after(0), after(0), after(0)], [24, 48, 60, 60]);
        assert_eq!(patience.after(&No::Taken), AGAIN_AT_MOST);
    }
}
