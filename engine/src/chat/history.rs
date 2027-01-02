//! `ui_history`: past conversations, for a client to choose one from.

use super::agent::claude::disk::Find;
use super::ops::within;
use crate::desk::off_the_loop;
use crate::remote::bridge::Hub;
use serde_json::{json, Value};
use std::path::Path;
use std::sync::Arc;

/// Without a number, and at most.
const ROWS: u64 = 60;
const MOST: u64 = 200;

/// The window that is meant, and its folder.
fn window(hub: &Hub, ws: &Value) -> (String, String) {
    let said = hub.last_workspaces.lock().unwrap().clone();
    let said: Value = said
        .and_then(|line| serde_json::from_str(&line).ok())
        .unwrap_or_default();
    let all = said["workspaces"].as_array();
    let there = |ws: &str| all?.iter().find(|w| w["ws"] == ws);
    let named = ws.as_str().and_then(there).or_else(|| there("main"));
    let one = named.or_else(|| all?.first());
    let text = |key: &str| one.and_then(|one| one[key].as_str()).map(str::to_string);
    (
        text("ws").unwrap_or_else(|| "main".into()),
        text("root").unwrap_or_default(),
    )
}

/// The whole answer. It names what was asked for, so that a client knows its own.
pub async fn answer(hub: &Arc<Hub>, req: &Value) -> String {
    let mut said = json!({ "ev": "ui_history", "sessions": [] });
    let q = &req["q"];
    if within(q, 64).is_some() || q.is_number() {
        said["q"] = q.clone();
    }
    let find = within(&req["find"], 200).map(str::trim);
    let find = find.filter(|find| !find.is_empty()).map(str::to_string);
    if let Some(find) = &find {
        said["find"] = json!(find);
    }
    let cwd = if req["cwd"].is_null() {
        let (ws, root) = window(hub, &req["ws"]);
        said["ws"] = ws.into();
        if root.is_empty() {
            hub.chats.person.display().to_string()
        } else {
            root
        }
    } else {
        let cwd = within(&req["cwd"], 4096).unwrap_or_default();
        if !Path::new(cwd).is_absolute() {
            said["cwd"] = cwd.into();
            said["error"] = "the folder must be a full path".into();
            return said.to_string();
        }
        cwd.into()
    };
    said["cwd"] = json!(cwd);
    let last = within(&req["bid"], 64).map(str::to_string);
    let find = Find {
        words: find,
        before: req["before"].as_u64().map(|before| (before, last)),
        most: req["limit"]
            .as_u64()
            .filter(|n| *n > 0)
            .unwrap_or(ROWS)
            .min(MOST) as usize,
    };
    let _turn = hub.chats.searches.acquire().await;
    let (chats, disk) = (hub.chats.clone(), hub.chats.disk().await);
    let page = off_the_loop(move || {
        let open = |session: &str| chats.with_session(session);
        let mut page = chats.list.page(&disk, &cwd, &find, &chats.names, &open);
        for row in page["sessions"].as_array_mut().into_iter().flatten() {
            let named = row["id"].as_str().and_then(|id| chats.names.get(id));
            let title = row["rid"].as_str().and_then(|id| chats.summary(id));
            if let (None, Some(title)) = (named, title) {
                row["t"] = title.into();
            }
        }
        page
    });
    match page.await {
        Ok(Value::Object(page)) => {
            for (key, value) in page {
                said[key] = value;
            }
        }
        Ok(_) => {}
        Err(why) => said["error"] = why.into(),
    }
    said.to_string()
}
