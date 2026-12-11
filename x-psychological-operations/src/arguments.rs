//! The arguments a tool of this image is made with: the `arguments` of
//! its template.

use diverge_sdk::shared::permission::{Grant, Reach, accounts, agents, daemons, dependency_tools, standalone_tools};
use serde::{Deserialize, Serialize};

// Every member is stated here and nowhere else: `--schema` prints this
// type's JSON Schema, which is the `schema` of the image's
// `.diverge/DIVERGE.md`, and `/register` reads the arguments as this
// type. An unknown member is refused, so a misspelled setting is never
// silently ignored.

/// The arguments a tool of this image is made with: who may rank for
/// it, how much it may spend, and whom it may ask.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Arguments {
    /// The agents of this daemon a psyop's stage may ask, to rank its
    /// posts: a reach over the daemon's agents, as a grant's `within`
    /// states one. `"any"`, `{"agents": [{"template": …, "index":
    /// …}]}`, or tags, as `{"any_tags": ["structured-decisions"]}`. The
    /// tool may send those agents a structured decision, and list
    /// them, and no others of this daemon. A list of none,
    /// `{"agents": []}`, reaches none.
    pub structured_decision_agents: agents::Within,
    /// The other daemons whose agents a psyop's stage may ask as well:
    /// a reach over this daemon's records of them, as a grant's
    /// `within` states one. `"any"`, `{"ids": […]}`, or tags of the
    /// records, as `{"any_tags": ["judges"]}`. The tool may relay to
    /// those daemons, and list them: whichever agents one of them lets
    /// it list may be asked, through that daemon. A list of none,
    /// `{"ids": []}`, reaches none: a stage then asks agents of this
    /// daemon alone.
    pub structured_decision_daemons: Reach<daemons::Listed>,
    /// The most the agent may spend at X in any 24 hours, in US
    /// dollars: more than 0. What a call costs is counted by X's price
    /// list, and a call the rest of this would not cover is refused.
    pub quota_usd: f64,
    /// Whom the tool may ask to set it up: each a [`Request`]. While
    /// the image has no X App, or the agent no X account, the tool
    /// makes a request of whoever these reach, which links to its
    /// frontend. With none, nobody is asked, and a person has to know
    /// to open the frontend.
    pub requests: Vec<Request>,
}

/// Some of the accounts, the agents, the standalone tools or the
/// dependency tools a daemon has, that the tool may make a request of:
/// a kind, and how far into it the tool reaches.
///
/// It is an object of one member, named for the kind, holding the
/// daemon's own grant for it: `{"accounts": {"actions": ["request"],
/// "within": "any"}}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Request {
    /// Accounts: people, at their viewers.
    Accounts(Over<Reach<accounts::Listed>>),
    /// Agents.
    Agents(Over<agents::Within>),
    /// Standalone tools.
    StandaloneTools(Over<standalone_tools::Within>),
    /// Dependency tools.
    DependencyTools(Over<dependency_tools::Within>),
}

/// What the tool may do over a kind, and how far it reaches.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "RequestOver{Within}")]
pub struct Over<Within> {
    /// What it may do: `["request"]`, and nothing else.
    #[schemars(length(min = 1))]
    pub actions: Vec<Action>,
    /// How far it reaches, as the daemon's grant for the kind states
    /// it: `"any"`, a list, or tags.
    pub within: Within,
}

/// What the tool may do over those it may ask.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    /// Make a request of them.
    Request,
}

impl From<Request> for Grant {
    fn from(request: Request) -> Grant {
        match request {
            Request::Accounts(over) => Grant::Accounts(accounts::Permission::Over { actions: over.actions.iter().map(|Action::Request| accounts::Over::Request).collect(), within: over.within }),
            Request::Agents(over) => Grant::Agents(agents::Permission::Over { actions: over.actions.iter().map(|Action::Request| agents::Over::Request).collect(), within: over.within }),
            Request::StandaloneTools(over) => Grant::StandaloneTools(standalone_tools::Permission::Over { actions: over.actions.iter().map(|Action::Request| standalone_tools::Over::Request).collect(), within: over.within }),
            Request::DependencyTools(over) => Grant::DependencyTools(dependency_tools::Permission::Over { actions: over.actions.iter().map(|Action::Request| dependency_tools::Over::Request).collect(), within: over.within }),
        }
    }
}

/// A thousandth of a US dollar: what money is counted in.
pub type Mills = i64;

