//! The civilization, as this tool asks of it: a structured decision put to
//! an agent, and the agents that may be asked.
//!
//! A structured decision is the civilization's own: a prompt and questions,
//! which an agent answers with numbers and never with words.
//!
//! The rules:
//!
//! 1. **A decision is sent watched.** The civilization then answers with the
//!    part of the agent's log that is the decision's: first its echo,
//!    which gives it an id, then whatever the log takes, up to the
//!    response of that id.
//! 2. **The answer is that response**: for each question, by the id
//!    this tool gave it, what the agent answered, as the log states
//!    it.
//! 3. **A decision that ends with no response has no answer**, and
//!    why is said: the agent's image answers none, or takes no
//!    pictures; the civilization does not let the tool reach the agent; or
//!    the agent's run ended and it answered nothing.
//! 4. **Nothing is timed.** The watch ends when the agent's run does.
//! 5. **The agents that may be asked are those its
//!    `structured_decision_agents` names**, as the civilization has them
//!    now: those listed, and those that carry one of the tags. The
//!    civilization shows the tool any agent it asks for, so it asks for
//!    those and no others, and never with an empty filter, which is every
//!    agent.
//! 6. **And what each other civilization lists to it**, of the civilizations its
//!    `structured_decision_civilizations` names, as in rule 5: this civilization's records of
//!    them are listed, and through each, by `relay`, that civilization's
//!    agents. What that civilization lets the record's account list is what
//!    may be asked there. A civilization that cannot be reached lists none,
//!    and is said.
//! 7. **An agent is named by its template and its index**, and where
//!    it is on another civilization, by the route to that civilization as well.
//!    Never by its name: a name may be given to another agent, and
//!    the template and the index never are.

use std::collections::HashMap;

use diverge_sdk::container_proxy::inside::Client;
use diverge_sdk::civilization::agent_log::Item;
use diverge_sdk::civilization::endpoints::agents::{list, message};
use diverge_sdk::civilization::endpoints::civilizations;
use diverge_sdk::civilization::endpoints::logs::Entry;
use diverge_sdk::civilization::reference;
use diverge_sdk::shared::containers::structured_decisions::Question;
use diverge_sdk::shared::relay::Relay;
use futures_util::StreamExt as _;
use rmcp::model::ContentBlock;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::arguments::{Agents, Civilizations};
use crate::civilization::Civilization;
use crate::state::Own;

/// The agent a stage asks: rule 7.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Whom {
    /// Its template, by id.
    pub template: String,
    /// Which of its template's it is.
    pub index: u64,
    /// The route to the civilization it is on, where that is another: as
    /// `list_structured_decision_agents` answers it. Absent, it is an
    /// agent of this civilization.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub relay: Option<Relay>,
}

impl Whom {
    /// The route to its civilization, where it is on another.
    pub fn route(&self) -> Option<Relay> {
        self.relay.clone().filter(|relay| !relay.0.is_empty())
    }
}

/// A route, as text: the ids of the civilizations along it.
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
    /// The route to the civilization it is on, where that is another: it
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

/// The agents that may be asked, and the civilizations that could not be
/// asked for theirs.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Reached {
    /// The agents.
    pub agents: Vec<StructuredDecisionAgent>,
    /// The civilizations that could not be asked.
    pub unreached: Vec<Unreached>,
}

/// Other civilizations that could not be asked for their agents.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unreached {
    /// The route to it, as [`routed`] writes it. Nothing where which they
    /// are could not be found out: it is any of them.
    pub route: Option<String>,
    /// Why.
    pub why: String,
}

/// What is said of a request the authorizer refused, with what it `said`
/// where it said more.
fn unauthorized(doing: &str, said: Option<&str>) -> String {
    let why = format!("this tool is not authorized to {doing}");
    said.map_or_else(|| why.clone(), |said| format!("{why}: {said}"))
}

/// And of one it gave no answer to.
fn undecided(doing: &str, error: &str) -> String {
    format!("the authorizer gave no answer to whether this tool may {doing}: {error}")
}

/// What agents rank for, as a justification says it: the psyop, and the
/// stage, where a stage is run.
pub fn purpose(psyop: &str, stage: Option<u64>) -> String {
    match stage {
        Some(stage) => format!("the psyop `{psyop}`, stage {stage}"),
        None => format!("the psyop `{psyop}`"),
    }
}

