//! What X answered, kept, so the same read need not be asked again.
//!
//! The cache is in the image's database, so every tool of the image
//! shares it: what one agent's tool read is what another's is
//! answered, for the same call.
//!
//! The rules:
//!
//! 1. **An entry is the whole of what X answered one address**: its
//!    path and its query. Every call of one endpoint asks the same
//!    fields, so whoever asks shares the entry.
//! 2. **An answer that depends on who asks is kept for that account
//!    alone.** The account's id is then part of the key.
//! 3. **An entry is served only while it is young enough for the
//!    call**, and never past [`LONGEST`].
//! 4. **Not kept:** an answer with nothing in it, an answer over
//!    [`ENTRY`] bytes, and an answer that holds a post of a protected
//!    account, which only that account's followers may see.
//! 5. **The cache is cleaned when it is written to**, which is the
//!    only time it grows: every entry older than [`LONGEST`] is
//!    deleted, and then the oldest, until the answers kept are
//!    [`BUDGET`] bytes at most.

use chrono::{DateTime, TimeDelta, Utc};
use serde_json::Value;
use sha2::{Digest as _, Sha256};
use sqlx::{PgPool, Row as _};

use crate::store::failed;

/// How old, in seconds, an entry may be where a call does not say.
pub const USUAL: u64 = 900;

/// How old, in seconds, an entry may be at most: rules 3 and 5.
pub const LONGEST: u64 = 86_400;

/// How many bytes of answers are kept at most: rule 5.
pub const BUDGET: i64 = 1024 * 1024 * 1024;

/// How many bytes one answer may be to be kept: rule 4.
pub const ENTRY: usize = 1024 * 1024;

/// How old an entry may be for a call that asks `max_age_seconds`.
pub fn age(max_age_seconds: Option<u64>) -> Result<u64, String> {
    match max_age_seconds.unwrap_or(USUAL) {
        seconds if seconds > LONGEST => Err(format!("`max_age_seconds` is {LONGEST} at most, a day, and {seconds} was asked for: nothing older is kept")),
        seconds => Ok(seconds),
    }
}

/// What an entry is kept under: rules 1 and 2.
pub fn key(path: &str, account: Option<&str>) -> Vec<u8> {
    let mut hash = Sha256::new();
    hash.update(b"GET\0");
    hash.update(path.as_bytes());
    if let Some(account) = account {
        hash.update(b"\0as\0");
        hash.update(account.as_bytes());
    }
    hash.finalize().to_vec()
}

/// Whether a user X gave says it is protected.
fn protected(user: &Value) -> bool {
    user.get("protected").and_then(Value::as_bool) == Some(true)
}

/// Whether what X answered is kept: rule 4, save for its size.
/// `posts` says the answer is of posts, whose authors come beside
/// them.
pub fn keepable(body: &Value, posts: bool) -> bool {
    let nothing = match body.get("data") {
        None | Some(Value::Null) => true,
        Some(Value::Array(items)) => items.is_empty(),
        Some(_) => false,
    };
    let hidden = posts && body.pointer("/includes/users").and_then(Value::as_array).is_some_and(|users| users.iter().any(protected));
    !nothing && !hidden
}

/// What is kept under `key`, and when it was fetched, where it is no
/// older than `seconds` at `now`: rule 3.
pub async fn get(image: &PgPool, key: &[u8], seconds: u64, now: DateTime<Utc>) -> Result<Option<(Value, DateTime<Utc>)>, String> {
    let seconds = i64::try_from(seconds.min(LONGEST)).unwrap_or(0);
    if seconds == 0 {
        return Ok(None);
    }
    let row = sqlx::query("select body, fetched from x_cache where key = $1 and fetched >= $2").bind(key).bind(now - TimeDelta::seconds(seconds)).fetch_optional(image).await.map_err(failed)?;
    let Some(row) = row else { return Ok(None) };
    let body: Vec<u8> = row.try_get("body").map_err(failed)?;
    // An entry that cannot be read is no entry.
    Ok(serde_json::from_slice(&body).ok().map(|body| (body, row.try_get("fetched").unwrap_or(now))))
}

/// Delete what is too old at `now`, and then the oldest until what is
/// kept is `budget` bytes at most: rule 5.
pub async fn clean(image: &PgPool, budget: i64, now: DateTime<Utc>) -> Result<(), String> {
    sqlx::query("delete from x_cache where fetched < $1").bind(now - TimeDelta::seconds(i64::try_from(LONGEST).unwrap_or(i64::MAX))).execute(image).await.map_err(failed)?;
    // The newest are kept, for as long as their sizes sum to the budget.
    sqlx::query("delete from x_cache where key in (select key from (select key, sum(octet_length(body)) over (order by fetched desc, key) as kept from x_cache) as sized where kept > $1)").bind(budget).execute(image).await.map_err(failed)?;
    Ok(())
}

