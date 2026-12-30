//! `POST /register`: the registration, once.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use diverge_sdk::container_proxy::inside::register::request::Request;
use diverge_sdk::civilization::key;
use diverge_sdk::shared::containers::request::Which;
use serde_json::{Value, json};

use crate::arguments::Arguments;
use crate::state::{Own, Shared};

/// The agent a registration says this tool is of: it is one X account,
/// which is one agent's. Its image's scope is `instance`, so the civilization
/// registers every tool of it with an agent as its owner, and the other
/// arm is never taken: it is there because the owner is read from a
/// value that has other shapes.
fn agent(request: &Request) -> Result<key::Agent, String> {
    match &request.which {
        Which::Owner(key::Owner::Agent(agent)) => Ok(agent.clone()),
        _ => Err("X-Psychological-Operations is one agent's own, and this registration names no agent as its owner".to_string()),
    }
}

/// `POST /register`. The rules:
///
/// 1. Arguments that are not [`Arguments`], and a quota that is not
///    more than nothing, are `400`, with why: this is the only check
///    of them there is, and what it says is what a person reads as the
///    tool's start error.
/// 2. A registration that names no agent as its owner is `400`: see
///    [`agent`].
/// 3. A second registration is `409`, whatever it carries.
/// 4. Otherwise `204`. The [`gate`](crate::gate) is begun: from then
///    on the tool asks a person for what it lacks.
pub async fn register(State(state): State<Shared>, Json(request): Json<Request>) -> Result<StatusCode, (StatusCode, Json<Value>)> {
    // Rule 1.
    let refused = |error: String| (StatusCode::BAD_REQUEST, Json(json!({ "kind": "arguments", "error": error })));
    let arguments = serde_json::from_value::<Arguments>(request.arguments.clone()).map_err(|error| refused(error.to_string()))?;
    let quota = arguments.quota().map_err(refused)?;
    // Rule 2.
    let agent = agent(&request).map_err(|why| (StatusCode::BAD_REQUEST, Json(json!({ "kind": "owner", "error": why }))))?;
    // Rule 3.
    if state.own.set(Own { agent, template: request.template.clone(), structured_decision_agents: arguments.structured_decision_agents, structured_decision_civilizations: arguments.structured_decision_civilizations, requests: arguments.requests, quota, x_api: arguments.x_api, psyops: arguments.psyops }).is_err() {
        return Err((StatusCode::CONFLICT, Json(json!({ "kind": "registered", "error": "already registered, and it never changes" }))));
    }
    // Rule 4. From now on the tool asks for what it lacks.
    tokio::spawn(crate::gate::run(state.clone()));
    // And for what waits in the write queue, when its time comes.
    tokio::spawn(crate::deliver::run(state.clone()));
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn registration(which: Value) -> Request {
        let mut request = json!({ "arguments": {}, "template": "77aa", "image": { "digest": "sha256:0000000000000000000000000000000000000000000000000000000000000000", "references": [] }, "kind": "tool" });
        request.as_object_mut().expect("an object").extend(which.as_object().expect("an object").clone());
        serde_json::from_value(request).expect("a registration")
    }

    #[test]
    fn the_tool_is_one_agents_own() {
        let helper = json!({ "template": "9f2c", "index": 2, "name": "helper" });
        let agent = agent(&registration(json!({ "owner": { "agent": helper } }))).expect("an agent's");
        assert_eq!((agent.template.as_str(), agent.index, agent.name.as_deref()), ("9f2c", 2, Some("helper")));
        assert!(super::agent(&registration(json!({ "owner": "template" }))).is_err());
    }
}
