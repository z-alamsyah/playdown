//! Chats among what is open: how they are opened and forked, and how a terminal
//! becomes a chat and a chat a terminal, with the same conversation of Claude Code
//! (CONTRACT.md, K6.6, `chat`).

use super::*;
use crate::chat::{self, Agent, Chat, Choice, Fork, Inside, Opening};

const AGENT_BUSY: &str = "the agent is working";
const BUSY: &str = "Claude is working";
const NO_AGENT: &str = "no such agent";
const NO_CHAT: &str = "not a chat";
const NO_CLAUDE: &str = "no Claude session in this terminal";
const NO_MESSAGE: &str = "no such message";
const NO_FORKS: &str = "this agent cannot fork";
const NO_PROGRAM: &str = "agent not found";
const NO_TERMINAL: &str = "not with this agent";
const NOT_BEGUN: &str = "send a message first";
const STAYS: &str = "Claude Code does not end";

/// As an agent names the next page of its conversations.
const CURSOR: usize = 1024;
const TITLE: usize = 120;
const FORK_TITLE: usize = 60;

/// Where a new session goes among the tabs.
pub(super) enum Place<'a> {
    Last,
    After(&'a str),
    InsteadOf(&'a str),
}

/// The agent that a client names. It names none when it knows no other.
fn agent_of(args: &Value) -> Result<&'static Agent, String> {
    match text(args, "agent")? {
        None => Ok(Agent::first()),
        Some(id) => Agent::with_id(&id).ok_or_else(|| NO_AGENT.into()),
    }
}

/// A chat that is to begin with what another one has.
struct Forked {
    speaks: String,
    ws: String,
    cwd: String,
    title: String,
    /// `None`: nothing comes before it.
    fork: Option<Fork>,
}

fn fork_title(name: &str) -> String {
    let title = format!("Fork: {name}");
    title.chars().take(FORK_TITLE).collect()
}

fn id_of(id: String) -> Value {
    json!({ "id": id })
}

impl Desk {
    pub(super) async fn chat_rpc(
        self: &Arc<Self>,
        cmd: &str,
        args: &Value,
    ) -> Option<Result<Value, String>> {
        Some(match cmd {
            "agents_list" => Ok(self.hub.chats.agents().await),
            "chat_open" => self.chat_open(args).await.map(id_of),
            "chat_past" => self.chat_past(args).await,
            "claude_status" => Ok(self.meters.claude_status().await),
            "session_fork" => self.session_fork(args).await.map(id_of),
            "term_claude" => self.term_claude(args).await,
            "term_claude_take" => self.term_claude_take(args).await.map(id_of),
            "chat_as_terminal" => self.chat_as_terminal(args).await.map(id_of),
            "chat_unqueue" => self.chat_of(args).and_then(|chat| {
                let message = chat.unqueue();
                message.ok_or_else(|| "no message waits".into())
            }),
            "list_skills" => self.list_skills(args).await,
            _ => return None,
        })
    }

    fn kind_of(&self, id: &str) -> Option<Kind> {
        let open = self.open.lock().unwrap();
        let session = open.sessions.iter().find(|s| s.id == id);
        session.map(|session| session.kind)
    }

    pub(super) fn chat_of(&self, args: &Value) -> Result<Arc<Chat>, String> {
        let id = args["id"].as_str().ok_or(BAD)?;
        let no = match self.kind_of(id) {
            Some(Kind::Terminal) => NO_CHAT,
            _ => NO_SESSION,
        };
        self.hub.chats.get(id).ok_or_else(|| no.into())
    }

    // ---- opening ---------------------------------------------------------------

    /// Put one that runs into the list. `Err`: what it was to be beside or in is
    /// not there anymore, so it is closed again.
    fn put(&self, session: Session, place: &Place) -> Result<(), String> {
        let id = session.id.clone();
        let done = {
            let mut open = self.open.lock().unwrap();
            let at = |id: &str| open.sessions.iter().position(|s| s.id == id);
            let end = open.sessions.len();
            let at = match place {
                _ if open.root(&session.ws).is_none() => Err(NO_WORKSPACE),
                Place::Last => Ok(end),
                Place::After(id) => Ok(at(id).map_or(end, |at| at + 1)),
                Place::InsteadOf(id) => at(id).ok_or(NO_SESSION),
            };
            at.map(|at| match place {
                Place::InsteadOf(_) => open.sessions[at] = session,
                _ => open.sessions.insert(at, session),
            })
        };
        if done.is_err() {
            self.shut(&id);
        }
        self.changed.notify_one();
        done.map_err(String::from)
    }

