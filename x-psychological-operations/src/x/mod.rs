//! X, as the tool reads it and writes to it.
//!
//! A read goes through [`read`], which is the one place the cache, the
//! quota and what X charges meet:
//!
//! 1. **Answered from the cache where it can be.** That costs nothing,
//!    and nothing is asked of X.
//! 2. **Otherwise held of the quota first**: the most it could cost,
//!    for as long as it takes. A read that what is left would not
//!    cover is refused, and X is not asked. A read that is a part of
//!    a call which holds for all its reads is covered by that hold.
//! 3. **Then asked of X, charged, and kept.** What it cost is what X
//!    charges for the posts and users it gave back, that X had not
//!    charged the App for already that day.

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
    /// Posts, and their authors beside them.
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
    /// Whether the answer depends on which account asks.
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

/// The ids of the posts and of the users in what X answered a read of
/// `kind`.
pub fn given(body: &Value, kind: Kind) -> (Vec<String>, Vec<String>) {
    let ids = |of: Option<&Value>| -> Vec<String> {
        let id = |item: &Value| item.get("id").and_then(Value::as_str).map(str::to_string);
        match of {
            Some(Value::Array(items)) => items.iter().filter_map(id).collect(),
            Some(item @ Value::Object(_)) => id(item).into_iter().collect(),
            _ => Vec::new(),
        }
    };
    let beside = ids(body.pointer("/includes/users"));
    match kind {
        Kind::Posts => (ids(body.get("data")), beside),
        Kind::Users => (Vec::new(), ids(body.get("data")).into_iter().chain(beside).collect()),
    }
}

/// Make a read, at `now`: rules 1 to 3.
pub async fn read(state: &State, ready: &Ready, asked: &Asked<'_>, now: DateTime<Utc>) -> Result<Got, Failure> {
    let image = state.store.image(&state.client).await?;
    let instance = state.store.instance(&state.client).await?;
    let key = cache::key(&asked.path, asked.own.then_some(ready.account.user_id.as_str()));
    // Rule 1.
    if let Some((body, fetched)) = cache::get(image, &key, asked.age, now).await? {
        return Ok(Got { body, cached: true, fetched, cost: 0 });
    }
    // Rule 2.
    let own;
    let hold = match asked.hold {
        Some(hold) => {
            hold.covers(asked.most, asked.call)?;
            hold
        }
        None => {
            own = state.holds.take(instance, state.own()?.quota, asked.most, asked.call, now).await?;
            &own
        }
    };
    // Rule 3.
    let body = state.x.get(&ready.account.access_token, &asked.path).await?;
    let (posts, users) = given(&body, asked.kind);
    let cost = money::charge(image, &ready.app.client_id, &posts, &users, now).await?;
    hold.spend(instance, asked.call, cost, now).await?;
    if cache::keepable(&body, asked.kind == Kind::Posts) {
        cache::put(image, &key, &body, cache::BUDGET, now).await?;
        money::forget(image, now).await?;
    }
    Ok(Got { body, cached: false, fetched: now, cost })
}
