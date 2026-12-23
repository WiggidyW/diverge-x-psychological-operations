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
//!    this tool: those its `structured_decision_agents` reach, and no
//!    others of this daemon.
//! 6. **And what each other daemon lists to it**, of the daemons its
//!    `structured_decision_daemons` reach: this daemon's records of
//!    them are listed, and through each, by `relay`, that daemon's
//!    agents. What that daemon lets the record's account list is what
//!    may be asked there. A daemon that cannot be reached lists none,
//!    and is said.
//! 7. **An agent is named by its template and its index**, and where
//!    it is on another daemon, by the route to that daemon as well.
//!    Never by its name: a name may be given to another agent, and
//!    the template and the index never are.

use std::collections::HashMap;

use diverge_sdk::container_proxy::inside::Client;
use diverge_sdk::daemon::agent_log::Item;
use diverge_sdk::daemon::endpoints::agents::{list, message};
use diverge_sdk::daemon::endpoints::daemons;
use diverge_sdk::daemon::endpoints::logs::server::response::Entry;
use diverge_sdk::daemon::reference;
use diverge_sdk::shared::containers::structured_decisions::Question;
use diverge_sdk::shared::relay::Relay;
use futures_util::StreamExt as _;
use rmcp::model::ContentBlock;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::daemon::Daemon;

/// The agent a stage asks: rule 7.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Whom {
    /// Its template, by id.
    pub template: String,
    /// Which of its template's it is.
    pub index: u64,
    /// The route to the daemon it is on, where that is another: as
    /// `list_structured_decision_agents` answers it. Absent, it is an
    /// agent of this daemon.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub relay: Option<Relay>,
}

impl Whom {
    /// The route to its daemon, where it is on another.
    pub fn route(&self) -> Option<Relay> {
        self.relay.clone().filter(|relay| !relay.0.is_empty())
    }
}

/// A route, as text: the ids of the daemons along it.
pub fn routed(relay: Option<&Relay>) -> String {
    relay.map(|relay| relay.0.iter().map(ToString::to_string).collect::<Vec<_>>().join("/")).unwrap_or_default()
}

/// An agent that may be asked: rules 5 and 6.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StructuredDecisionAgent {
    /// Its template, by id: with `index`, what names it in a stage.
    pub template: String,
    /// Which of its template's it is.
    pub index: u64,
    /// The route to the daemon it is on, where that is another: it
    /// goes with the template and the index, in a stage.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub relay: Option<Relay>,
    /// Its name, where it has one. For reading: a stage names no
    /// agent by it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Its tags.
    pub tags: Vec<String>,
}

impl StructuredDecisionAgent {
    /// Whether `agent` names this one: rule 7.
    pub fn is(&self, agent: &Whom) -> bool {
        self.template == agent.template && self.index == agent.index && routed(self.relay.as_ref()) == routed(agent.route().as_ref())
    }
}

