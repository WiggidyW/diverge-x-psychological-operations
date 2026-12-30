//! The arguments a tool of this image is made with: the `arguments` of
//! its template.

use diverge_sdk::civilization::endpoints::civilizations::CivilizationId;
use diverge_sdk::civilization::endpoints::requests::create::client::request::Only;
use diverge_sdk::civilization::key::exact;
use diverge_sdk::civilization::reference;
use diverge_sdk::shared::Identity;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

// Every member is stated here and nowhere else: `--schema` prints this
// type's JSON Schema, which is the `schema` of the image's
// `.diverge/DIVERGE.md`, and `/register` reads the arguments as this
// type. An unknown member is refused, so a misspelled setting is never
// silently ignored. What the schema says of a member is what the
// program holds it to: a limit stated there is checked here.

/// The arguments an X-Psychological-Operations tool is made with:
/// which of its tools the agent has, which agents may rank for it, how
/// much it may spend at X, and whom it may ask for what only a person
/// can do. All six are required.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(example = example())]
pub struct Arguments {
    /// Whether the agent has the tools that use X's API itself: the
    /// reads, as `get_post` and `search_posts`, the writes, as
    /// `create_post` and `like_post`, and the write queue's. With
    /// `false` none of them is listed, and none can be called.
    pub x_api: bool,
    /// Whether the agent has the psyops' tools: those that set a
    /// psyop and run it, the one that lists the agents a stage may
    /// ask, and the delivery queue's. With `false` none of them is
    /// listed, none can be called, and the tool asks the civilization for
    /// nothing over the agents and civilizations below. Whatever these two
    /// say, the agent has `get_status` and `request_credits`.
    pub psyops: bool,
    /// The agents of this civilization a psyop's stage may ask to rank its
    /// posts. With both lists empty, none. The agent the tool is of is
    /// never asked: it is the one waiting.
    pub structured_decision_agents: Agents,
    /// The other civilizations whose agents a psyop's stage may ask as well.
    /// With both lists empty, none. Any agent one of them shows to the
    /// account its record names may be asked.
    pub structured_decision_civilizations: Civilizations,
    /// The most the agent may spend at X in any 24 hours, in US
    /// dollars: 0.001 at least. What a call costs is counted by X's
    /// price list, and a call the rest of this would not cover is
    /// refused.
    #[schemars(range(min = 0.001, max = 1_000_000_000.0))]
    pub quota_usd: f64,
    /// Whom the tool may ask, with a request that links to its
    /// frontend, for what only a person can do: register the X App,
    /// sign the agent's X account in, scroll X's For You feed for a
    /// psyop, post what X would not take from a program, and add
    /// credits. With every list empty, nobody is asked, and a person
    /// has to know to open the frontend.
    pub requests: Requests,
}

/// A template's arguments, as an example of them.
fn example() -> Value {
    json!({
        "x_api": true,
        "psyops": true,
        "structured_decision_agents": { "instances": [], "tags": ["structured-decisions"] },
        "structured_decision_civilizations": { "ids": [], "tags": [] },
        "quota_usd": 2.5,
        "requests": {
            "accounts": { "identities": [{ "issuer": "https://identity.diverge.network", "subject": "ronald.admin" }], "tags": [] },
            "agents": { "instances": [], "tags": [] },
            "tools": { "instances": [], "tags": [] }
        }
    })
}

/// Some accounts, agents and tools. Every member is required.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Requests {
    /// The accounts: people, and programs that act as one.
    pub accounts: Accounts,
    /// The agents.
    pub agents: Agents,
    /// The tools.
    pub tools: Tools,
}

/// Some accounts. Both lists are required, and may be empty.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Accounts {
    /// These accounts.
    pub identities: Vec<Identity>,
    /// The accounts that carry any one of these tags.
    pub tags: Vec<String>,
}

/// Some agents. Both lists are required, and may be empty.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Agents {
    /// These agents.
    pub instances: Vec<exact::Agent>,
    /// The agents that carry any one of these tags.
    pub tags: Vec<String>,
}

/// Some tools. Both lists are required, and may be empty.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Tools {
    /// These tools.
    pub instances: Vec<Tool>,
    /// The tools that carry any one of these tags.
    pub tags: Vec<String>,
}