    /// `kept.talk`: the conversation that it goes on with.
    pub(super) async fn start_chat(
        &self,
        mut kept: store::Session,
        how: Opening,
    ) -> Result<Session, String> {
        if let (None, Some(conversation)) = (&kept.custom, &kept.talk) {
            kept.custom = self.hub.chats.names.get(conversation);
        }
        let how = Opening {
            resume: kept.talk.clone(),
            ..how
        };
        let agent = Agent::with_id(&kept.speaks).ok_or(NO_AGENT)?;
        let (chats, cwd) = (&self.hub.chats, Path::new(&kept.cwd));
        chats.open(agent, &kept.id, cwd, how).await?;
        Ok(Session {
            label: label(&kept),
            kept,
            ended: false,
            told: json!({}),
        })
    }

    async fn open_chat(
        &self,
        kept: store::Session,
        how: Opening,
        place: Place<'_>,
    ) -> Result<String, String> {
        let id = kept.id.clone();
        let session = self.start_chat(kept, how).await?;
        self.put(session, &place)?;
        Ok(id)
    }

    async fn chat_open(&self, args: &Value) -> Result<String, String> {
        let some = |name: &str| text(args, name);
        let agent = agent_of(args)?;
        let known = |name: &str, none: &str, choice: fn(&str) -> Choice| {
            let value = some(name)?.filter(|value| value != none);
            match value.as_deref().is_none_or(|one| agent.takes(choice(one))) {
                true => Ok(value),
                false => Err(BAD.to_string()),
            }
        };
        let how = Opening {
            title: some("title")?.map(|title| title.chars().take(TITLE).collect()),
            model: known("model", "default", |one| Choice::Model(Some(one)))?,
            mode: known("mode", "", |one| Choice::Mode(one))?,
            effort: known("effort", "auto", |one| Choice::Effort(Some(one)))?,
            ..Opening::default()
        };
        let resume = some("resume")?;
        if resume.as_deref().is_some_and(|id| !(agent.is_session)(id)) {
            return Err(NO_SESSION.into());
        }
        // One at a time: the second to ask for a conversation gets the same chat.
        let _one = self.opening.lock().await;
        let there = resume
            .as_ref()
            .and_then(|id| self.hub.chats.with_session(id));
        if let Some(there) = there {
            return Ok(there);
        }
        let (ws, root) = self.workspace_or_first(some("ws")?)?;
        let cwd = self.folder_or(some("cwd")?, &root).await?;
        let mut cwd = cwd.display().to_string();
        // Of another one only the agent itself can say whether it has it.
        if let Some(id) = resume.as_ref().filter(|_| agent.has_files) {
            let found = self.hub.chats.folder_of(id, &cwd).await;
            cwd = found.ok_or(NO_SESSION)?;
        }
        if !agent.is_first() && !self.hub.chats.has(agent).await {
            return Err(NO_PROGRAM.into());
        }
        let kept = store::Session {
            speaks: agent.id.into(),
            ..new_session(Kind::Chat, &ws, cwd, resume)
        };
        self.open_chat(kept, how, Place::Last).await
    }

    async fn chat_past(&self, args: &Value) -> Result<Value, String> {
        let agent = agent_of(args)?;
        if agent.has_files {
            return Err(BAD.into());
        }
        let page = text(args, "cursor")?.filter(|page| page.len() <= CURSOR);
        let (_, root) = self.workspace_or_first(text(args, "ws")?)?;
        let cwd = self.folder_or(text(args, "cwd")?, &root).await?;
        if !self.hub.chats.has(agent).await {
            return Err(NO_PROGRAM.into());
        }
        self.hub.chats.past_of(agent, &cwd, page).await
    }

