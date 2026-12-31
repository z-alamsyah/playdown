//! The demo's remote access. Pairing, the list of devices and what is said
//! about them are the real ones (`remote::control`); made up are only the
//! addresses, as no port is open, the bot, and the phones: a few seconds after pairing
//! was opened one asks to be let in, and once let in it is online. The code after
//! that is used by a computer (`pretend_group.rs`).

use crate::api::Api;
use crate::group::Group;
use crate::pretend_group;
use crate::remote::control::{Asked, Control, Decision};
use crate::remote::devices::{now, Online};
use crate::remote::https::State;
use crate::remote::web::ANSWER_WITHIN;
use crate::telegram;
use std::collections::hash_map::Entry;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::broadcast::error::RecvError;
use tokio::task::{AbortHandle, JoinHandle, JoinSet};

/// In a range that Tailscale uses, and a name that nobody can have.
/// Where the demo says this computer is on Tailscale.
pub const IP: &str = "100.64.0.7";
const ADDR: &str = "100.64.0.7:7424";
const HTTPS: &str = "https://demo-mac.example.ts.net/";

const PHONES: [(&str, &str); 4] = [
    ("Pixel 8", "Android 14"),
    ("iPad Air", "iPadOS 17"),
    ("iPhone 15", "iOS 17"),
    ("Galaxy Tab", "Android 13"),
];

/// How long a person takes to scan the code.
const SCANS_AFTER: Duration = Duration::from_secs(5);
const HTTPS_AFTER: Duration = Duration::from_secs(1);
const BOT: &str = "made_up_bot";
const BOT_AFTER: Duration = Duration::from_secs(1);

pub fn pretend(api: Arc<Api>, group: Arc<Group>, server: String) -> JoinHandle<()> {
    tokio::spawn(async move {
        let control = api.control.clone();
        let mut news = api.listen();
        let mut access = api.access();
        let mut bot: Option<AbortHandle> = None;
        let mut tasks = JoinSet::new();
        let mut on = false;
        let mut https: Option<AbortHandle> = None;
        // The pairing window that a phone has seen already.
        let mut seen = 0;
        let mut online: HashMap<String, Online> = HashMap::new();
        loop {
            let want = api.settings.is_on("remoteAccess");
            let want_https = want && api.settings.is_on("remoteHttps");
            if want && !on {
                let ready = State::Ready {
                    url: format!("http://{ADDR}/"),
                };
                api.set_network(ready, vec![(ADDR.into(), "tailscale")]);
            }
            if want_https && https.is_none() {
                control.set_https(State::Starting);
                let control = control.clone();
                https = Some(tasks.spawn(async move {
                    tokio::time::sleep(HTTPS_AFTER).await;
                    control.set_https(State::Ready { url: HTTPS.into() });
                }));
            }
            if !want_https {
                if let Some(task) = https.take() {
                    task.abort();
                    control.set_https(State::Off);
                }
            }
            if !want && on {
                api.set_network(State::Off, Vec::new());
            }
            on = want;

            // Telegram is not asked either: every token is a good one.
            let set = |key| api.settings.get(key) != "";
            match (set("telegramToken") && set("telegramChat"), &bot) {
                (true, None) => {
                    api.set_telegram(telegram::State::Starting);
                    let api = api.clone();
                    bot = Some(tasks.spawn(async move {
                        tokio::time::sleep(BOT_AFTER).await;
                        let bot = BOT.into();
                        api.set_telegram(telegram::State::Ready { bot });
                    }));
                }
                (false, Some(task)) => {
                    task.abort();
                    bot = None;
                    api.set_telegram(telegram::State::Off);
                }
                _ => {}
            }

            let devices = if on {
                control.devices.snapshot()
            } else {
                Vec::new()
            };
            online.retain(|id, _| devices.iter().any(|d| d.id == *id));
            for device in devices {
                if let Entry::Vacant(place) = online.entry(device.id) {
                    if let Some(there) = control.devices.connect_via(place.key(), "tailscale") {
                        place.insert(there);
                    }
                }
            }
            if let Some(open) = control.pairing.status(now()) {
                if open.serial != seen {
                    seen = open.serial;
                    let (control, group, server) = (control.clone(), group.clone(), server.clone());
                    let for_server = pretend_group::is_next(&control, &group);
                    tasks.spawn(async move {
                        tokio::time::sleep(SCANS_AFTER).await;
                        if control.pairing.is_over(open.serial) {
                            return;
                        }
                        if for_server {
                            pretend_group::ask(control, group, server).await;
                        } else {
                            phone(control, open.app_code).await;
                        }
                    });
                }
            }
            while tasks.try_join_next().is_some() {}
            tokio::select! {
                _ = access.changed() => {}
                heard = news.recv() => {
                    if matches!(heard, Err(RecvError::Closed)) {
                        return;
                    }
                }
            }
        }
    })
}

/// A phone that has scanned the code asks, and waits for the answer.
async fn phone(control: Arc<Control>, code: String) {
    let known = control.devices.snapshot();
    let new = PHONES
        .iter()
        .find(|(name, _)| !known.iter().any(|d| d.name == *name));
    let (name, platform) = new.unwrap_or(&PHONES[0]);
    let nonce = format!("{:032x}", rand::random::<u128>());
    let Asked::Wait { pid, answer } = control.ask(&code, name, platform, &nonce, "tailscale")
    else {
        return; // pairing was closed meanwhile
    };
    let end = match tokio::time::timeout(ANSWER_WITHIN, answer).await {
        Ok(Ok(Decision::Approve(access))) => match control.admit(name, platform, access) {
            Ok(_) => "approved",
            Err(_) => "full",
        },
        Ok(Ok(Decision::Deny)) => "denied",
        Ok(_) => "cancelled",
        Err(_) => "timeout",
    };
    control.finish(pid, end);
}