/// One tool.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Tool {
    /// Its tool template, by id.
    pub template: String,
    /// The agent whose own it is. Absent for a shared tool, which is no
    /// one agent's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner: Option<exact::Agent>,
}

/// Some other civilizations. Both lists are required, and may be empty.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Civilizations {
    /// These, by the ids of this civilization's records of them.
    pub ids: Vec<CivilizationId>,
    /// Those whose records carry any one of these tags.
    pub tags: Vec<String>,
}

impl Requests {
    /// Whom a request is made of: exactly those named, and never everyone.
    /// Nothing where nobody is.
    pub fn to(&self) -> Option<Only> {
        let agent = |agent: &exact::Agent| reference::Agent::TemplateIndex { template: agent.template.clone(), index: agent.index };
        let tool = |tool: &Tool| reference::Tool { template: tool.template.clone(), owner: tool.owner.as_ref().map_or(reference::Owner::Template, |owner| reference::Owner::Agent(agent(owner))) };
        let only = Only {
            accounts: self.accounts.identities.clone(),
            account_tags: self.accounts.tags.clone(),
            agents: self.agents.instances.iter().map(agent).collect(),
            agent_tags: self.agents.tags.clone(),
            tools: self.tools.instances.iter().map(tool).collect(),
            tool_tags: self.tools.tags.clone(),
        };
        (only != Only::default()).then_some(only)
    }
}

/// A thousandth of a US dollar: what money is counted in.
pub type Mills = i64;

/// The least a quota is, and the most, in US dollars: what the schema
/// states of `quota_usd`.
const QUOTA: (f64, f64) = (0.001, 1_000_000_000.0);

