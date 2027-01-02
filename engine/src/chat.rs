//! Chats: conversations with an agent that the engine runs and shows to every client
//! in the form it knows. Which agents there are is in `agent.rs`.
//!
//! Each chat has a task of its own (`work`) that starts the agent, hears what it
//! says and tells it what the person wants. What it comes to is in [`Talk`], which
//! does nothing by itself. Clients are shown it in `view.rs`.

mod agent;
mod agents;
mod event;
mod files;
mod flow;
mod history;
mod model;
mod names;
mod ops;
#[cfg(test)]
mod replay;
mod rows;
mod run;
mod seen;
mod shape;
pub(crate) mod skills;
mod talk;
mod text;
mod tools;
mod view;

use crate::desk::off_the_loop;
use crate::env::Env;
use crate::outbox::{Held, ROOM};
use crate::term::now_ms;
use crate::tool::Job;
use agent::claude::disk::{self, Disk, List, Lost, Old};
use agent::claude::{in_terminal, CLAUDE};
pub use agent::Agent;
use files::Unpacked;
pub use files::Uploads;
use model::{Turn, Whole};
pub use names::{Named, Names};
use ops::{Page, Paged};
use run::Process;
use seen::Window;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use talk::{Do, Talk};
use text::Limits;
use tokio::sync::{watch, Notify, Semaphore};
use tokio::task::JoinSet;

pub use agent::claude::in_terminal::{bare_title, Inside};
pub use agent::claude::is_uuid;
pub use event::Choice;
pub use shape::{context_left, with_clock};
pub use talk::Fork;
pub use view::Views;

/// Another time than `talk::RESTS_AFTER`, for the tests. Only in development builds.
pub const REST_ENV: &str = "PLAYDOWN_ENGINE_REST_MS";
/// What is kept of the chats that nobody looks at and that do nothing: of all
/// together, and of one at most.
const RESTING: usize = 24 << 20;
const RESTING_MOST: usize = 2 << 20;

/// What the list of sessions says of a chat.
#[derive(Default, Clone, PartialEq)]
pub struct Row {
    pub status: &'static str,
    pub title: Option<String>,
    /// What it waits for (`pv`).
    pub ask: Option<Value>,
    /// The workflow that runs (`wf`), as of when.
    pub flow: Option<Value>,
    /// The ID that the agent has for it.
    pub session: Option<String>,
    /// `session_info`, without its ID.
    pub info: Value,
}

impl Row {
    fn of(talk: &Talk) -> Row {
        let chat = &talk.chat;
        let ask = talk.asks.first();
        Row {
            status: talk.shown.name(),
            title: talk.title.clone(),
            ask: ask.map(shape::ask_in_short),
            flow: shape::flow_in_short(chat),
            session: talk.session().map(str::to_string),
            info: shape::info(talk),
        }
    }
}

/// How far it is with a chat.
#[derive(Clone, Copy, PartialEq, PartialOrd)]
enum State {
    Open,
    /// Someone has closed it.
    Closing,
    /// And nothing of it runs anymore.
    Over,
}

struct Inner {
    talk: Talk,
    /// Goes up with everything that may look different.
    version: u64,
    /// What clients see of it, with short and with long texts.
    windows: [Window; 2],
    /// Who shows it, and whether with long texts.
    watch: Vec<(u64, bool, Arc<Notify>)>,
    row: Row,
    /// When its status became what it is.
    since: u64,
    /// The process that runs for it now.
    leader: Option<libc::pid_t>,
}

pub struct Chat {
    pub id: String,
    pub cwd: PathBuf,
    inner: Mutex<Inner>,
    /// There is something to do.
    work: Notify,
    state: watch::Sender<State>,
    /// Whose message is next: the files of one are written first.
    sending: Arc<tokio::sync::Mutex<()>>,
    /// Small pictures are being made for it.
    drawing: AtomicBool,
    /// The list of sessions.
    changed: Arc<Notify>,
}

