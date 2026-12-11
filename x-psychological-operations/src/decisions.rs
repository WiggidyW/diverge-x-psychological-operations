//! The daemon, as this tool asks of it: a structured decision put to
//! an agent, and the agents that may be asked.
//!
//! A structured decision is the daemon's own: a prompt and questions,
//! which an agent answers with numbers and never with words.
//!
//! The rules:
//!
//! 1. **A decision is sent watched.** The daemon then answers with the
//!    part of the agent's log that is the decision's: first its echo,
//!    which gives it an id, then whatever the log takes, up to the
//!    response of that id.
//! 2. **The answer is that response**: for each question, by the id
//!    this tool gave it, what the agent answered, as the log states
//!    it.
//! 3. **A decision that ends with no response has no answer**, and
//!    why is said: the agent's image answers none, or takes no
//!    pictures; the daemon does not let the tool reach the agent; or
//!    the agent's run ended and it answered nothing.
//! 4. **Nothing is timed.** The watch ends when the agent's run does.
//! 5. **The agents that may be asked are what the daemon lists** to
//!    this tool: those its `structured_decision_agents` reach, and no others.

use std::collections::HashMap;

use diverge_sdk::container_proxy::inside::Client;
use diverge_sdk::daemon::agent_log::Item;
use diverge_sdk::daemon::endpoints::agents::{list, message};
use diverge_sdk::daemon::endpoints::logs::server::response::Entry;
use diverge_sdk::daemon::reference;
use diverge_sdk::shared::containers::structured_decisions::Question;
use futures_util::StreamExt as _;
use rmcp::model::ContentBlock;
use serde::Serialize;
use serde_json::Value;

use crate::daemon::Daemon;

/// An agent that may be asked: rule 5.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StructuredDecisionAgent {
    /// Its name, where it has one: `{"name": …}` names it in a stage.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Its template, by id: with `index`, what names one with no name.
    pub template: String,
    /// Which of its template's it is.
    pub index: u64,
    /// Its tags.
    pub tags: Vec<String>,
}

impl StructuredDecisionAgent {
    /// Whether `agent` names this one.
    pub fn is(&self, agent: &reference::Agent) -> bool {
        match agent {
            reference::Agent::Name { name } => self.name.as_deref() == Some(name.as_str()),
            reference::Agent::TemplateIndex { template, index } => &self.template == template && self.index == *index,
        }
    }
}

/// What an agent answered a decision: by question id, the answer as
/// the daemon's log states it. Rule 2.
pub type Answers = HashMap<String, Value>;

/// What decisions are put through: the daemon, or in a test, a fake.
#[derive(Default)]
pub struct Decisions {
    /// The daemon, over the connection kept.
    daemon: Daemon,
    /// A fake, which a test plays the daemon's part through.
    #[cfg(test)]
    fake: Option<std::sync::Arc<fake::Fake>>,
}

impl Decisions {
    /// The agents that may be asked, as the daemon has them now: rule
    /// 5.
    pub async fn structured_decision_agents(&self, client: &Client) -> Result<Vec<StructuredDecisionAgent>, String> {
        #[cfg(test)]
        if let Some(fake) = &self.fake {
            return Ok(fake.structured_decision_agents.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone());
        }
        let request = list::client::request::Frame::default();
        let (mut stream, _cancel) = self
            .daemon
            .open(client, "the list of agents", |handle| {
                let request = request.clone();
                async move { list::client::execute::execute(&handle, &request).await }
            })
            .await?;
        let mut structured_decision_agents = Vec::new();
        loop {
            match stream.next().await {
                Some(Ok(list::server::response::Frame::Added(agent))) => structured_decision_agents.push(StructuredDecisionAgent { name: agent.name, template: agent.template, index: agent.index, tags: agent.tags }),
                Some(Ok(list::server::response::Frame::Listed)) => return Ok(structured_decision_agents),
                // No grant lets the tool list any agent: it reaches none.
                Some(Ok(list::server::response::Frame::Forbidden)) => return Ok(Vec::new()),
                Some(Ok(list::server::response::Frame::Error(error))) => return Err(format!("the daemon could not list the agents: {}", error.0)),
                Some(Ok(_)) => {}
                Some(Err(error)) => return Err(format!("the daemon did not finish listing the agents: {error}")),
                None => return Err("the daemon ended its list of agents before it was whole".to_string()),
            }
        }
    }