impl Arguments {
    /// The quota, in [`Mills`]. One the schema would not take, or that
    /// is no number at all, is refused, with why.
    pub fn quota(&self) -> Result<Mills, String> {
        if !self.quota_usd.is_finite() || self.quota_usd < QUOTA.0 || self.quota_usd > QUOTA.1 {
            return Err(format!("`quota_usd` is how many US dollars the agent may spend at X in 24 hours, from 0.001, and {} was given", self.quota_usd));
        }
        // In range, and whole.
        #[expect(clippy::cast_possible_truncation, reason = "checked to be within 1e12")]
        Ok((self.quota_usd * 1000.0).round() as Mills)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whom a request is made of: nobody, but for what `with` says.
    fn requests(with: Value) -> Value {
        let mut requests = json!({ "accounts": { "identities": [], "tags": [] }, "agents": { "instances": [], "tags": [] }, "tools": { "instances": [], "tags": [] } });
        for (kind, value) in with.as_object().expect("an object") {
            requests[kind] = value.clone();
        }
        requests
    }

    /// Arguments that differ from the least there can be by `with`.
    fn arguments(with: Value) -> Result<Arguments, serde_json::Error> {
        let mut given = json!({ "x_api": true, "psyops": true, "structured_decision_agents": { "instances": [], "tags": [] }, "structured_decision_civilizations": { "ids": [], "tags": [] }, "quota_usd": 1, "requests": requests(json!({})) });
        for (member, value) in with.as_object().expect("an object") {
            match value {
                Value::Null => given.as_object_mut().expect("an object").remove(member),
                value => given.as_object_mut().expect("an object").insert(member.clone(), value.clone()),
            };
        }
        serde_json::from_value(given)
    }

    #[test]
    fn the_arguments_are_read() {
        let given = arguments(json!({ "structured_decision_agents": { "instances": [{ "template": "aa11", "index": 0 }], "tags": ["structured-decisions"] }, "structured_decision_civilizations": { "ids": ["3xK9"], "tags": ["judges"] }, "quota_usd": 2.5 })).expect("the arguments");
        assert_eq!(given.quota(), Ok(2500));
        assert_eq!((given.structured_decision_agents.instances.len(), given.structured_decision_agents.tags.as_slice()), (1, ["structured-decisions".to_string()].as_slice()));
        assert_eq!(serde_json::to_value(&given.structured_decision_civilizations).expect("JSON"), json!({ "ids": ["3xK9"], "tags": ["judges"] }));
        // Neither is everyone, a word, or a name, and both lists of each are required.
        for no in [json!("any"), json!("all"), json!("attached"), json!([]), json!({ "instances": [] }), json!({ "tags": [] }), json!({ "any_tags": ["a"] }), json!({ "instances": [{ "name": "judge" }], "tags": [] }), json!({ "instances": [{ "template": "aa11", "index": 0, "name": "judge" }], "tags": [] })] {
            assert!(arguments(json!({ "structured_decision_agents": no })).is_err(), "{no}");
        }
        for no in [json!("any"), json!("all"), json!([]), json!({ "ids": [] }), json!({ "ids": [], "tags": [], "issuers": [] })] {
            assert!(arguments(json!({ "structured_decision_civilizations": no })).is_err(), "{no}");
        }
        // Each is required, and nothing else is taken.
        for member in ["x_api", "psyops", "structured_decision_agents", "structured_decision_civilizations", "quota_usd", "requests"] {
            assert!(arguments(json!({ member: null })).is_err(), "{member}");
        }
        // Which tools the agent has is said, each way, and by nothing but `true` or `false`.
        assert_eq!((given.x_api, given.psyops), (true, true));
        let neither = arguments(json!({ "x_api": false, "psyops": false })).expect("the arguments");
        assert_eq!((neither.x_api, neither.psyops), (false, false));
        for no in [json!("yes"), json!(1), json!(["x_api"])] {
            assert!(arguments(json!({ "x_api": no })).is_err() && arguments(json!({ "psyops": no })).is_err(), "{no}");
        }
        assert!(arguments(json!({ "writes": "free" })).is_err());
    }

    #[test]
    fn a_request_is_made_of_exactly_those_named() {
        let given = arguments(json!({ "requests": {
            "accounts": { "identities": [{ "issuer": "https://identity.diverge.network", "subject": "ronald.admin" }], "tags": ["ops"] },
            "agents": { "instances": [{ "template": "9f2c", "index": 2 }], "tags": ["helpers"] },
            "tools": { "instances": [{ "template": "66cc" }, { "template": "77aa", "owner": { "template": "9f2c", "index": 2 } }], "tags": ["desk"] },
        } }))
        .expect("the arguments");
        assert_eq!(
            serde_json::to_value(given.requests.to()).expect("JSON"),
            json!({
                "accounts": [{ "issuer": "https://identity.diverge.network", "subject": "ronald.admin" }], "account_tags": ["ops"],
                "agents": [{ "template": "9f2c", "index": 2 }], "agent_tags": ["helpers"],
                "tools": [{ "template": "66cc", "owner": "template" }, { "template": "77aa", "owner": { "agent": { "template": "9f2c", "index": 2 } } }], "tool_tags": ["desk"],
            })
        );
        // With every list empty, nobody is asked, and never everyone.
        assert_eq!(arguments(json!({})).expect("the arguments").requests.to(), None);
        for no in [
            json!([]),
            json!("all"),
            json!({ "accounts": { "identities": [], "tags": [] } }),
            requests(json!({ "accounts": "any" })),
            requests(json!({ "accounts": { "identities": [] } })),
            requests(json!({ "agents": "attached" })),
            requests(json!({ "agents": { "instances": [{ "name": "helper" }], "tags": [] } })),
            requests(json!({ "roles": [] })),
        ] {
            assert!(arguments(json!({ "requests": no })).is_err(), "{no}");
        }
    }

    #[test]
    fn a_quota_is_what_the_schema_says_one_is() {
        for quota in [json!(0), json!(-1), json!(0.0001), json!(0.0009), json!(1_000_000_001)] {
            assert!(arguments(json!({ "quota_usd": quota })).expect("the arguments").quota().expect_err("refused").contains("from 0.001"), "{quota}");
        }
        assert_eq!((arguments(json!({ "quota_usd": 0.001 })).expect("the arguments").quota(), arguments(json!({ "quota_usd": 0.005 })).expect("the arguments").quota()), (Ok(1), Ok(5)));
        // The schema states the same limits, and the example it gives is read.
        let schema = serde_json::to_value(schemars::schema_for!(Arguments)).expect("JSON");
        assert_eq!((schema["properties"]["quota_usd"]["minimum"].clone(), schema["properties"]["quota_usd"]["maximum"].clone()), (json!(0.001), json!(1_000_000_000.0)));
        assert_eq!(schema["examples"], json!([example()]));
        let read: Arguments = serde_json::from_value(example()).expect("the example is arguments");
        assert_eq!(read.quota(), Ok(2500));
    }
}