    /// `ui_open`: a phone asks for a chat, or for a past one in a terminal. It has
    /// no answer but the list, and what is in the chat.
    pub(super) async fn open_for_phone(&self, req: &Value) -> Result<(), String> {
        if !req["fork"].is_null() {
            let of = req["fork"]["id"].as_str().filter(|id| id.len() <= 64);
            let key = req["fork"]["k"].as_str().filter(|key| key.len() <= 40);
            let _one = self.opening.lock().await;
            let forked = match (of, key) {
                (Some(of), Some(_)) => self.fork_of(of, key),
                _ => Err("gone"),
            };
            return match (forked, of) {
                (Ok(forked), Some(of)) => {
                    let done = self.open_fork(forked, Place::After(of)).await;
                    done.map(drop)
                }
                (Err(why), Some(of)) => {
                    // It waits for a new session: none comes.
                    if let Some(no) = chat::not_opened(of, req, why) {
                        let _ = self.hub.events.send(no.to_string());
                    }
                    Ok(())
                }
                _ => Ok(()),
            };
        }
        let resume = req["resume"].as_str().filter(|id| chat::is_uuid(id));
        let title = req["title"].as_str().filter(|title| {
            let long = title.encode_utf16().count() > TITLE;
            resume.is_some() && !long
        });
        let title = title.map(str::to_string);
        let ws = req["ws"].as_str().filter(|ws| ws.len() <= 32);
        let _one = self.opening.lock().await;
        let in_terminal = req["terminal"] == true && resume.is_some();
        let there = resume.and_then(|id| self.hub.chats.with_session(id));
        if there.is_some() && !in_terminal {
            return Ok(());
        }
        let (ws, root) = self.workspace_for_device(ws)?;
        let mut cwd = self.start_in(&root).display().to_string();
        if let Some(id) = resume {
            // One that is not there opens too, and says so.
            let found = self.hub.chats.folder_of(id, &cwd).await;
            cwd = found.unwrap_or(cwd);
        }
        if let (Some(id), true) = (resume, in_terminal) {
            let kept = store::Session {
                custom: self.hub.chats.names.get(id).or(title),
                agent: true,
                ..new_session(Kind::Terminal, &ws, cwd, None)
            };
            let first = self.goes_on_with(Some(id));
            return self.open_shell(kept, Some(&first), Place::Last).map(drop);
        }
        let kept = new_session(Kind::Chat, &ws, cwd, resume.map(str::to_string));
        let how = Opening {
            title,
            ..Opening::default()
        };
        self.open_chat(kept, how, Place::Last).await.map(drop)
    }

    // ---- forks -----------------------------------------------------------------

