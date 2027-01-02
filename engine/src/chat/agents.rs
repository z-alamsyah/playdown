//! The group `agents`: which agents a chat can be with, and the conversations of
//! those that only they themselves can list (CONTRACT.md, K6.6).

use super::agent::{Agent, ALL};
use super::event::{Past, Said, Start};
use super::{run, Chats, Process};
use crate::meters::version;
use serde_json::{json, Value};
use std::path::Path;
use std::time::Duration;
use tokio::task::JoinSet;

/// For an agent to start and to say what it has.
const PATIENCE: Duration = Duration::from_secs(30);
/// The end of what it complained about that a person is shown.
const WHY: usize = 300;

impl Chats {
    /// `agents_list`
    pub async fn agents(&self) -> Value {
        let mut asked = JoinSet::new();
        for (at, agent) in ALL.into_iter().enumerate() {
            let program = self.env.program(agent.program).await;
            asked.spawn(async move {
                let mut said = agent.said();
                said["found"] = program.is_some().into();
                if let Some(program) = program {
                    if let Some(version) = version(&program).await {
                        said["version"] = version.into();
                    }
                }
                (at, said)
            });
        }
        let mut all = asked.join_all().await;
        all.sort_unstable_by_key(|(at, _)| *at);
        all.into_iter().map(|(_, said)| said).collect()
    }

    pub async fn has(&self, agent: &Agent) -> bool {
        self.env.program(agent.program).await.is_some()
    }

    /// `chat_past`: the agent runs for as long as it takes to say them. `page`: as
    /// it said itself where the next one begins. `Err`: why not, for the person.
    pub async fn past_of(
        &self,
        agent: &'static Agent,
        cwd: &Path,
        page: Option<String>,
    ) -> Result<Value, String> {
        let turn = self.asking.turn().await;
        let vars = self.env.vars().await;
        let how = Start {
            lists: Some(page.unwrap_or_default()),
            ..Start::default()
        };
        let mut process = run::start(agent, &how, cwd, vars.as_ref())?;
        let asked = tokio::time::timeout(PATIENCE, ask(agent, &how, cwd, &mut process));
        let said = turn.or_stopped(async { Ok(asked.await) }).await;
        // Whatever came of it, nothing of it stays.
        let (_, complaint) = process.end().await;
        let (past, next) = match said? {
            Ok(Some(said)) => said?,
            Ok(None) => return Err(stopped(agent, &complaint)),
            Err(_) => {
                let seconds = PATIENCE.as_secs();
                return Err(format!(
                    "{} did not answer in {seconds} seconds",
                    agent.name
                ));
            }
        };
        let item = |one: Past| {
            let title = self.names.get(&one.id).or(one.title);
            json!({ "id": one.id, "title": title, "at": one.at, "cwd": one.cwd })
        };
        let mut said = json!({ "items": past.into_iter().map(item).collect::<Vec<_>>() });
        if let Some(next) = next {
            said["next"] = next.into();
        }
        Ok(said)
    }
}

type Listed = Result<(Vec<Past>, Option<String>), String>;

/// `None`: it ended without an answer.
async fn ask(agent: &Agent, how: &Start, cwd: &Path, process: &mut Process) -> Option<Listed> {
    let mut speaks = (agent.speaks)(&cwd.display().to_string());
    let mut heard = speaks.begins(how);
    loop {
        heard.write.into_iter().for_each(|line| process.write(line));
        for said in heard.said {
            match said {
                Said::Past(all, next) => return Some(Ok((all, next))),
                Said::Fails(why) => return Some(Err(why)),
                _ => {}
            }
        }
        let line = String::from_utf8_lossy(process.next().await?).into_owned();
        heard = speaks.heard(&line).unwrap_or_default();
    }
}

fn stopped(agent: &Agent, complaint: &str) -> String {
    let lines = complaint.lines().map(str::trim);
    let last = lines.filter(|line| !line.is_empty()).next_back();
    match last {
        Some(why) => format!("{} stopped: {}", agent.name, super::text::clip(why, WHY)),
        None => format!("{} stopped without an answer", agent.name),
    }
}