impl Chat {
    fn new(id: String, cwd: PathBuf, talk: Talk, changed: Arc<Notify>) -> Chat {
        let now = now_ms();
        Chat {
            id,
            cwd,
            inner: Mutex::new(Inner {
                row: Row::of(&talk),
                talk,
                version: 0,
                windows: Default::default(),
                watch: Vec::new(),
                since: now,
                leader: None,
            }),
            work: Notify::new(),
            state: watch::Sender::new(State::Open),
            sending: Arc::default(),
            drawing: AtomicBool::new(false),
            changed,
        }
    }

    pub fn is_closed(&self) -> bool {
        *self.state.borrow() >= State::Closing
    }

    async fn until(&self, state: State) {
        let mut now = self.state.subscribe();
        let _ = now.wait_for(|now| *now >= state).await;
    }

    /// Everything that changes something goes through here.
    fn with<T>(&self, change: impl FnOnce(&mut Talk, u64) -> T) -> T {
        let now = now_ms();
        let mut inner = self.inner.lock().unwrap();
        let inner = &mut *inner;
        let done = change(&mut inner.talk, now);
        inner.talk.settle(now);
        inner.version += 1;
        let row = Row::of(&inner.talk);
        if row != inner.row {
            if row.status != inner.row.status {
                inner.since = now;
            }
            inner.row = row;
            self.changed.notify_one();
        }
        inner.watch.iter().for_each(|(.., news)| news.notify_one());
        self.work.notify_one();
        done
    }

    /// For what changes nothing.
    pub fn read<T>(&self, of: impl FnOnce(&Talk) -> T) -> T {
        of(&self.inner.lock().unwrap().talk)
    }

    /// What the list says of it, and since when it has its status.
    pub fn row(&self) -> (Row, u64) {
        let inner = self.inner.lock().unwrap();
        (inner.row.clone(), inner.since)
    }

    pub fn leader(&self) -> Option<libc::pid_t> {
        self.inner.lock().unwrap().leader
    }

    /// What Session Detail shows of its conversation, once it has one.
    pub fn about(&self) -> Option<Value> {
        self.read(shape::about)
    }

    pub fn agent(&self) -> &'static Agent {
        self.read(|talk| talk.chat.who)
    }

    /// What a fork of it begins with: what came before the message with this key,
    /// or all of it. `None`: nothing did.
    pub fn fork(&self, key: Option<&str>) -> Result<Option<Fork>, &'static str> {
        self.read(|talk| talk.fork_from(key))
    }

    /// It is a fork itself, and has not begun yet.
    pub fn fork_waits(&self) -> bool {
        self.read(|talk| talk.is_fork().is_some())
    }

    /// Take back the message that waits for the end of the turn.
    pub fn unqueue(&self) -> Option<Value> {
        self.with(|talk, _| talk.unqueue()).map(ops::taken_back)
    }

    fn watch(&self, conn: u64, long: bool, news: Arc<Notify>) {
        let mut inner = self.inner.lock().unwrap();
        inner.watch.retain(|(of, ..)| *of != conn);
        inner.watch.push((conn, long, news));
        let has_files = inner.talk.chat.who.has_files;
        drop(inner);
        if !has_files {
            self.with(Talk::is_seen);
        }
    }

    fn unwatch(&self, conn: u64) {
        let mut inner = self.inner.lock().unwrap();
        inner.watch.retain(|(of, ..)| *of != conn);
        for long in [false, true] {
            if !inner.watch.iter().any(|(_, of, _)| *of == long) {
                inner.windows[usize::from(long)].forget();
            }
        }
        if inner.watch.is_empty() {
            // It may be too large for one that nobody looks at.
            self.changed.notify_one();
        }
    }

    /// Nobody looks at it, and nothing runs.
    fn rests(inner: &Inner) -> bool {
        inner.watch.is_empty() && inner.leader.is_none() && !inner.talk.is_starting()
    }

    fn close(&self) {
        self.state.send_replace(State::Closing);
        let inner = self.inner.lock().unwrap();
        inner.watch.iter().for_each(|(.., news)| news.notify_one());
    }

    /// Resolves when nothing of it runs anymore.
    pub async fn is_over(&self) {
        self.until(State::Over).await;
    }
}