/// The agents that may be asked, and the daemons that could not be
/// asked for theirs.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Reached {
    /// The agents.
    pub agents: Vec<StructuredDecisionAgent>,
    /// Each daemon that listed none because it could not be reached,
    /// with why.
    pub unreached: Vec<String>,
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
    /// The agents one daemon lists to this tool: this one, or with
    /// `relay`, another.
    async fn listed(&self, client: &Client, relay: Option<Relay>) -> Result<Vec<StructuredDecisionAgent>, String> {
        let request = list::client::request::Frame { relay: relay.clone(), ..Default::default() };
        let (mut stream, _cancel) = self
            .daemon
            .open(client, "the list of agents", |handle| {
                let request = request.clone();
                async move { list::client::execute::execute(&handle, &request).await }
            })
            .await?;
        let mut agents = Vec::new();
        loop {
            match stream.next().await {
                // An agent deleted, still held elsewhere, is none to ask.
                Some(Ok(list::server::response::Frame::Added(list::server::response::Item::Deleted(_)))) => {}
                Some(Ok(list::server::response::Frame::Added(list::server::response::Item::Agent(agent)))) => agents.push(StructuredDecisionAgent { template: agent.template, index: agent.index, relay: relay.clone(), name: agent.name, tags: agent.tags }),
                Some(Ok(list::server::response::Frame::Listed)) => return Ok(agents),
                // No grant lets the tool list any agent of this daemon: it reaches none.
                Some(Ok(list::server::response::Frame::Forbidden)) if relay.is_none() => return Ok(Vec::new()),
                Some(Ok(list::server::response::Frame::Forbidden)) => return Err("it was refused: this daemon would not relay to it, or it lets this daemon's account list no agent".to_string()),
                Some(Ok(list::server::response::Frame::Error(error))) => return Err(format!("the daemon could not list the agents: {}", error.0)),
                Some(Ok(_)) => {}
                Some(Err(error)) => return Err(format!("the daemon did not finish listing the agents: {error}")),
                None => return Err("the daemon ended its list of agents before it was whole".to_string()),
            }
        }
    }

    /// This daemon's records of the other daemons the tool may relay
    /// to, by id: rule 6.
    async fn daemons(&self, client: &Client) -> Result<Vec<daemons::DaemonId>, String> {
        let request = daemons::list::client::request::Frame::default();
        let (mut stream, _cancel) = self
            .daemon
            .open(client, "the list of daemons", |handle| {
                let request = request.clone();
                async move { daemons::list::client::execute::execute(&handle, &request).await }
            })
            .await?;
        let mut ids = Vec::new();
        loop {
            match stream.next().await {
                Some(Ok(daemons::list::server::response::Frame::Added(daemon))) => ids.push(daemon.id),
                Some(Ok(daemons::list::server::response::Frame::Listed)) => return Ok(ids),
                // No grant lets the tool list any daemon: it reaches none.
                Some(Ok(daemons::list::server::response::Frame::Forbidden)) => return Ok(Vec::new()),
                Some(Ok(daemons::list::server::response::Frame::Error(error))) => return Err(format!("the daemon could not list the other daemons: {}", error.0)),
                Some(Ok(_)) => {}
                Some(Err(error)) => return Err(format!("the daemon did not finish listing the other daemons: {error}")),
                None => return Err("the daemon ended its list of other daemons before it was whole".to_string()),
            }
        }
    }

    /// The agents that may be asked, as the daemons have them now:
    /// rules 5 and 6. `others` is whether the template names other
    /// daemons.
    pub async fn structured_decision_agents(&self, client: &Client, others: bool) -> Result<Reached, String> {
        #[cfg(test)]
        if let Some(fake) = &self.fake {
            return Ok(Reached { agents: fake.structured_decision_agents.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone(), unreached: Vec::new() });
        }
        let mut reached = Reached { agents: self.listed(client, None).await?, unreached: Vec::new() };
        if others {
            for id in self.daemons(client).await? {
                match self.listed(client, Some(Relay(vec![id]))).await {
                    Ok(agents) => reached.agents.extend(agents),
                    Err(why) => reached.unreached.push(format!("the daemon {id}: {why}")),
                }
            }
        }
        Ok(reached)
    }

    /// Put a decision, `content` its prompt, to `agent`, and wait for
    /// its answer: rules 1 to 4.
    pub async fn decide(&self, client: &Client, agent: &Whom, content: Vec<ContentBlock>, questions: Vec<Question>) -> Result<Answers, String> {
        #[cfg(test)]
        if let Some(fake) = &self.fake {
            return fake.decide(agent, content, questions);
        }
        use message::server::response::Frame;
        // Rule 1.
        let request = message::client::request::Frame { agent: diverge_sdk::daemon::endpoints::agents::message::client::request::Recipient::Here(reference::Agent::TemplateIndex { template: agent.template.clone(), index: agent.index }), message: message::client::request::Message::StructuredDecisions { content, questions }, watch: Some(true), relay: agent.route(), account: None };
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
                Some(Ok(Frame::Forbidden)) => return Err("the daemon does not let this tool message that agent: it is not among the template's `structured_decision_agents`, nor on a daemon among its `structured_decision_daemons` that lets it".to_string()),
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
    pub type Put = (Whom, Vec<ContentBlock>, Vec<Question>);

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
        pub fn decide(&self, agent: &Whom, content: Vec<ContentBlock>, questions: Vec<Question>) -> Result<Answers, String> {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_agent_is_named_by_its_template_its_index_and_its_route() {
        let whom = |value: serde_json::Value| serde_json::from_value::<Whom>(value);
        let here = StructuredDecisionAgent { template: "aa11".to_string(), index: 0, relay: None, name: Some("judge".to_string()), tags: Vec::new() };
        let route: Relay = serde_json::from_value(serde_json::json!(["3xK9"])).expect("a route");
        let there = StructuredDecisionAgent { relay: Some(route), ..here.clone() };
        // Rule 7.
        let local = whom(serde_json::json!({ "template": "aa11", "index": 0 })).expect("named");
        let remote = whom(serde_json::json!({ "template": "aa11", "index": 0, "relay": ["3xK9"] })).expect("named");
        assert!(here.is(&local) && !here.is(&remote) && there.is(&remote) && !there.is(&local));
        assert!(!here.is(&whom(serde_json::json!({ "template": "aa11", "index": 1 })).expect("named")));
        // A route of nothing is no route.
        assert!(here.is(&whom(serde_json::json!({ "template": "aa11", "index": 0, "relay": [] })).expect("named")));
        // Never by its name.
        assert!(whom(serde_json::json!({ "name": "judge" })).is_err());
        assert!(whom(serde_json::json!({ "template": "aa11", "index": 0, "name": "judge" })).is_err());
        // As it is listed: the name is beside, for reading.
        assert_eq!(serde_json::to_value(&there).expect("JSON"), serde_json::json!({ "template": "aa11", "index": 0, "relay": ["3xK9"], "name": "judge", "tags": [] }));
        assert_eq!((routed(None), routed(there.relay.as_ref())), (String::new(), "3xK9".to_string()));
    }
}