/// The lists that find `agents`: rule 5. None where it names none.
fn agent_lists(agents: &Agents) -> Vec<list::client::request::Filter> {
    let mut lists = Vec::new();
    if !agents.instances.is_empty() {
        lists.push(list::client::request::Filter { agents: agents.instances.clone(), ..Default::default() });
    }
    if !agents.tags.is_empty() {
        lists.push(list::client::request::Filter { any_tags: agents.tags.clone(), ..Default::default() });
    }
    lists
}

/// The lists that find `civilizations`: rule 6. None where it names none.
fn civilization_lists(civilizations: &Civilizations) -> Vec<civilizations::list::client::request::Filter> {
    let mut lists = Vec::new();
    if !civilizations.ids.is_empty() {
        lists.push(civilizations::list::client::request::Filter { ids: civilizations.ids.clone(), ..Default::default() });
    }
    if !civilizations.tags.is_empty() {
        lists.push(civilizations::list::client::request::Filter { any_tags: civilizations.tags.clone(), ..Default::default() });
    }
    lists
}

/// What an agent answered a decision: by question id, the answer as
/// the civilization's log states it. Rule 2.
pub type Answers = HashMap<String, Value>;

/// What decisions are put through: the civilization, or in a test, a fake.
#[derive(Default)]
pub struct Decisions {
    /// The civilization, over the connection kept.
    civilization: Civilization,
    /// A fake, which a test plays the civilization's part through.
    #[cfg(test)]
    fake: Option<std::sync::Arc<fake::Fake>>,
}

impl Decisions {
    /// The agents one civilization has that pass `filter`: this one, or
    /// with `relay`, another.
    async fn listed(&self, client: &Client, purpose: &str, relay: Option<Relay>, filter: list::client::request::Filter) -> Result<Vec<StructuredDecisionAgent>, String> {
        const DOING: &str = "list the agents that may be asked";
        let request = list::client::request::Frame { justification: Some(format!("To find the agents that may rank posts for {purpose}.")), relay: relay.clone(), filter, count: None };
        let (mut stream, _cancel) = self
            .civilization
            .open(client, "the list of agents", |handle| {
                let request = request.clone();
                async move { list::client::execute::execute(&handle, &request).await }
            })
            .await?;
        let mut agents = Vec::new();
        loop {
            match stream.next().await {
                Some(Ok(list::server::response::Frame::Added(agent))) => agents.push(StructuredDecisionAgent { template: agent.template, index: agent.index, relay: relay.clone(), name: agent.name, tags: agent.tags }),
                Some(Ok(list::server::response::Frame::Listed)) => return Ok(agents),
                Some(Ok(list::server::response::Frame::Unauthorized)) => return Err(unauthorized(DOING, None)),
                Some(Ok(list::server::response::Frame::UnauthorizedWithMessage(said))) => return Err(unauthorized(DOING, Some(&said))),
                Some(Ok(list::server::response::Frame::UnauthorizedWithError(error))) => return Err(undecided(DOING, &error.0.to_string())),
                Some(Ok(list::server::response::Frame::Error(error))) => return Err(format!("the civilization could not list the agents: {}", error.0)),
                Some(Ok(_)) => {}
                Some(Err(error)) => return Err(format!("the civilization did not finish listing the agents: {error}")),
                None => return Err("the civilization ended its list of agents before it was whole".to_string()),
            }
        }
    }

    /// This civilization's records of the other civilizations that pass
    /// `filter`, by id: rule 6.
    async fn civilizations(&self, client: &Client, purpose: &str, filter: civilizations::list::client::request::Filter) -> Result<Vec<civilizations::CivilizationId>, String> {
        const DOING: &str = "list the other civilizations whose agents may be asked";
        let request = civilizations::list::client::request::Frame { justification: Some(format!("To find the civilizations whose agents may rank posts for {purpose}.")), relay: None, filter, count: None };
        let (mut stream, _cancel) = self
            .civilization
            .open(client, "the list of civilizations", |handle| {
                let request = request.clone();
                async move { civilizations::list::client::execute::execute(&handle, &request).await }
            })
            .await?;
        let mut ids = Vec::new();
        loop {
            match stream.next().await {
                Some(Ok(civilizations::list::server::response::Frame::Added(civilization))) => ids.push(civilization.id),
                Some(Ok(civilizations::list::server::response::Frame::Listed)) => return Ok(ids),
                Some(Ok(civilizations::list::server::response::Frame::Unauthorized)) => return Err(unauthorized(DOING, None)),
                Some(Ok(civilizations::list::server::response::Frame::UnauthorizedWithMessage(said))) => return Err(unauthorized(DOING, Some(&said))),
                Some(Ok(civilizations::list::server::response::Frame::UnauthorizedWithError(error))) => return Err(undecided(DOING, &error.0.to_string())),
                Some(Ok(civilizations::list::server::response::Frame::Error(error))) => return Err(format!("the civilization could not list the other civilizations: {}", error.0)),
                Some(Ok(_)) => {}
                Some(Err(error)) => return Err(format!("the civilization did not finish listing the other civilizations: {error}")),
                None => return Err("the civilization ended its list of other civilizations before it was whole".to_string()),
            }
        }
    }