impl Arguments {
    /// The quota, in [`Mills`]. One that is not more than nothing, or
    /// is no number at all, is refused, with why.
    pub fn quota(&self) -> Result<Mills, String> {
        let mills = (self.quota_usd * 1000.0).round();
        if !mills.is_finite() || mills < 1.0 || mills > 1e12 {
            return Err(format!("`quota_usd` is how many US dollars the agent may spend at X in 24 hours, from 0.001, and {} was given", self.quota_usd));
        }
        // In range, and whole.
        #[expect(clippy::cast_possible_truncation, reason = "checked to be within 1e12")]
        Ok(mills as Mills)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_arguments_are_read() {
        let arguments: Arguments = serde_json::from_str(r#"{"structured_decision_agents":{"any_tags":["structured-decisions"]},"structured_decision_daemons":{"ids":[]},"quota_usd":2.5,"requests":[{"accounts":{"actions":["request"],"within":"any"}},{"agents":{"actions":["request"],"within":{"any_tags":["oncall"]}}}]}"#).expect("the arguments");
        let grants: Vec<Grant> = arguments.requests.iter().cloned().map(Grant::from).collect();
        assert_eq!(serde_json::to_value(&grants).expect("JSON"), serde_json::json!([{ "accounts": { "actions": ["request"], "within": "any" } }, { "agents": { "actions": ["request"], "within": { "any_tags": ["oncall"] } } }]));
        assert_eq!(arguments.quota(), Ok(2500));
        assert_eq!(serde_json::to_value(&arguments.structured_decision_agents).expect("JSON"), serde_json::json!({ "any_tags": ["structured-decisions"] }));
        // The other daemons are optional, and a reach as a grant states one.
        assert_eq!(serde_json::to_value(&arguments.structured_decision_daemons).expect("JSON"), serde_json::json!({ "ids": [] }));
        // Both reaches are required, and either may be a list of none.
        assert!(serde_json::from_str::<Arguments>(r#"{"structured_decision_agents":"any","quota_usd":1,"requests":[]}"#).is_err());
        assert!(serde_json::from_str::<Arguments>(r#"{"structured_decision_daemons":"any","quota_usd":1,"requests":[]}"#).is_err());
        assert!(serde_json::from_str::<Arguments>(r#"{"structured_decision_agents":{"agents":[]},"structured_decision_daemons":{"ids":[]},"quota_usd":1,"requests":[]}"#).is_ok());
        for daemons in [r#""any""#, r#"{"ids":["3xK9"]}"#, r#"{"any_tags":["judges"]}"#] {
            let given = format!(r#"{{"structured_decision_agents":"any","structured_decision_daemons":{daemons},"quota_usd":1,"requests":[]}}"#);
            let arguments: Arguments = serde_json::from_str(&given).expect("the arguments");
            assert_eq!(serde_json::to_value(&arguments.structured_decision_daemons).expect("JSON"), serde_json::from_str::<serde_json::Value>(daemons).expect("JSON"), "{daemons}");
        }
        assert_eq!(serde_json::from_str::<Arguments>(r#"{"structured_decision_agents":"any","structured_decision_daemons":{"ids":[]},"quota_usd":0.005,"requests":[]}"#).expect("the arguments").quota(), Ok(5));
        // Each is required, and nothing else is taken.
        assert!(serde_json::from_str::<Arguments>(r#"{"structured_decision_agents":"any","structured_decision_daemons":{"ids":[]},"requests":[]}"#).is_err());
        assert!(serde_json::from_str::<Arguments>(r#"{"quota_usd":1,"requests":[]}"#).is_err());
        assert!(serde_json::from_str::<Arguments>(r#"{"structured_decision_agents":"any","structured_decision_daemons":{"ids":[]},"quota_usd":1}"#).is_err());
        assert!(serde_json::from_str::<Arguments>(r#"{"structured_decision_agents":"any","structured_decision_daemons":{"ids":[]},"quota_usd":1,"requests":[],"writes":"free"}"#).is_err());
        // Only a request may be asked for.
        assert!(serde_json::from_str::<Arguments>(r#"{"structured_decision_agents":"any","structured_decision_daemons":{"ids":[]},"quota_usd":1,"requests":[{"accounts":{"actions":["list"],"within":"any"}}]}"#).is_err());
    }

    #[test]
    fn a_quota_is_more_than_nothing() {
        for quota in ["0", "-1", "0.0001"] {
            let arguments: Arguments = serde_json::from_str(&format!(r#"{{"structured_decision_agents":"any","structured_decision_daemons":{{"ids":[]}},"quota_usd":{quota},"requests":[]}}"#)).expect("the arguments");
            assert!(arguments.quota().expect_err("refused").contains("from 0.001"), "{quota}");
        }
    }
}
