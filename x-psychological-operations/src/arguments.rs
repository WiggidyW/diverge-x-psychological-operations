//! The arguments a tool of this image is made with: the `arguments` of
//! its template.

use diverge_sdk::shared::permission::agents;
use serde::{Deserialize, Serialize};

// Every member is stated here and nowhere else: `--schema` prints this
// type's JSON Schema, which is the `schema` of the image's
// `.diverge/DIVERGE.md`, and `/register` reads the arguments as this
// type. An unknown member is refused, so a misspelled setting is never
// silently ignored.

/// The arguments a tool of this image is made with: who may rank for
/// it, and how much it may spend.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Arguments {
    /// The agents a psyop's stage may name, to rank its posts: a reach
    /// over the daemon's agents, as a grant's `within` states one.
    /// `"any"`, `{"agents": [{"template": …, "index": …}]}`, or tags, as
    /// `{"any_tags": ["ranker"]}`. The tool may send those agents a
    /// structured decision, and list them, and no others.
    pub rankers: agents::Within,
    /// The most the agent may spend at X in any 24 hours, in US
    /// dollars: more than 0. What a call costs is counted by X's price
    /// list, and a call the rest of this would not cover is refused.
    pub quota_usd: f64,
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
        let arguments: Arguments = serde_json::from_str(r#"{"rankers":{"any_tags":["ranker"]},"quota_usd":2.5}"#).expect("the arguments");
        assert_eq!(arguments.quota(), Ok(2500));
        assert_eq!(serde_json::to_value(&arguments.rankers).expect("JSON"), serde_json::json!({ "any_tags": ["ranker"] }));
        assert_eq!(serde_json::from_str::<Arguments>(r#"{"rankers":"any","quota_usd":0.005}"#).expect("the arguments").quota(), Ok(5));
        // Each is required, and nothing else is taken.
        assert!(serde_json::from_str::<Arguments>(r#"{"rankers":"any"}"#).is_err());
        assert!(serde_json::from_str::<Arguments>(r#"{"quota_usd":1}"#).is_err());
        assert!(serde_json::from_str::<Arguments>(r#"{"rankers":"any","quota_usd":1,"writes":"free"}"#).is_err());
    }

    #[test]
    fn a_quota_is_more_than_nothing() {
        for quota in ["0", "-1", "0.0001"] {
            let arguments: Arguments = serde_json::from_str(&format!(r#"{{"rankers":"any","quota_usd":{quota}}}"#)).expect("the arguments");
            assert!(arguments.quota().expect_err("refused").contains("from 0.001"), "{quota}");
        }
    }
}