    /// The agents that may be asked, as the civilizations have them now:
    /// rules 5 and 6. `purpose` is what they may rank for, for whoever
    /// authorizes it: see [`purpose`].
    pub async fn structured_decision_agents(&self, client: &Client, own: &Own, purpose: &str) -> Result<Reached, String> {
        #[cfg(test)]
        if let Some(fake) = &self.fake {
            return fake.reached(purpose);
        }
        let mut reached = Reached::default();
        for filter in agent_lists(&own.structured_decision_agents) {
            for agent in self.listed(client, purpose, None, filter).await? {
                // One may be listed, and carry a tag as well.
                if !reached.agents.iter().any(|known| known.template == agent.template && known.index == agent.index) {
                    reached.agents.push(agent);
                }
            }
        }
        let mut others: Vec<civilizations::CivilizationId> = Vec::new();
        for filter in civilization_lists(&own.structured_decision_civilizations) {
            match self.civilizations(client, purpose, filter).await {
                Ok(ids) => {
                    for id in ids {
                        if !others.contains(&id) {
                            others.push(id);
                        }
                    }
                }
                Err(why) => reached.unreached.push(Unreached { route: None, why }),
            }
        }
        for id in others {
            let relay = Relay(vec![id]);
            // Whatever it shows this civilization's account there.
            match self.listed(client, purpose, Some(relay.clone()), list::client::request::Filter::default()).await {
                Ok(agents) => reached.agents.extend(agents),
                Err(why) => reached.unreached.push(Unreached { route: Some(routed(Some(&relay))), why: format!("the civilization {id}: {why}") }),
            }
        }
        Ok(reached)
    }

    /// Put a decision, `content` its prompt, to `agent`, and wait for
    /// its answer: rules 1 to 4. `purpose` is what it ranks for, for
    /// whoever authorizes it: see [`purpose`].
    pub async fn decide(&self, client: &Client, purpose: &str, agent: &Whom, content: Vec<ContentBlock>, questions: Vec<Question>) -> Result<Answers, String> {
        #[cfg(test)]
        if let Some(fake) = &self.fake {
            return fake.decide(purpose, agent, content, questions);
        }
        use message::server::response::Frame;
        // Rule 1.
        const DOING: &str = "put a decision to that agent";
        let request = message::client::request::Frame { justification: Some(format!("To have this agent rank posts for {purpose}.")), agent: reference::Agent::TemplateIndex { template: agent.template.clone(), index: agent.index }, message: message::client::request::Message::StructuredDecisions { content, questions }, watch: Some(true), relay: agent.route() };
        let (mut stream, _cancel) = self
            .civilization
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
                Some(Ok(Frame::Unauthorized)) => return Err(unauthorized(DOING, None)),
                Some(Ok(Frame::UnauthorizedWithMessage(said))) => return Err(unauthorized(DOING, Some(&said))),
                Some(Ok(Frame::UnauthorizedWithError(error))) => return Err(undecided(DOING, &error.0.to_string())),
                Some(Ok(Frame::NoChat)) => return Err("the civilization answered a decision as though it were a chat message".to_string()),
                Some(Ok(Frame::Dropped)) => return Err("the agent took the decision, and its run ended with nothing kept of it".to_string()),
                Some(Ok(Frame::Error(error))) => return Err(format!("the civilization could not put the decision to the agent: {}", error.0)),
                Some(Ok(_)) => {}
                Some(Err(error)) => return Err(format!("the connection to the civilization was lost while the agent decided: {error}")),
                None if id.is_some() => return Err("the agent's run ended, and it answered nothing".to_string()),
                None => return Err("the civilization ended the decision before the agent had it".to_string()),
            }
        }
    }
}

/// The civilization's part, played by a test.
#[cfg(test)]
pub mod fake {
    use std::sync::Arc;