    /// What a fork of an open chat begins with. `key`: of the message that it does
    /// not have anymore. `Err`: as a phone is told.
    fn fork_of(&self, id: &str, key: Option<&str>) -> Result<Forked, &'static str> {
        let chat = self.hub.chats.get(id).ok_or("gone")?;
        let fork = chat.fork(key)?;
        let open = self.open.lock().unwrap();
        let session = open.sessions.iter().find(|s| s.id == id).ok_or("gone")?;
        let title = chat.row().0.title;
        let name = session.custom.clone().or(title);
        Ok(Forked {
            speaks: session.speaks.clone(),
            ws: session.ws.clone(),
            cwd: session.cwd.clone(),
            title: fork_title(&name.unwrap_or_else(|| session.label.clone())),
            fork,
        })
    }

    async fn open_fork(&self, forked: Forked, place: Place<'_>) -> Result<String, String> {
        let kept = store::Session {
            speaks: forked.speaks,
            ..new_session(Kind::Chat, &forked.ws, forked.cwd, None)
        };
        let how = Opening {
            title: Some(forked.title),
            fork: forked.fork,
            ..Opening::default()
        };
        self.open_chat(kept, how, place).await
    }

    async fn session_fork(&self, args: &Value) -> Result<String, String> {
        let of = args["id"].as_str().ok_or(BAD)?;
        let key = text(args, "k")?;
        if self.kind_of(of) == Some(Kind::Terminal) {
            return Err(NO_CHAT.into());
        }
        let _one = self.opening.lock().await;
        let chats = &self.hub.chats;
        let open = chats.get(of).map(|chat| chat.id.clone());
        if let Some(id) = open.or_else(|| chats.with_session(of)) {
            let forked = self.fork_of(&id, key.as_deref()).map_err(|why| match why {
                "unsupported" => NO_FORKS,
                _ => NO_MESSAGE,
            })?;
            return self.open_fork(forked, Place::After(&id)).await;
        }
        let past = chats.past(of).await.ok_or(NO_SESSION)?;
        let name = chats.names.get(of).or(past.title.clone());
        let fork = past.fork(key.as_deref()).map_err(|_| NO_MESSAGE)?;
        let agent = Agent::first();
        let forked = Forked {
            speaks: agent.id.into(),
            ws: self.workspace_with(&past.cwd),
            title: fork_title(name.as_deref().unwrap_or(agent.label)),
            cwd: past.cwd,
            fork,
        };
        self.open_fork(forked, Place::Last).await
    }

    /// The workspace that a folder belongs to: the nearest one around it, or else
    /// the one that a phone would get.
    fn workspace_with(&self, cwd: &str) -> String {
        let mut open = self.open.lock().unwrap();
        let around = |w: &&Workspace| !w.root.is_empty() && Path::new(cwd).starts_with(&w.root);
        let nearest = open.workspaces.iter().filter(around);
        match nearest.max_by_key(|w| w.root.len()) {
            Some(nearest) => nearest.ws.clone(),
            None => open.usual(),
        }
    }

    // ---- a terminal and a chat ---------------------------------------------------

    /// The command that goes on with a conversation of Claude Code in a terminal.
    fn goes_on_with(&self, session: Option<&str>) -> String {
        let command = self.settings.get("agentCommand");
        let command = command.as_str().filter(|command| !command.is_empty());
        let command = command.unwrap_or("claude");
        match session {
            Some(session) => format!("{command} --resume {session}"),
            None => command.into(),
        }
    }

    /// The Claude Code that runs in a terminal, and whether it has something to do.
    async fn inside(&self, id: &str) -> Result<Option<(Inside, bool)>, String> {
        let kind = self.kind_of(id).ok_or(NO_SESSION)?;
        let terminal = self.hub.terminals.get(id);
        let Some(terminal) = terminal.filter(|_| kind == Kind::Terminal) else {
            return Ok(None);
        };
        if terminal.shown().ended.is_some() {
            return Ok(None);
        }
        let found = self.hub.chats.inside(terminal.leader).await;
        Ok(found.map(|inside| {
            let status = terminal.shown().status.name();
            let busy = inside.busy.unwrap_or(false) || matches!(status, "working" | "blocked");
            (inside, busy)
        }))
    }

    /// Name the conversation that is open in a terminal, as the terminal is called by
    /// now. `name`: as it was called when it was still open.
    pub(super) async fn name_inside(&self, id: &str, name: Option<String>) {
        let Ok(Some((inside, _))) = self.inside(id).await else {
            return;
        };
        let name = {
            let open = self.open.lock().unwrap();
            let session = open.sessions.iter().find(|s| s.id == id);
            session.map_or(name, |session| session.custom.clone())
        };
        let names = &self.hub.chats.names;
        names.set(&inside.session, name.as_deref(), now_ms());
        self.unsaved.notify_one();
    }

    async fn term_claude(&self, args: &Value) -> Result<Value, String> {
        let id = args["id"].as_str().ok_or(BAD)?;
        let found = self.inside(id).await?;
        Ok(found.map_or(Value::Null, |(inside, busy)| {
            json!({ "session_id": inside.session, "cwd": inside.cwd, "busy": busy })
        }))
    }

    async fn term_claude_take(&self, args: &Value) -> Result<String, String> {
        let id = args["id"].as_str().ok_or(BAD)?;
        let _one = self.opening.lock().await;
        let (inside, busy) = self.inside(id).await?.ok_or(NO_CLAUDE)?;
        if busy {
            return Err(BUSY.into());
        }
        let terminal = self.hub.terminals.get(id).ok_or(NO_SESSION)?;
        let title = terminal.shown().title;
        let title = title.and_then(|title| chat::bare_title(&title));
        // Its place stays, but nobody sees it until the chat has it.
        self.shut(id);
        let kept = {
            let open = self.open.lock().unwrap();
            let session = open.sessions.iter().find(|s| s.id == id);
            let session = session.ok_or(NO_SESSION)?;
            store::Session {
                custom: session.custom.clone(),
                ..new_session(
                    Kind::Chat,
                    &session.ws,
                    inside.cwd.display().to_string(),
                    Some(inside.session.clone()),
                )
            }
        };
        let how = Opening {
            title,
            ..Opening::default()
        };
        let there = self.hub.chats.with_session(&inside.session);
        let done = if !inside.has_ended().await {
            Err(STAYS.into())
        } else if let Some(there) = there {
            self.forget(id);
            Ok(there)
        } else {
            self.open_chat(kept, how, Place::InsteadOf(id)).await
        };
        if done.is_err() {
            self.forget(id);
        }
        done
    }

    async fn chat_as_terminal(&self, args: &Value) -> Result<String, String> {
        let _one = self.opening.lock().await;
        let chat = self.chat_of(args)?;
        let (agent, row) = (chat.agent(), chat.row().0);
        if matches!(row.status, "working" | "blocked") {
            return Err(if agent.is_first() { BUSY } else { AGENT_BUSY }.into());
        }
        // It would begin without what the person sees in it.
        if chat.fork_waits() {
            return Err(NOT_BEGUN.into());
        }
        let first = match row.session.as_deref() {
            session if agent.is_first() => self.goes_on_with(session),
            None => agent.program.into(),
            // It is a part of a command.
            Some(session) if (agent.is_session)(session) => {
                format!("{} {} {session}", agent.program, agent.goes_on)
            }
            Some(_) => return Err(NO_TERMINAL.into()),
        };
        self.shut(&chat.id);
        // Only one at a time may write to the conversation.
        chat.is_over().await;
        let kept = {
            let open = self.open.lock().unwrap();
            let session = open.sessions.iter().find(|s| s.id == chat.id);
            let session = session.ok_or(NO_SESSION)?;
            store::Session {
                custom: session.custom.clone(),
                agent: true,
                ..new_session(Kind::Terminal, &session.ws, session.cwd.clone(), None)
            }
        };
        let done = self.open_shell(kept, Some(&first), Place::InsteadOf(&chat.id));
        if done.is_err() {
            self.forget(&chat.id);
        }
        done
    }

    /// Open a terminal at a place.
    pub(super) fn open_shell(
        &self,
        kept: store::Session,
        first: Option<&str>,
        place: Place,
    ) -> Result<String, String> {
        let id = kept.id.clone();
        let cwd = PathBuf::from(&kept.cwd);
        let session = self.start_shell(kept, &cwd, first)?;
        self.put(session, &place)?;
        Ok(id)
    }

    /// Nothing of it runs anymore: its place goes too.
    fn forget(&self, id: &str) {
        self.open.lock().unwrap().remove(id);
        self.changed.notify_one();
    }

    async fn list_skills(&self, args: &Value) -> Result<Value, String> {
        let root = text(args, "root")?.map(PathBuf::from);
        if root.as_ref().is_some_and(|root| !root.is_absolute()) {
            return Err(BAD.into());
        }
        self.hub.chats.skills(root).await
    }

    // ---- what the list says of them ------------------------------------------------

    /// Tell what is new of the sessions besides their rows (`session_info`), and
    /// remember which conversation a chat has.
    pub(super) fn tell_of_chats(&self) {
        for session in &mut self.open.lock().unwrap().sessions {
            let Some(chat) = self.hub.chats.get(&session.id) else {
                continue;
            };
            let (row, _) = chat.row();
            if row.session.is_some() {
                session.kept.talk = row.session;
            }
            // It may have been named before it had a conversation.
            if let (Some(conversation), Some(name)) = (&session.talk, &session.custom) {
                let names = &self.hub.chats.names;
                names.set(conversation, Some(name), now_ms());
            }
            self.tell(session, row.info);
        }
    }

    /// The same of Claude Code in terminals, from its status line. It may have ended
    /// without a word.
    pub(super) fn tell_of_terminals(&self) {
        let info = |id: &String| {
            let line = self.history.has_claude(id).then(|| self.meters.line_of(id));
            let mut info = json!({});
            if let Some(line) = line.flatten() {
                if line["model"].is_string() {
                    info["model"] = line["model"].clone();
                }
                let (used, size) = (&line["context_used"], &line["context_size"]);
                if let Some(left) = chat::context_left(used.as_u64(), size.as_u64()) {
                    info["context_left"] = left;
                }
            }
            info
        };
        let ids: Vec<String> = {
            let open = self.open.lock().unwrap();
            let terminals = open.sessions.iter().filter(|s| s.kind == Kind::Terminal);
            terminals.map(|s| s.id.clone()).collect()
        };
        let infos: Vec<Value> = ids.iter().map(info).collect();
        let mut open = self.open.lock().unwrap();
        for (id, info) in ids.iter().zip(infos) {
            if let Some(session) = open.sessions.iter_mut().find(|s| s.id == *id) {
                self.tell(session, info);
            }
        }
    }

    fn tell(&self, session: &mut Session, info: Value) {
        if session.told == info {
            return;
        }
        let mut event = info.clone();
        event["ev"] = "session_info".into();
        event["id"] = json!(session.kept.id);
        session.told = info;
        self.hub.stand(event);
    }
}
