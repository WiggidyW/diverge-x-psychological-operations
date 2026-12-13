//! `POST /register`: the registration, once, and what the tool asks of
//! the daemon.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use diverge_sdk::container_proxy::inside::register::request::Request;
use diverge_sdk::container_proxy::inside::register::response::Response;
use diverge_sdk::daemon::key;
use diverge_sdk::shared::containers::request::Which;
use diverge_sdk::shared::permission::{Grant, Reach, agents, daemons};
use serde_json::{Value, json};

use crate::arguments::{Arguments, Request as Asked};
use crate::state::{Own, Shared};

/// What the tool asks of the daemon, over the agents `structured_decision_agents` reaches
/// and no others:
///
/// - **To send one a message**, which is how a psyop's stage puts a
///   structured decision to the agent that ranks for it.
/// - **To list them**, which is how the agent is told who a stage may
///   name, and how a stage's agent is checked.
///
/// And over whoever `requests` reach, **to make a request of them**,
/// which is how a person is asked to set the tool up.
///
/// It asks nothing over its own agent: it sends it no message. And
/// where the agent has no psyops' tools, `ranking` is nothing: no
/// stage asks an agent, so the tool asks for neither of the first
/// two.
fn permissions(ranking: Option<(&agents::Within, &Reach<daemons::Listed>)>, requests: Vec<Asked>) -> Vec<Grant> {
    let mut permissions = match ranking {
        Some((structured_decision_agents, structured_decision_daemons)) => vec![
            Grant::Agents(agents::Permission::Over { actions: vec![agents::Over::Message, agents::Over::List], within: structured_decision_agents.clone() }),
            // To ask agents of other daemons: to relay to those daemons,
            // and to list this daemon's records of them, which is how they
            // are found. A list of none reaches none.
            Grant::Daemons(daemons::Permission::Over { actions: vec![daemons::Over::Relay, daemons::Over::List], within: structured_decision_daemons.clone() }),
        ],
        None => Vec::new(),
    };
    permissions.extend(requests.into_iter().map(Grant::from));
    permissions
}

/// The agent a registration says this tool is of. The tool is an
/// agent's dependency tool of scope `instance`, and nothing else: it
/// is one X account, which is one agent's.
fn agent(request: &Request) -> Result<key::Agent, String> {
    match &request.which {
        Which::Owner(key::Owner::Agent(agent)) => Ok(agent.clone()),
        Which::Owner(key::Owner::Template) => Err("X-Psychological-Operations is one agent's, and this one is its template's: declare it with the scope `instance`".to_string()),
        Which::Index(_) => Err("X-Psychological-Operations is one agent's dependency tool, and this one is a standalone tool: an agent declares it, with the scope `instance`".to_string()),
    }
}