    use tokio::sync::watch;

    use super::*;

    /// A decision that was put: to whom, its prompt, and its
    /// questions.
    pub type Put = (Whom, Vec<ContentBlock>, Vec<Question>);

    /// How a fake agent answers a decision's questions.
    pub type Decider = Arc<dyn Fn(&[Question]) -> Result<Answers, String> + Send + Sync>;

    /// A civilization with the agents the test gave it, each of which
    /// answers as the test says.
    #[derive(Default)]
    pub struct Fake {
        /// The agents that may be asked.
        pub structured_decision_agents: watch::Sender<Vec<StructuredDecisionAgent>>,
        /// The civilizations that cannot be asked for theirs.
        pub unreached: watch::Sender<Vec<Unreached>>,
        /// Why the agents cannot be listed, where they cannot.
        pub unlisted: watch::Sender<Option<String>>,
        /// Every decision put, in order.
        pub put: watch::Sender<Vec<Put>>,
        /// What each was put for, in the same order.
        pub put_for: watch::Sender<Vec<String>>,
        /// What the agents were listed for, each time they were.
        pub listed_for: watch::Sender<Vec<String>>,
        /// How decisions are answered. With none, they are refused.
        pub decider: watch::Sender<Option<Decider>>,
    }

    impl Fake {
        /// The agents that may be asked, as the test says.
        pub fn reached(&self, purpose: &str) -> Result<Reached, String> {
            self.listed_for.send_modify(|listed| listed.push(purpose.to_string()));
            if let Some(why) = self.unlisted.borrow().clone() {
                return Err(why);
            }
            Ok(Reached { agents: self.structured_decision_agents.borrow().clone(), unreached: self.unreached.borrow().clone() })
        }

        /// A decision: rules 2 and 3.
        pub fn decide(&self, purpose: &str, agent: &Whom, content: Vec<ContentBlock>, questions: Vec<Question>) -> Result<Answers, String> {
            self.put_for.send_modify(|put| put.push(purpose.to_string()));
            let decider = self.decider.borrow().clone();
            let answered = match decider {
                Some(decider) => decider(&questions),
                None => Err("that agent's image answers no structured decisions, so it cannot rank".to_string()),
            };
            self.put.send_modify(|put| put.push((agent.clone(), content, questions)));
            answered
        }

        /// How many decisions were put.
        pub fn count(&self) -> usize {
            self.put.borrow().len()
        }
    }

    impl Decisions {
        /// What puts decisions through `fake`, and no civilization.
        pub fn of(fake: Arc<Fake>) -> Decisions {
            Decisions { civilization: Civilization::default(), fake: Some(fake) }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn listed(lists: &impl Serialize) -> Value {
        serde_json::to_value(lists).expect("JSON")
    }

    #[test]
    fn only_those_named_are_listed_and_never_everyone() {
        let agents = |value: serde_json::Value| agent_lists(&serde_json::from_value(value).expect("agents"));
        let civilizations = |value: serde_json::Value| civilization_lists(&serde_json::from_value(value).expect("civilizations"));
        // Rule 5: an empty filter is everyone, and none is made.
        assert!(agents(serde_json::json!({ "instances": [], "tags": [] })).is_empty());
        assert!(civilizations(serde_json::json!({ "ids": [], "tags": [] })).is_empty());
        assert_eq!(listed(&agents(serde_json::json!({ "instances": [{ "template": "aa11", "index": 0 }], "tags": [] }))), serde_json::json!([{ "agents": [{ "template": "aa11", "index": 0 }] }]));
        // What a filter holds passes only what is both: so one list for each.
        assert_eq!(listed(&agents(serde_json::json!({ "instances": [{ "template": "aa11", "index": 0 }], "tags": ["a", "b"] }))), serde_json::json!([{ "agents": [{ "template": "aa11", "index": 0 }] }, { "any_tags": ["a", "b"] }]));
        assert_eq!(listed(&civilizations(serde_json::json!({ "ids": ["3xK9"], "tags": ["judges"] }))), serde_json::json!([{ "ids": ["3xK9"] }, { "any_tags": ["judges"] }]));
    }

    #[test]
    fn a_refusal_says_what_the_authorizer_said() {
        assert_eq!(unauthorized("list agents", None), "this tool is not authorized to list agents");
        assert_eq!(unauthorized("list agents", Some("ask Dana")), "this tool is not authorized to list agents: ask Dana");
    }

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