    /// Put a decision, `content` its prompt, to `agent`, and wait for
    /// its answer: rules 1 to 4.
    pub async fn decide(&self, client: &Client, agent: &reference::Agent, content: Vec<ContentBlock>, questions: Vec<Question>) -> Result<Answers, String> {
        #[cfg(test)]
        if let Some(fake) = &self.fake {
            return fake.decide(agent, content, questions);
        }
        use message::server::response::Frame;
        // Rule 1.
        let request = message::client::request::Frame { agent: agent.clone(), message: message::client::request::Message::StructuredDecisions { content, questions }, watch: Some(true), relay: None };
        let (mut stream, _cancel) = self
            .daemon
            .open(client, "the decision", |handle| {
                let request = request.clone();
                async move { message::client::execute::watch(&handle, &request).await }
            })
            .await?;
        let mut id = None;
        loop {
            match stream.next().await {
                Some(Ok(Frame::Item(Entry::Agent(logged)))) => match logged.item {
                    Item::UserStructuredDecisions(echo) if id.is_none() => id = Some(echo.id),
                    // Rule 2.
                    Item::StructuredDecisionsResponse(response) if Some(response.id) == id => {
                        return Ok(response.decisions.iter().map(|(question, answer)| (question.clone(), serde_json::to_value(answer).unwrap_or(Value::Null))).collect());
                    }
                    _ => {}
                },
                // Rule 3.
                Some(Ok(Frame::NoStructuredDecisions)) => return Err("that agent's image answers no structured decisions, so it cannot rank".to_string()),
                Some(Ok(Frame::UnsupportedModalities(lacking))) => return Err(format!("that agent's image does not take what the decision holds: {}. A stage with `images` needs an agent that takes pictures", serde_json::to_string(&lacking).unwrap_or_default())),
                Some(Ok(Frame::Forbidden)) => return Err("the daemon does not let this tool message that agent: it is not among the template's `structured_decision_agents`".to_string()),
                Some(Ok(Frame::NoChat)) => return Err("the daemon answered a decision as though it were a chat message".to_string()),
                Some(Ok(Frame::Dropped)) => return Err("the agent took the decision, and its run ended with nothing kept of it".to_string()),
                Some(Ok(Frame::Error(error))) => return Err(format!("the daemon could not put the decision to the agent: {}", error.0)),
                Some(Ok(_)) => {}
                Some(Err(error)) => return Err(format!("the connection to the daemon was lost while the agent decided: {error}")),
                None if id.is_some() => return Err("the agent's run ended, and it answered nothing".to_string()),
                None => return Err("the daemon ended the decision before the agent had it".to_string()),
            }
        }
    }
}

/// The daemon's part, played by a test.
#[cfg(test)]
pub mod fake {
    use std::sync::{Arc, Mutex, PoisonError};

    use super::*;

    /// A decision that was put: to whom, its prompt, and its
    /// questions.
    pub type Put = (reference::Agent, Vec<ContentBlock>, Vec<Question>);

    /// How a fake agent answers a decision's questions.
    pub type Decider = Arc<dyn Fn(&[Question]) -> Result<Answers, String> + Send + Sync>;

    /// A daemon with the agents the test gave it, each of which
    /// answers as the test says.
    #[derive(Default)]
    pub struct Fake {
        /// The agents that may be asked.
        pub structured_decision_agents: Mutex<Vec<StructuredDecisionAgent>>,
        /// Every decision put, in order.
        pub put: Mutex<Vec<Put>>,
        /// How decisions are answered. With none, they are refused.
        pub decider: Mutex<Option<Decider>>,
    }

    impl Fake {
        /// A decision: rules 2 and 3.
        pub fn decide(&self, agent: &reference::Agent, content: Vec<ContentBlock>, questions: Vec<Question>) -> Result<Answers, String> {
            let decider = self.decider.lock().unwrap_or_else(PoisonError::into_inner).clone();
            let answered = match decider {
                Some(decider) => decider(&questions),
                None => Err("that agent's image answers no structured decisions, so it cannot rank".to_string()),
            };
            self.put.lock().unwrap_or_else(PoisonError::into_inner).push((agent.clone(), content, questions));
            answered
        }

        /// How many decisions were put.
        pub fn count(&self) -> usize {
            self.put.lock().unwrap_or_else(PoisonError::into_inner).len()
        }
    }

    impl Decisions {
        /// What puts decisions through `fake`, and no daemon.
        pub fn of(fake: Arc<Fake>) -> Decisions {
            Decisions { daemon: Daemon::default(), fake: Some(fake) }
        }
    }
}
