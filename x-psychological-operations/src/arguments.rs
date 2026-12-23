//! The arguments a tool of this image is made with: the `arguments` of
//! its template.

use diverge_sdk::shared::permission::{Grant, Reach, accounts, agents, civilizations, tools};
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
    /// posts. One of: the word `"any"`, every agent; a list,
    /// `{"agents": [{"template": "…", "index": 0}]}`, exactly those;
    /// or tags, `{"any_tags": ["structured-decisions"]}`, those that
    /// carry them. A list of none, `{"agents": []}`, is no agent. The
    /// tool may list those agents and send them a structured decision,
    /// and no others of this civilization. The agent the tool is of is never
    /// asked, whatever this reaches: it is the one waiting.
    pub structured_decision_agents: Reach<agents::Listed>,
    /// The other civilizations whose agents a psyop's stage may ask as well,
    /// by this civilization's records of them. One of: the word `"any"`,
    /// every record; a list, `{"ids": ["3xK9qT0aB2c"]}`, exactly
    /// those; or tags of the records, `{"any_tags": ["judges"]}`. A
    /// list of none, `{"ids": []}`, is no civilization: a stage then asks
    /// agents of this civilization alone. The tool may relay to those
    /// civilizations and list its records of them. Whichever agents one of
    /// them lists to the account its record names may be asked.
    pub structured_decision_civilizations: Reach<civilizations::Listed>,
    /// The most the agent may spend at X in any 24 hours, in US
    /// dollars: 0.001 at least. What a call costs is counted by X's
    /// price list, and a call the rest of this would not cover is
    /// refused.
    #[schemars(range(min = 0.001, max = 1_000_000_000.0))]
    pub quota_usd: f64,
    /// Whom the tool may ask, with a request that links to its
    /// frontend, for what only a person can do: register the X App,
    /// sign the agent's X account in, scroll X's For You feed for a
    /// psyop, and post what X would not take from a program. A list of
    /// none asks nobody, and a person has to know to open the
    /// frontend.
    pub requests: Vec<Request>,
}

/// A template's arguments, as an example of them.
fn example() -> Value {
    json!({
        "x_api": true,
        "psyops": true,
        "structured_decision_agents": { "any_tags": ["structured-decisions"] },
        "structured_decision_civilizations": { "ids": [] },
        "quota_usd": 2.5,
        "requests": [{ "accounts": "any" }]
    })
}

/// Some of what a civilization has that the tool may make a request of: an
/// object of one member, named for the kind, whose value is how far
/// into the kind the tool reaches, as `{"accounts": "any"}` or
/// `{"agents": {"any_tags": ["oncall"]}}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Request {
    /// Accounts, which are people at their viewers: `"any"`, a list as
    /// `{"identities": [{"issuer": "…", "subject": "…"}]}`, or tags.
    Accounts(Reach<accounts::Listed>),
    /// Agents: `"any"`, `"attached"`, which is the agent the tool is
    /// of, a list as `{"agents": [{"template": "…", "index": 0}]}`, or
    /// tags.
    Agents(agents::Within),
    /// Tools: `"any"`, a list as `{"tools": [{"template": "…",
    /// "owner": "template"}]}`, or tags.
    Tools(tools::Within),
}

impl From<Request> for Grant {
    /// The civilization's grant it is: `request`, over that kind, that far.
    fn from(request: Request) -> Grant {
        match request {
            Request::Accounts(within) => Grant::Accounts(accounts::Permission::Over { actions: vec![accounts::Over::Request], within }),
            Request::Agents(within) => Grant::Agents(agents::Permission::Over { actions: vec![agents::Over::Request], within }),
            Request::Tools(within) => Grant::Tools(tools::Permission::Over { actions: vec![tools::Over::Request], within }),
        }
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

    /// The agents of this civilization a stage may ask, as the civilization's
    /// grant states a reach over agents.
    pub fn agents(&self) -> agents::Within {
        match self.structured_decision_agents.clone() {
            Reach::Any => agents::Within::Any,
            Reach::Listed(listed) => agents::Within::Agents(listed.agents),
            Reach::Tags(tags) => agents::Within::Only(tags),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Arguments that differ from the least there can be by `with`.
    fn arguments(with: Value) -> Result<Arguments, serde_json::Error> {
        let mut given = json!({ "x_api": true, "psyops": true, "structured_decision_agents": "any", "structured_decision_civilizations": { "ids": [] }, "quota_usd": 1, "requests": [] });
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
        let given = arguments(json!({ "structured_decision_agents": { "any_tags": ["structured-decisions"] }, "quota_usd": 2.5, "requests": [{ "accounts": "any" }, { "agents": { "any_tags": ["oncall"] } }, { "agents": "attached" }, { "tools": "any" }] })).expect("the arguments");
        // A request is the civilization's grant to make one, over that kind, that far.
        let grants: Vec<Grant> = given.requests.iter().cloned().map(Grant::from).collect();
        assert_eq!(
            serde_json::to_value(&grants).expect("JSON"),
            json!([{ "accounts": { "actions": ["request"], "within": "any" } }, { "agents": { "actions": ["request"], "within": { "any_tags": ["oncall"] } } }, { "agents": { "actions": ["request"], "within": "attached" } }, { "tools": { "actions": ["request"], "within": "any" } }])
        );
        // The two kinds of tool there were are no kind of request now.
        for kind in ["standalone_tools", "dependency_tools"] {
            assert!(serde_json::from_value::<Request>(json!({ kind: "any" })).is_err(), "{kind}");
        }
        assert_eq!(given.quota(), Ok(2500));
        assert_eq!(serde_json::to_value(given.agents()).expect("JSON"), json!({ "any_tags": ["structured-decisions"] }));
        assert_eq!(serde_json::to_value(&given.structured_decision_civilizations).expect("JSON"), json!({ "ids": [] }));
        // Each reach is `"any"`, a list, or tags, and a list may be of none.
        for (agents, civilizations) in [(json!("any"), json!("any")), (json!({ "agents": [] }), json!({ "ids": [] })), (json!({ "agents": [{ "template": "aa11", "index": 0 }] }), json!({ "ids": ["3xK9"] })), (json!({ "all_tags": ["a"] }), json!({ "any_tags": ["judges"] }))] {
            let given = arguments(json!({ "structured_decision_agents": agents, "structured_decision_civilizations": civilizations })).expect("the arguments");
            assert_eq!((serde_json::to_value(given.agents()).expect("JSON"), serde_json::to_value(&given.structured_decision_civilizations).expect("JSON")), (agents, civilizations));
        }
        // The agents a stage asks are never the tool's own: no word for them is taken.
        for word in ["attached", "self", "never_active"] {
            assert!(arguments(json!({ "structured_decision_agents": word })).is_err(), "{word}");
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
        // A request is a kind and a reach, and nothing beside: the old form, with its `actions`, is refused.
        assert!(arguments(json!({ "requests": [{ "accounts": { "actions": ["request"], "within": "any" } }] })).is_err());
        assert!(arguments(json!({ "requests": [{ "roles": "any" }] })).is_err());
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