/// `POST /register`. The rules:
///
/// 1. Arguments that are not [`Arguments`], and a quota that is not
///    more than nothing, are `400`, with why: this is the only check
///    of them there is, and what it says is what a person reads as the
///    tool's start error.
/// 2. A tool that is not one agent's dependency tool is `400`: see
///    [`agent`].
/// 3. A second registration is `409`, whatever it carries.
/// 4. Otherwise `200`, with [`permissions`]. A tool declares no
///    dependencies. The [`gate`](crate::gate) is begun: from then on
///    the tool asks a person for what it lacks.
pub async fn register(State(state): State<Shared>, Json(request): Json<Request>) -> Result<(StatusCode, Json<Response>), (StatusCode, Json<Value>)> {
    // Rule 1.
    let refused = |error: String| (StatusCode::BAD_REQUEST, Json(json!({ "kind": "arguments", "error": error })));
    let arguments = serde_json::from_value::<Arguments>(request.arguments.clone()).map_err(|error| refused(error.to_string()))?;
    let quota = arguments.quota().map_err(refused)?;
    // Rule 2.
    let agent = agent(&request).map_err(|why| (StatusCode::BAD_REQUEST, Json(json!({ "kind": "owner", "error": why }))))?;
    let agents = arguments.agents();
    let permissions = permissions(arguments.psyops.then_some((&agents, &arguments.structured_decision_daemons)), arguments.requests);
    // Rule 3.
    if state.own.set(Own { agent, template: request.template.clone(), structured_decision_agents: agents, structured_decision_daemons: arguments.structured_decision_daemons, quota, x_api: arguments.x_api, psyops: arguments.psyops }).is_err() {
        return Err((StatusCode::CONFLICT, Json(json!({ "kind": "registered", "error": "already registered, and it never changes" }))));
    }
    // Rule 4. From now on the tool asks for what it lacks.
    tokio::spawn(crate::gate::run(state.clone()));
    // And for what waits in the write queue, when its time comes.
    tokio::spawn(crate::deliver::run(state.clone()));
    Ok((StatusCode::OK, Json(Response { dependencies: Vec::new(), permissions })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tool_asks_to_message_and_list_its_structured_decision_agents_and_to_ask_whom_it_may() {
        let structured_decision_agents: agents::Within = serde_json::from_value(json!({ "any_tags": ["structured-decisions"] })).expect("a reach");
        let none: Reach<daemons::Listed> = serde_json::from_value(json!({ "ids": [] })).expect("a reach");
        assert_eq!(
            serde_json::to_value(permissions(Some((&structured_decision_agents, &none)), Vec::new())).expect("the grants are JSON"),
            json!([{ "agents": { "actions": ["message", "list"], "within": { "any_tags": ["structured-decisions"] } } }, { "daemons": { "actions": ["relay", "list"], "within": { "ids": [] } } }])
        );
        let requests: Vec<Asked> = serde_json::from_value(json!([{ "accounts": "any" }])).expect("requests");
        // With other daemons, it asks to relay to them and to list them.
        let daemons: Reach<daemons::Listed> = serde_json::from_value(json!({ "any_tags": ["judges"] })).expect("a reach");
        assert_eq!(serde_json::to_value(permissions(Some((&structured_decision_agents, &daemons)), Vec::new())).expect("the grants are JSON")[1], json!({ "daemons": { "actions": ["relay", "list"], "within": { "any_tags": ["judges"] } } }));
        assert_eq!(serde_json::to_value(permissions(Some((&structured_decision_agents, &none)), requests.clone())).expect("the grants are JSON")[2], json!({ "accounts": { "actions": ["request"], "within": "any" } }));
        // An agent with no psyops' tools has no stage that asks anyone: only whom it may make requests of is asked for.
        assert_eq!(serde_json::to_value(permissions(None, requests)).expect("the grants are JSON"), json!([{ "accounts": { "actions": ["request"], "within": "any" } }]));
        assert!(permissions(None, Vec::new()).is_empty());
    }

    fn registration(which: Value) -> Request {
        let mut request = json!({ "arguments": {}, "template": "77aa", "image": { "digest": "sha256:0000000000000000000000000000000000000000000000000000000000000000", "references": [] }, "kind": "dependency_tool" });
        request.as_object_mut().expect("an object").extend(which.as_object().expect("an object").clone());
        serde_json::from_value(request).expect("a registration")
    }

    #[test]
    fn the_tool_is_one_agents_dependency_tool() {
        let helper = json!({ "template": "9f2c", "index": 2, "name": "helper" });
        let agent = agent(&registration(json!({ "owner": { "agent": helper } }))).expect("an agent's");
        assert_eq!((agent.template.as_str(), agent.index, agent.name.as_deref()), ("9f2c", 2, Some("helper")));
        assert!(super::agent(&registration(json!({ "owner": "template" }))).expect_err("its template's").contains("scope `instance`"));
        assert!(super::agent(&registration(json!({ "index": 0 }))).expect_err("standalone").contains("standalone tool"));
    }
}