/// Keep `body` under `key`, as fetched at `now`, where it is small
/// enough, and clean the cache: rules 4 and 5. Answers whether it was
/// kept.
pub async fn put(image: &PgPool, key: &[u8], body: &Value, budget: i64, now: DateTime<Utc>) -> Result<bool, String> {
    let bytes = body.to_string().into_bytes();
    if bytes.len() > ENTRY {
        return Ok(false);
    }
    sqlx::query("insert into x_cache (key, body, fetched) values ($1, $2, $3) on conflict (key) do update set body = excluded.body, fetched = excluded.fetched").bind(key).bind(&bytes).bind(now).execute(image).await.map_err(failed)?;
    clean(image, budget, now).await?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::state::{at, block_on, faked};

    #[test]
    fn a_call_says_how_old_an_answer_it_takes() {
        assert_eq!((age(None), age(Some(0)), age(Some(86_400))), (Ok(900), Ok(0), Ok(86_400)));
        assert!(age(Some(86_401)).expect_err("too old").contains("86400 at most"));
    }

    #[test]
    fn an_entry_is_kept_by_what_was_asked_and_for_whom() {
        assert_eq!(key("/tweets/1?a=b", None), key("/tweets/1?a=b", None));
        assert_ne!(key("/tweets/1?a=b", None), key("/tweets/1?a=c", None));
        // Rule 2.
        assert_ne!(key("/users/me", Some("100")), key("/users/me", Some("200")));
        assert_ne!(key("/users/me", Some("100")), key("/users/me", None));
        assert_eq!(key("/users/me", None).len(), 32);
    }

    #[test]
    fn an_empty_answer_and_a_protected_post_are_not_kept() {
        let author = |protected: bool| json!({ "users": [{ "id": "7", "username": "bob", "protected": protected }] });
        assert!(keepable(&json!({ "data": { "id": "1" }, "includes": author(false) }), true));
        assert!(keepable(&json!({ "data": [{ "id": "1" }] }), true));
        // Rule 4.
        assert!(!keepable(&json!({ "data": [{ "id": "1" }], "includes": author(true) }), true));
        assert!(!keepable(&json!({ "data": [], "meta": { "result_count": 0 } }), true));
        assert!(!keepable(&json!({ "meta": { "result_count": 0 } }), true));
        assert!(!keepable(&json!({ "errors": [{ "title": "Not Found Error" }] }), false));
        // A protected user is still a user anyone may read of.
        assert!(keepable(&json!({ "data": { "id": "7", "protected": true } }), false));
    }

    #[test]
    fn the_cache_serves_what_is_young_enough_and_is_cleaned_as_it_grows() {
        block_on(async {
            let Some((state, _fake)) = faked("cache").await else { return };
            let image = state.store.image(&state.client).await.expect("the database");
            let (a, b, c) = (key("/a", None), key("/b", None), key("/c", None));
            let body = |text: &str| json!({ "data": { "text": text } });
            assert_eq!(put(image, &a, &body("first"), BUDGET, at(0)).await, Ok(true));
            // Rule 3.
            assert_eq!(get(image, &a, 900, at(900)).await, Ok(Some((body("first"), at(0)))));
            assert_eq!((get(image, &a, 900, at(901)).await, get(image, &a, 0, at(1)).await, get(image, &b, 900, at(1)).await), (Ok(None), Ok(None), Ok(None)));
            // A day is the most, whatever is asked.
            assert_eq!(get(image, &a, 1_000_000, at(86_401)).await, Ok(None));
            // Kept again, it is the newer one.
            assert_eq!(put(image, &a, &body("second"), BUDGET, at(100)).await, Ok(true));
            assert_eq!(get(image, &a, 900, at(100)).await, Ok(Some((body("second"), at(100)))));
            // Rule 4: too large is not kept.
            assert_eq!(put(image, &b, &json!({ "data": "x".repeat(ENTRY) }), BUDGET, at(100)).await, Ok(false));
            // Rule 5: what is older than a day goes when the cache is next written to.
            assert_eq!(put(image, &b, &body("later"), BUDGET, at(100 + 86_401)).await, Ok(true));
            let kept = |image: &PgPool| {
                let image = image.clone();
                async move { sqlx::query("select count(*) as kept from x_cache").fetch_one(&image).await.expect("counted").try_get::<i64, _>("kept").expect("a number") }
            };
            assert_eq!(kept(image).await, 1);
            // Rule 5: past the budget, the oldest go. Each of these is 30 bytes.
            let t = 200_000;
            for (key, seconds) in [(&a, 0), (&b, 1), (&c, 2)] {
                put(image, key, &body("0123456789"), 70, at(t + seconds)).await.expect("kept");
            }
            assert_eq!(kept(image).await, 2);
            assert_eq!((get(image, &a, 900, at(t + 2)).await, get(image, &c, 900, at(t + 2)).await.map(|entry| entry.is_some())), (Ok(None), Ok(true)));
        });
    }
}