/// Pictures get small copies. There is no program for that on every Linux.
const DRAWS: bool = cfg!(target_os = "macos");
/// Of an agent in a workflow, for one answer.
const STEPS: usize = 400;

/// How a chat is to be opened.
#[derive(Default)]
pub struct Opening {
    pub title: Option<String>,
    /// Go on with this conversation of the agent.
    pub resume: Option<String>,
    /// Or begin with a part of one.
    pub fork: Option<Fork>,
    pub model: Option<String>,
    pub mode: Option<String>,
    pub effort: Option<String>,
}

/// A conversation that no chat has open.
pub struct Past {
    pub cwd: String,
    pub title: Option<String>,
    talk: Talk,
}

impl Past {
    /// As [`Chat::fork`].
    pub fn fork(&self, key: Option<&str>) -> Result<Option<Fork>, &'static str> {
        self.talk.fork_from(key)
    }
}

/// All chats.
pub struct Chats {
    all: Mutex<HashMap<String, Arc<Chat>>>,
    /// Those that are open, and those that are just ending.
    running: Mutex<JoinSet<()>>,
    /// There are no others, as there are in the demo.
    are_all: bool,
    changed: Arc<Notify>,
    person: PathBuf,
    env: Arc<Env>,
    /// What a person called its conversations.
    pub names: Names,
    pub uploads: Uploads,
    /// Pictures are copied one at a time.
    pictures: Job,
    /// Agents are asked for their conversations one at a time.
    asking: Job,
    list: Arc<List>,
    /// Searches read whole files.
    searches: Semaphore,
    /// One at a time has old turns in memory.
    reading: Semaphore,
}

impl Chats {
    /// `person`: their home folder. `uploads`: where files of messages go.
    pub fn new(person: PathBuf, uploads: PathBuf, env: Arc<Env>) -> Chats {
        Chats {
            are_all: true,
            all: Mutex::default(),
            running: Mutex::default(),
            changed: Arc::default(),
            person,
            env,
            names: Names::default(),
            uploads: Uploads::new(uploads),
            pictures: Job::default(),
            asking: Job::default(),
            list: Arc::default(),
            searches: Semaphore::new(2),
            reading: Semaphore::new(1),
        }
    }

    /// For a hub whose sessions are in another program.
    pub fn none() -> Chats {
        Chats {
            are_all: false,
            uploads: Uploads::none(),
            ..Chats::new(PathBuf::new(), PathBuf::new(), Arc::default())
        }
    }

    /// Resolves when the list of sessions has something new to say.
    pub async fn changed(&self) {
        self.changed.notified().await;
    }

    /// Of chats that rest only the end stays in memory. The rest of them is on disk,
    /// where a client that scrolls back has it from.
    pub fn make_room(&self) {
        let all = self.all();
        let resting = |chat: &&Arc<Chat>| Chat::rests(&chat.inner.lock().unwrap());
        let count = all.iter().filter(resting).count();
        let most = RESTING_MOST.min(RESTING / count.max(1));
        for chat in all {
            let mut inner = chat.inner.lock().unwrap();
            if Chat::rests(&inner) {
                inner.talk.chat.shrink(most);
            }
        }
    }

    pub fn is_empty(&self) -> bool {
        self.all.lock().unwrap().is_empty()
    }

    pub fn get(&self, id: &str) -> Option<Arc<Chat>> {
        self.all.lock().unwrap().get(id).cloned()
    }

    fn all(&self) -> Vec<Arc<Chat>> {
        self.all.lock().unwrap().values().cloned().collect()
    }

    /// The chat that has this conversation open.
    pub fn with_session(&self, session: &str) -> Option<String> {
        let all = self.all();
        let mut all = all.iter();
        let is = |chat: &&Arc<Chat>| chat.read(|talk| talk.session() == Some(session));
        all.find(is).map(|chat| chat.id.clone())
    }

    /// The title that an open chat got from its agent: its file may have it later.
    pub fn summary(&self, id: &str) -> Option<String> {
        let all = self.all();
        let chat = all.iter().find(|chat| chat.id == id)?;
        chat.read(|talk| talk.summary().map(str::to_string))
    }

