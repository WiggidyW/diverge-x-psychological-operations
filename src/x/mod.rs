//! X, as the tool reads it and writes to it.
//!
//! A read goes through [`read`], which is the one place the cache, the
//! quota and what X charges meet:
//!
//! 1. **Answered from the cache where it can be.** That costs nothing,
//!    and nothing is asked of X.
//! 2. **Otherwise covered first**: the most it could cost is held of
//!    the quota and taken from the App's balance, for as long as it
//!    takes. A read that either would not cover is refused, and X is
//!    not asked. A read that is a part of a call which holds for all
//!    its reads is covered by that hold.
//! 3. **Then asked of X, charged, and kept.** What it cost is what X
//!    gave back, each at its price: see [`cost`].

pub mod calls;
pub mod client;
pub mod model;

use chrono::{DateTime, Utc};
use serde_json::Value;

use crate::arguments::Mills;
use crate::credentials::Ready;
use crate::state::State;
use crate::money::Hold;
use crate::{cache, money};

use self::client::Failure;

/// What a read gives back, which is what X charges for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Posts, and their pictures and videos beside them where those
    /// were asked for.
    Posts,
    /// Users.
    Users,
}

/// A read to make.
#[derive(Clone)]
pub struct Asked<'a> {
    /// The tool that reads, for the count of what was spent.
    pub call: &'a str,
    /// What is read: a path of X's API, with its query.
    pub path: String,
    /// What it gives back.
    pub kind: Kind,
    /// Whether the answer is kept for the account that asks alone:
    /// one that depends on who asks, or may hold what only some may
    /// see.
    pub own: bool,
    /// How old, in seconds, an answer from the cache may be.
    pub age: u64,
    /// The most the read could cost.
    pub most: Mills,
    /// What the call it is a part of holds of the quota, where that
    /// call holds for all its reads together. A read of no such call
    /// holds for itself.
    pub hold: Option<&'a Hold>,
}

/// What a read gave.
#[derive(Debug, Clone, PartialEq)]
pub struct Got {
    /// What X answered.
    pub body: Value,
    /// Whether it came from the cache.
    pub cached: bool,
    /// When X answered it.
    pub fetched: DateTime<Utc>,
    /// What it cost.
    pub cost: Mills,
}

/// What X charges for what it answered a read of `kind`: each post,
/// each user, and each picture or video beside a post, at its price.
/// A user beside a post is counted too, though none is asked for.
pub fn cost(body: &Value, kind: Kind) -> Mills {
    let count = |of: Option<&Value>| -> Mills {
        match of {
            Some(Value::Array(items)) => Mills::try_from(items.len()).unwrap_or(Mills::MAX),
            Some(Value::Object(_)) => 1,
            _ => 0,
        }
    };
    let (given, beside, media) = (count(body.get("data")), count(body.pointer("/includes/users")), count(body.pointer("/includes/media")));
    let each = match kind {
        Kind::Posts => money::POST,
        Kind::Users => money::USER,
    };
    given.saturating_mul(each).saturating_add(beside.saturating_mul(money::USER)).saturating_add(media.saturating_mul(money::MEDIA))
}

/// Make a read, at `now`: rules 1 to 3.
pub async fn read(state: &State, ready: &Ready, asked: &Asked<'_>, now: DateTime<Utc>) -> Result<Got, Failure> {
    let image = state.store.image(&state.client).await?;
    let key = cache::key(&asked.path, asked.own.then_some(ready.account.user_id.as_str()));
    // Rule 1.
    if let Some((body, fetched)) = cache::get(image, &key, asked.age, now).await? {
        return Ok(Got { body, cached: true, fetched, cost: 0 });
    }
    // Rule 2.
    match asked.hold {
        Some(hold) => {
            hold.covers(asked.most, asked.call)?;
            answered(state, ready, asked, hold, &key, now).await
        }
        None => {
            let own = money::covered(state, ready, asked.most, asked.call, now).await?;
            let got = answered(state, ready, asked, &own, &key, now).await;
            own.settled().await;
            got
        }
    }
}

/// Ask X what `asked` reads, paid for from `hold`, and keep the
/// answer under `key`: rule 3.
async fn answered(state: &State, ready: &Ready, asked: &Asked<'_>, hold: &Hold, key: &[u8], now: DateTime<Utc>) -> Result<Got, Failure> {
    let image = state.store.image(&state.client).await?;
    let instance = state.store.instance(&state.client).await?;
    let body = state.x.get(&ready.account.access_token, &asked.path).await?;
    let cost = cost(&body, asked.kind);
    hold.spend(instance, asked.call, cost, now).await?;
    if cache::keepable(&body) {
        cache::put(image, key, &body, cache::BUDGET, now).await?;
    }
    Ok(Got { body, cached: false, fetched: now, cost })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_read_costs_what_x_gave_back() {
        let posts = json!({ "data": [{ "id": "1" }, { "id": "2" }], "includes": { "media": [{ "media_key": "3_1" }, { "media_key": "3_2" }, { "media_key": "7_3" }] } });
        assert_eq!(cost(&posts, Kind::Posts), 2 * money::POST + 3 * money::MEDIA);
        assert_eq!(cost(&json!({ "data": { "id": "1" } }), Kind::Posts), money::POST);
        assert_eq!(cost(&json!({ "data": [{ "id": "7" }, { "id": "8" }, { "id": "9" }] }), Kind::Users), 3 * money::USER);
        // A user beside a post, which is not asked for, is counted where X gives one.
        assert_eq!(cost(&json!({ "data": [{ "id": "1" }], "includes": { "users": [{ "id": "7" }] } }), Kind::Posts), money::POST + money::USER);
        // Nothing given costs nothing.
        assert_eq!((cost(&json!({ "meta": { "result_count": 0 } }), Kind::Posts), cost(&json!({ "errors": [{ "title": "Not Found Error" }] }), Kind::Users)), (0, 0));
    }
}