    /// Where Claude Code keeps its conversations.
    pub async fn disk(&self) -> Disk {
        Disk::new(&self.env.claude(&self.person).await)
    }

    /// `id`: what clients call it. It shows what is on disk of its conversation
    /// already when this resolves; the agent starts with the first message. One that
    /// has no files starts when someone looks at the chat.
    pub async fn open(
        self: &Arc<Self>,
        agent: &'static Agent,
        id: &str,
        cwd: &Path,
        how: Opening,
    ) -> Result<(), String> {
        let name = cwd.display().to_string();
        let mut talk = Talk::new(agent, &name, now_ms());
        if let Some(time) = crate::life::of_a_test(REST_ENV) {
            talk.rests_after = time.as_millis() as u64;
        }
        talk.title = how.title;
        talk.want_model = how.model;
        if let Some(level) = how.effort {
            talk.with_effort(level);
        }
        if let Some(mode) = &how.mode {
            talk.set_mode(mode, now_ms());
        }
        let from = match (&how.fork, how.resume) {
            (Some(fork), _) => Some(fork.of.clone()),
            (None, Some(session)) => {
                talk.resume(session.clone());
                Some(session)
            }
            (None, None) => None,
        };
        if let Some(fork) = how.fork {
            talk.fork(fork);
        }
        if let Some(session) = from.filter(|_| agent.has_files) {
            let (disk, list) = (self.disk().await, self.list.clone());
            talk = off_the_loop(move || {
                let file = disk.file(&name, &session);
                if let Some(file) = file.filter(|file| disk::load(&mut talk, file)) {
                    talk.title = talk.title.take().or_else(|| list.title(&file));
                } else {
                    talk.error = Some("This conversation was not found on disk.".into());
                }
                talk
            })
            .await?;
        }
        let chat = Chat::new(id.into(), cwd.into(), talk, self.changed.clone());
        let chat = Arc::new(chat);
        self.all.lock().unwrap().insert(id.into(), chat.clone());
        let mut running = self.running.lock().unwrap();
        while running.try_join_next().is_some() {}
        running.spawn(self.clone().work(chat));
        self.changed.notify_one();
        Ok(())
    }

    /// Where Claude Code runs for a conversation: in `cwd` if it has it for that
    /// folder, or in its own. `None`: it is not on this computer.
    pub async fn folder_of(&self, session: &str, cwd: &str) -> Option<String> {
        let disk = self.disk().await;
        let (session, cwd) = (session.to_string(), cwd.to_string());
        let find = move || match disk.file(&cwd, &session) {
            Some(_) => Some(cwd),
            None => Some(disk.find(&session)?.cwd),
        };
        off_the_loop(find).await.ok()?
    }

    /// Read a conversation, for a fork of it.
    pub async fn past(&self, session: &str) -> Option<Past> {
        let (disk, list) = (self.disk().await, self.list.clone());
        let session = session.to_string();
        let read = move || {
            let found = disk.find(&session)?;
            let mut talk = Talk::new(&CLAUDE, &found.cwd, now_ms());
            talk.resume(session);
            disk::load(&mut talk, &found.file).then(|| Past {
                title: list.title(&found.file),
                cwd: found.cwd,
                talk,
            })
        };
        off_the_loop(read).await.ok()?
    }

    /// The Claude Code that a person has started in the terminal with this shell.
    pub async fn inside(&self, shell: libc::pid_t) -> Option<Inside> {
        let claude = self.env.claude(&self.person).await;
        off_the_loop(move || in_terminal::find(&claude, shell))
            .await
            .ok()?
    }

    /// `list_skills`
    pub async fn skills(&self, root: Option<PathBuf>) -> Result<Value, String> {
        let claude = self.env.claude(&self.person).await;
        let person = self.person.clone();
        off_the_loop(move || skills::list(root.as_deref(), &claude, &person)).await
    }

    /// Close one, and end what runs for it.
    pub fn close(&self, id: &str) -> Option<Arc<Chat>> {
        let chat = self.all.lock().unwrap().remove(id)?;
        chat.close();
        Some(chat)
    }

    /// Close all of them, and wait until everything has ended.
    pub async fn end(&self) {
        for (_, chat) in self.all.lock().unwrap().drain() {
            chat.close();
        }
        let mut running = std::mem::take(&mut *self.running.lock().unwrap());
        // A shell that is asked for its environment, or a picture.
        let chats = async { while running.join_next().await.is_some() {} };
        tokio::join!(
            self.env.end(),
            self.pictures.close(),
            self.asking.close(),
            chats
        );
    }

    /// The task of one chat.
    async fn work(self: Arc<Self>, chat: Arc<Chat>) {
        let mut agent: Option<Process> = None;
        while !chat.is_closed() {
            let todo = std::mem::take(&mut chat.inner.lock().unwrap().talk.todo);
            for one in todo {
                self.act(&chat, &mut agent, one).await;
            }
            let next = chat.read(Talk::next);
            let due = async {
                match next {
                    Some(at) => {
                        let wait = at.saturating_sub(now_ms());
                        tokio::time::sleep(Duration::from_millis(wait)).await;
                    }
                    None => std::future::pending().await,
                }
            };
            let line = async {
                match &mut agent {
                    Some(agent) => agent.next().await,
                    None => std::future::pending().await,
                }
            };
            tokio::select! {
                biased;
                _ = chat.work.notified() => {}
                _ = chat.until(State::Closing) => {}
                line = line => match line {
                    Some(line) => {
                        let line = String::from_utf8_lossy(line);
                        chat.with(|talk, now| talk.line(&line, now));
                    }
                    None => {
                        if let Some(agent) = agent.take() {
                            let (code, why) = agent.end().await;
                            chat.inner.lock().unwrap().leader = None;
                            chat.with(|talk, now| talk.ended(code, &why, now));
                        }
                    }
                },
                _ = due => chat.with(|talk, now| talk.tick(now)),
            }
        }
        if let Some(agent) = agent {
            agent.end().await;
        }
        let strange = chat.read(|talk| talk.strange);
        if strange > 0 {
            let name = chat.read(|talk| talk.chat.who.name);
            let line = format!("[chat] {strange} lines were none of {name}");
            crate::log::line(&line);
        }
        chat.state.send_replace(State::Over);
    }

    async fn act(&self, chat: &Chat, agent: &mut Option<Process>, what: Do) {
        match what {
            Do::Start(start) => {
                if let Some(before) = agent.take() {
                    before.end().await;
                }
                let vars = tokio::select! {
                    vars = self.env.vars() => vars,
                    _ = chat.until(State::Closing) => return,
                };
                let who = chat.read(|talk| talk.chat.who);
                match run::start(who, &start, &chat.cwd, vars.as_ref()) {
                    Ok(new) => {
                        chat.inner.lock().unwrap().leader = Some(new.leader);
                        *agent = Some(new);
                        chat.with(|talk, now| talk.started(now));
                    }
                    Err(why) => chat.with(|talk, now| talk.did_not_start(&why, now)),
                }
            }
            Do::Write(line) => {
                if let Some(agent) = agent {
                    agent.write(line);
                }
            }
            Do::Rest => self.rest(chat, agent).await,
            Do::MayRest => {
                let more = agent.as_ref().is_some_and(Process::has_more);
                if chat.with(|talk, now| talk.may_end(!more, now)) {
                    self.rest(chat, agent).await;
                }
            }
            Do::Knows => agent.iter_mut().for_each(Process::knows_own),
            Do::End => {
                let how = match agent.take() {
                    Some(agent) => agent.end().await,
                    None => (None, String::new()),
                };
                chat.inner.lock().unwrap().leader = None;
                chat.with(|talk, now| talk.ended(how.0, &how.1, now));
            }
            // Nobody asks for these anymore when it is closed.
            other => tokio::select! {
                _ = self.read(chat, other) => {}
                _ = chat.until(State::Closing) => {}
            },
        }
    }

    async fn rest(&self, chat: &Chat, agent: &mut Option<Process>) {
        if let Some(idle) = agent.take() {
            idle.end().await;
        }
        chat.inner.lock().unwrap().leader = None;
        self.changed.notify_one();
    }

    async fn read(&self, chat: &Chat, what: Do) {
        match what {
            Do::ReadTitle => {
                let list = self.list.clone();
                let title = match self.file_of(chat).await {
                    Some(file) => off_the_loop(move || list.title(&file)).await,
                    None => Ok(None),
                };
                let title = title.unwrap_or_default();
                chat.with(|talk, now| talk.has_title(title, now));
            }
            Do::ReadFlow { call, run, agents } => {
                let Some(file) = self.file_of(chat).await else {
                    return;
                };
                let read = off_the_loop(move || disk::run(&file, &run, &agents)).await;
                if let Ok(Some(read)) = read {
                    chat.with(|talk, _| talk.has_flow(&call, &read));
                }
            }
            _ => {}
        }
    }

    /// The files that an agent has of a chat: its own, and that of the
    /// conversation it began as a fork of.
    async fn files_of(&self, chat: &Chat) -> Vec<PathBuf> {
        if !chat.read(|talk| talk.chat.who.has_files) {
            return Vec::new();
        }
        let (own, origin) = chat.read(|talk| {
            let own = talk.session().map(str::to_string);
            (own, talk.origin.clone())
        });
        let (disk, cwd) = (self.disk().await, chat.cwd.display().to_string());
        let files = off_the_loop(move || {
            let ids = own.into_iter().chain(origin);
            ids.filter_map(|id| disk.file(&cwd, &id)).collect()
        });
        files.await.unwrap_or_default()
    }

    async fn file_of(&self, chat: &Chat) -> Option<PathBuf> {
        self.files_of(chat).await.into_iter().next()
    }

    /// Have small copies made of the newest pictures that have none.
    fn draw(self: &Arc<Self>, chat: &Arc<Chat>) {
        if !DRAWS || chat.drawing.swap(true, Ordering::Relaxed) {
            return;
        }
        let (chats, chat) = (self.clone(), chat.clone());
        tokio::spawn(async move {
            chats.draw_all(&chat, 0, u64::MAX).await;
            chat.drawing.store(false, Ordering::Relaxed);
        });
    }

    /// Those of the turns from `from` to before `until`.
    async fn draw_all(&self, chat: &Chat, from: u64, until: u64) {
        while DRAWS && !chat.is_closed() {
            let next = chat.read(|talk| talk.chat.bare_picture(from, until));
            let Some((ix, nth, whole)) = next else {
                break;
            };
            let small = self.small(chat, &whole).await;
            chat.with(|talk, _| talk.chat.has_small(ix, nth, small));
        }
    }

    async fn small(&self, chat: &Chat, whole: &Whole) -> String {
        let turn = self.pictures.turn().await;
        match whole {
            Whole::File(path) => self.uploads.small(&turn, path).await,
            Whole::OnDisk(line, nth) => match self.unpacked(chat, line, *nth).await {
                Some((_, file)) => self.uploads.small(&turn, &file).await,
                None => String::new(),
            },
        }
    }

    /// Turns that are not kept anymore, as they are on disk.
    async fn old(&self, chat: &Chat, from: u64, until: u64) -> Option<Old> {
        let lost = chat.read(|talk| Lost::of(&talk.chat, from, until))?;
        let files = self.files_of(chat).await;
        let read = off_the_loop(move || {
            let mut lost = lost;
            for file in files {
                match lost.read(&file) {
                    Ok(old) => return old,
                    Err(still) => lost = still,
                }
            }
            lost.without()
        });
        read.await.ok()
    }

    /// `ui_pic`: the kind of a picture, and the picture in base64.
    async fn picture(&self, chat: &Chat, key: &str, nth: usize) -> Option<(String, String)> {
        let of = |turn: &Turn| {
            let picture = turn.person.as_ref()?.pictures.get(nth)?;
            Some((picture.mime.clone(), picture.whole.clone()))
        };
        let ix = chat.read(|talk| talk.chat.with_key(key))?;
        let known = chat.read(|talk| talk.chat.turn(ix).map(of));
        let (mime, whole) = match known {
            Some(known) => known?,
            None => {
                let _one = self.reading.acquire().await;
                of(self.old(chat, ix, ix + 1).await?.turn(ix)?)?
            }
        };
        let turn = self.pictures.turn().await;
        match whole {
            Whole::File(path) => self.uploads.large(&turn, &path, &mime).await,
            Whole::OnDisk(line, nth) => {
                let (mime, file) = self.unpacked(chat, &line, nth).await?;
                self.uploads.large(&turn, &file, &mime).await
            }
        }
    }

    /// `ui_steps`: how many steps an agent of a workflow did, and the last of them.
    async fn steps(&self, chat: &Chat, tool: &str, agent: &str) -> Option<(usize, Vec<String>)> {
        let run = chat.read(|talk| {
            let flow = talk.chat.call(Some(tool))?.flow.as_deref()?;
            let mut agents = flow.agents.iter();
            agents.find(|one| one.id.as_deref() == Some(agent))?;
            flow.run.clone()
        })?;
        let (file, agent) = (self.file_of(chat).await?, agent.to_string());
        let read = off_the_loop(move || disk::steps(&file, &run, &agent)).await;
        let (count, steps) = read.ok()??;
        let last = &steps[steps.len().saturating_sub(STEPS)..];
        Some((
            count,
            last.iter().map(|step| text::clip(step, 200)).collect(),
        ))
    }

    /// `ui_page`: turns that a client scrolled back to.
    async fn page(
        &self,
        chat: &Chat,
        page: &Page,
        parts: bool,
        limits: &Limits,
    ) -> (Paged, Option<Held>) {
        let most = if parts {
            ops::PART_BYTES
        } else {
            ops::PAGE_BYTES
        };
        let room = ROOM.wait(most as u64).await;
        let is_old = |talk: &Talk| page.from < talk.chat.gone.len() as u64;
        // All that is read of them is in memory until the page is made.
        let one = match chat.read(is_old) {
            true => self.reading.acquire().await.ok(),
            false => None,
        };
        let mut old = match &one {
            Some(_) => self.old(chat, page.from, page.until).await,
            None => None,
        };
        // A page is sent once: its small pictures have to be there.
        for turn in old.iter_mut().flat_map(Old::turns).filter(|_| DRAWS) {
            for picture in turn.person.iter_mut().flat_map(|p| &mut p.pictures) {
                picture.small = Some(self.small(chat, &picture.whole).await);
            }
        }
        self.draw_all(chat, page.from, page.until).await;
        let now = now_ms();
        let paged = chat.read(|talk| {
            let from = |model| seen::From { model, limits, now };
            page.said(&chat.id, talk.chat.len(), parts, |ix| {
                let old = || {
                    old.as_ref()
                        .and_then(|old| Some((from(&old.model), old.turn(ix)?)))
                };
                let kept = talk.chat.turn(ix).map(|turn| (from(&talk.chat), turn));
                kept.or_else(old)
            })
        });
        (paged, room)
    }

    /// One that Claude Code has in its own files.
    async fn unpacked(&self, chat: &Chat, line: &str, nth: usize) -> Option<(String, Unpacked)> {
        let files = self.files_of(chat).await;
        let (line, uploads) = (line.to_string(), self.uploads.clone());
        let read = off_the_loop(move || {
            let mut found = files.iter().map(|file| disk::picture(file, &line, nth));
            let (mime, data) = found.find_map(|found| found)?;
            Some((mime, uploads.unpack(&data)?))
        });
        read.await.ok().flatten()
    }
}

/// What a client is told that its message was not sent for.
fn gone(id: &str, req: &Value) -> Option<Value> {
    ops::not_sent(id, ops::cid_of(&req["cid"]).ok().flatten(), "gone")
}

/// The same for a chat that was to be opened (`ui_open`), as a fork of `id`.
pub fn not_opened(id: &str, req: &Value, why: &str) -> Option<Value> {
    ops::not_sent(id, ops::cid_of(&req["cid"]).ok().flatten(), why)
}

/// To every client: one that answers from its list of sessions does not show the
/// chat, and another one may have answered first.
fn stale(id: &str, ask: &str) -> Value {
    json!({ "ev": "ui_answer", "id": id, "req": ask, "ok": false, "why": "stale" })
}
