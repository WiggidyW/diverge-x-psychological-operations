//! The tools that write to X.
//!
//! The rules:
//!
//! 1. **The agent writes freely, up to its quota.** Nothing waits for
//!    anyone.
//! 2. **A thing is done to a post once**: one like, one reply, and one
//!    quote or repost, of which either excludes the other. A user is
//!    followed once, and an unfollow frees that. A new post and a
//!    bookmark may be made again.
//! 3. **A repeat is refused before anything is spent**, and before X
//!    is asked anything.
//! 4. **A write is charged its price once, when X takes it.** One X
//!    refuses costs nothing, is said with X's reason, and is not kept
//!    as done.
//! 7. **A reply or a quote X refuses for the conversation's sake is
//!    kept for a person to post**, and is done: see
//!    [`deliver`](crate::deliver). The call answers that it is
//!    queued, and costs nothing.
//! 5. **A write the quota does not cover is refused**, and X is not
//!    asked.
//! 6. **Text is 1 to [`TEXT`] characters.** A text that holds a link
//!    costs what X charges a post "with a URL".

use chrono::{DateTime, Utc};
use reqwest::Method;
use serde_json::{Map, Value, json};
use sqlx::PgPool;

use crate::arguments::Mills;
use crate::credentials::{self, Ready};
use crate::money::{self, BOOKMARK, CREATE, CREATE_WITH_LINK, Hold, INTERACT, UNDO, USER, usd};
use crate::read::{handle, post_id};
use crate::state::State;
use crate::store::failed;
use crate::x::client::{Failure, encoded};
use crate::x::model;
use crate::x::{self, Asked, Kind, calls};

/// How many characters a text may be: rule 6.
pub const TEXT: usize = 280;

/// What is posted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Posting<'a> {
    /// A post of its own.
    New,
    /// A reply to a post.
    Reply(&'a str),
    /// A quote of a post.
    Quote(&'a str),
}

/// What is done to a post.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    /// It is liked.
    Like,
    /// It is reposted.
    Repost,
    /// It is bookmarked.
    Bookmark,
}

/// Whether `text` holds what X would make a link of: an address with
/// its scheme, or a name with a dot in it, as `example.com/page`.
/// Rule 6. It leans to yes, since yes is what costs more.
pub fn has_link(text: &str) -> bool {
    text.split_whitespace().any(|word| {
        let word = word.trim_matches(|c: char| !c.is_alphanumeric() && c != '/');
        if word.contains("://") {
            return true;
        }
        let host = word.split('/').next().unwrap_or(word);
        match host.rsplit_once('.') {
            Some((name, ending)) => !name.is_empty() && name.chars().last().is_some_and(char::is_alphanumeric) && ending.len() >= 2 && ending.chars().all(|c| c.is_ascii_alphabetic()),
            None => false,
        }
    })
}

/// A text to post, checked: rule 6.
fn checked(text: &str) -> Result<&str, Failure> {
    let characters = text.chars().count();
    if text.trim().is_empty() || characters > TEXT {
        return Err(Failure::Broken(format!("`text` is 1 to {TEXT} characters, and this is {characters}")));
    }
    Ok(text)
}

/// Whether `action` was done to `target`: rule 2.
async fn done(instance: &PgPool, action: &str, target: &str) -> Result<bool, String> {
    Ok(sqlx::query("select 1 from x_done where action = $1 and target = $2").bind(action).bind(target).fetch_optional(instance).await.map_err(failed)?.is_some())
}

/// Keep that `action` is done to `target`. Answers whether it was not
/// kept already.
async fn keep(instance: &PgPool, action: &str, target: &str, now: DateTime<Utc>) -> Result<bool, String> {
    Ok(sqlx::query("insert into x_done (action, target, at) values ($1, $2, $3) on conflict do nothing").bind(action).bind(target).bind(now).execute(instance).await.map_err(failed)?.rows_affected() == 1)
}

/// Forget that `action` was done to `target`.
pub async fn forget(instance: &PgPool, action: &str, target: &str) -> Result<(), String> {
    sqlx::query("delete from x_done where action = $1 and target = $2").bind(action).bind(target).execute(instance).await.map_err(failed)?;
    Ok(())
}

/// One write: rules 2 to 5. `once` is what it is kept as done by,
/// where it is done once, with what a repeat is told.
struct Write<'a> {
    call: &'a str,
    price: Mills,
    once: Option<(&'a str, &'a str, String)>,
    method: Method,
    path: String,
    body: Option<Value>,
    /// Whether what X refuses for the conversation's sake is kept as
    /// done all the same: rule 7.
    by_hand: bool,
}

/// Make a write, and answer what X did and what it cost.
async fn write(state: &State, ready: &Ready, write: Write<'_>, now: DateTime<Utc>) -> Result<(Value, Mills), Failure> {
    let instance = state.store.instance(&state.client).await?;
    // Rule 3.
    if let Some((action, target, repeat)) = &write.once
        && done(instance, action, target).await?
    {
        return Err(Failure::Broken(repeat.clone()));
    }
    // Rule 5: held of the quota and taken from the App's balance while X is asked, so that no call at once spends it.
    let hold = money::covered(state, ready, write.price, write.call, now).await?;
    let written = sent(state, ready, &write, &hold, now).await;
    hold.settled().await;
    written
}

/// Ask X to make a write that `hold` covers: rules 3, 4 and 7.
async fn sent(state: &State, ready: &Ready, write: &Write<'_>, hold: &Hold, now: DateTime<Utc>) -> Result<(Value, Mills), Failure> {
    let instance = state.store.instance(&state.client).await?;
    // Kept before X is asked, so that of two at once one is refused.
    if let Some((action, target, repeat)) = &write.once
        && !keep(instance, action, target, now).await?
    {
        return Err(Failure::Broken(repeat.clone()));
    }
    // Rule 4.
    match state.x.send(&ready.account.access_token, write.method.clone(), &write.path, write.body.as_ref()).await {
        Ok(said) => {
            hold.spend(instance, write.call, write.price, now).await?;
            Ok((said, write.price))
        }
        Err(refused) => {
            // Rule 7: what a person is to post stays done.
            if let Some((action, target, _)) = &write.once
                && !(write.by_hand && crate::deliver::reason(&refused).is_some())
            {
                forget(instance, action, target).await?;
            }
            Err(refused)
        }
    }
}

/// What a write answers: `of`, what it cost, and what is left.
async fn answered(state: &State, mut of: Map<String, Value>, cost: Mills, now: DateTime<Utc>) -> Result<Value, Failure> {
    let instance = state.store.instance(&state.client).await?;
    of.insert("cost".to_string(), json!(usd(cost)));
    of.insert("left".to_string(), json!(usd(money::left(instance, state.own()?.quota, now).await?)));
    Ok(Value::Object(of))
}

/// `create_post`, `reply_to_post` and `quote_post`.
pub async fn post(state: &State, posting: Posting<'_>, text: &str, now: DateTime<Utc>) -> Result<Value, Failure> {
    let text = checked(text)?;
    let (call, body, once) = match posting {
        Posting::New => ("create_post", json!({ "text": text }), None),
        Posting::Reply(id) => ("reply_to_post", json!({ "text": text, "reply": { "in_reply_to_tweet_id": post_id(id)? } }), Some(("reply", id, format!("this account replied to post {id} already, and replies to a post once")))),
        Posting::Quote(id) => ("quote_post", json!({ "text": text, "quote_tweet_id": post_id(id)? }), Some(("share", id, format!("this account quoted or reposted post {id} already, and does one of them, once")))),
    };
    let ready = credentials::ready(state, now).await?;
    let price = if has_link(text) { CREATE_WITH_LINK } else { CREATE };
    let by_hand = match posting {
        Posting::New => None,
        Posting::Reply(id) => Some((crate::deliver::Kind::Reply, id)),
        Posting::Quote(id) => Some((crate::deliver::Kind::Quote, id)),
    };
    let written = write(state, &ready, Write { call, price, once, method: Method::POST, path: "/tweets".to_string(), body: Some(body), by_hand: by_hand.is_some() }, now).await;
    let mut of = Map::new();
    let cost = match (written, by_hand) {
        (Ok((said, cost)), _) => {
            of.insert("id".to_string(), said.pointer("/data/id").cloned().unwrap_or(Value::Null));
            cost
        }
        // Rule 7.
        (Err(refused), Some((kind, id))) if crate::deliver::reason(&refused).is_some() => {
            let why = crate::deliver::reason(&refused).unwrap_or_default();
            match crate::deliver::put(state, kind, id, text, why, now).await {
                Ok(place) => {
                    of.insert("queued".to_string(), json!(true));
                    of.insert("write_queue_id".to_string(), json!(place));
                    of.insert("why".to_string(), json!(why));
                    0
                }
                // The queue is full: it is not kept, and so not done.
                Err(full) => {
                    forget(state.store.instance(&state.client).await?, kind.action(), id).await?;
                    return Err(Failure::Broken(full));
                }
            }
        }
        (Err(refused), _) => return Err(refused),
    };
    answered(state, of, cost, now).await
}

/// `like_post`, `repost_post` and `bookmark_post`.
pub async fn act(state: &State, act: Act, id: &str, now: DateTime<Utc>) -> Result<Value, Failure> {
    let id = post_id(id)?;
    let ready = credentials::ready(state, now).await?;
    let me = encoded(&ready.account.user_id);
    let (call, price, at, once, did) = match act {
        Act::Like => ("like_post", INTERACT, "likes", Some(("like", id, format!("this account liked post {id} already"))), "liked"),
        Act::Repost => ("repost_post", INTERACT, "retweets", Some(("share", id, format!("this account quoted or reposted post {id} already, and does one of them, once"))), "reposted"),
        Act::Bookmark => ("bookmark_post", BOOKMARK, "bookmarks", None, "bookmarked"),
    };
    let (_, cost) = write(state, &ready, Write { call, price, once, method: Method::POST, path: format!("/users/{me}/{at}"), body: Some(json!({ "tweet_id": id })), by_hand: false }, now).await?;
    let mut of = Map::new();
    of.insert("post_id".to_string(), json!(id));
    of.insert(did.to_string(), json!(true));
    answered(state, of, cost, now).await
}

/// `follow_user`, or with `undo`, `unfollow_user`.
pub async fn follow(state: &State, given: &str, undo: bool, now: DateTime<Utc>) -> Result<Value, Failure> {
    let handle = handle(given)?;
    // A handle is one whatever its case.
    let target = handle.to_lowercase();
    let call = if undo { "unfollow_user" } else { "follow_user" };
    let instance = state.store.instance(&state.client).await?;
    // Rule 3: before the user is read, which costs.
    if !undo && done(instance, "follow", &target).await? {
        return Err(Failure::Broken(format!("this account follows @{handle} already")));
    }
    let ready = credentials::ready(state, now).await?;
    let looked = x::read(state, &ready, &Asked { call, path: calls::user(&handle), kind: Kind::Users, own: false, age: crate::cache::USUAL, most: USER, hold: None }, now).await?;
    let Some(user) = model::users(&looked.body).into_iter().next() else { return Err(Failure::Broken(format!("X has no user with the handle `{handle}`"))) };
    let me = encoded(&ready.account.user_id);
    let made = if undo {
        Write { call, price: UNDO, once: None, method: Method::DELETE, path: format!("/users/{me}/following/{}", encoded(&user.id)), body: None, by_hand: false }
    } else {
        Write { call, price: INTERACT, once: Some(("follow", &target, format!("this account follows @{handle} already"))), method: Method::POST, path: format!("/users/{me}/following"), body: Some(json!({ "target_user_id": user.id })), by_hand: false }
    };
    let (_, cost) = write(state, &ready, made, now).await?;
    if undo {
        // Rule 2: it may be followed again.
        forget(instance, "follow", &target).await?;
    }
    let mut of = Map::new();
    of.insert("handle".to_string(), json!(user.handle));
    of.insert("following".to_string(), json!(!undo));
    answered(state, of, looked.cost + cost, now).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::credentials::seed;
    use crate::state::{at, block_on, faked};

    #[test]
    fn a_text_that_x_would_link_costs_more() {
        for linked in ["see https://example.com/a", "example.com", "go to x.com/alice now", "(docs.rs/tokio).", "ftp://files"] {
            assert!(has_link(linked), "{linked}");
        }
        for plain in ["no link here", "v1.2 is out", "wait... what", "3.14", "@alice hi", "#eth", "a .hidden thing", "e.g. this"] {
            assert!(!has_link(plain), "{plain}");
        }
        assert!(checked(&"é".repeat(280)).is_ok());
        assert!(checked(&"é".repeat(281)).expect_err("too long").to_string().contains("1 to 280 characters, and this is 281"));
        assert!(checked("  \n").is_err());
    }

    #[test]
    fn the_apps_balance_covers_a_write_first_and_gets_back_what_x_refused() {
        use crate::balance::tests::{has, set};
        block_on(async {
            let Some((state, fake)) = faked("write_balance").await else { return };
            seed(&state, true, Some(at(7200))).await;
            set(&state, 20, at(0)).await;
            // A post costs 0.015, which the balance covers, and is left 0.005.
            fake.answer(201, json!({ "data": { "id": "900" } }));
            assert_eq!(post(&state, Posting::New, "hello", at(1)).await.expect("posted")["cost"], json!(0.015));
            assert_eq!(has(&state).await.mills, 5);
            // A like costs 0.015, which it does not cover: X is not asked, and the post may be liked later.
            let refused = act(&state, Act::Like, "10", at(2)).await.expect_err("short").to_string();
            assert!(refused.contains("the X App's credit balance does not cover this: `like_post` could cost 0.015 US dollars, and the balance is 0.005"), "{refused}");
            assert_eq!((fake.count(), has(&state).await.mills, state.holds.held()), (1, 5, 0));
            // What X refuses costs nothing: what was taken for it is put back.
            set(&state, 100, at(2)).await;
            fake.answer(403, json!({ "title": "Forbidden", "detail": "You are not permitted to perform this action." }));
            assert!(act(&state, Act::Like, "10", at(3)).await.expect_err("refused").to_string().contains("status 403"));
            assert_eq!(has(&state).await.mills, 100);
            fake.answer(200, json!({ "data": { "liked": true } }));
            act(&state, Act::Like, "10", at(4)).await.expect("liked");
            assert_eq!((has(&state).await.mills, fake.count()), (85, 3));
        });
    }

    #[test]
    fn the_agent_writes_once_and_is_charged_when_x_takes_it() {
        block_on(async {
            let Some((state, fake)) = faked("write").await else { return };
            seed(&state, true, Some(at(7200))).await;
            // Rule 1 and 4.
            fake.answer(201, json!({ "data": { "id": "900", "text": "hello" } }));
            assert_eq!(post(&state, Posting::New, "hello", at(0)).await.expect("posted"), json!({ "id": "900", "cost": 0.015, "left": 0.985 }));
            // Rule 6: a link costs what X charges one.
            fake.answer(201, json!({ "data": { "id": "901" } }));
            assert_eq!(post(&state, Posting::Reply("10"), "see example.com", at(1)).await.expect("replied"), json!({ "id": "901", "cost": 0.2, "left": 0.785 }));
            // Rules 2 and 3: a second reply is refused, and X is not asked.
            assert!(post(&state, Posting::Reply("10"), "again", at(2)).await.expect_err("once").to_string().contains("replied to post 10 already"));
            // A quote and a repost exclude each other.
            fake.answer(201, json!({ "data": { "id": "902" } }));
            post(&state, Posting::Quote("10"), "well said", at(3)).await.expect("quoted");
            assert!(act(&state, Act::Repost, "10", at(4)).await.expect_err("once").to_string().contains("quoted or reposted post 10 already"));
            fake.answer(200, json!({ "data": { "retweeted": true } }));
            assert_eq!(act(&state, Act::Repost, "11", at(5)).await.expect("reposted"), json!({ "post_id": "11", "reposted": true, "cost": 0.015, "left": 0.755 }));
            assert!(post(&state, Posting::Quote("11"), "too late", at(6)).await.is_err());
            // A like, once; a bookmark, as often as asked.
            fake.answer(200, json!({ "data": { "liked": true } }));
            act(&state, Act::Like, "10", at(7)).await.expect("liked");
            assert!(act(&state, Act::Like, "10", at(8)).await.expect_err("once").to_string().contains("liked post 10 already"));
            for _ in 0..2 {
                fake.answer(200, json!({ "data": { "bookmarked": true } }));
                assert_eq!(act(&state, Act::Bookmark, "10", at(9)).await.expect("bookmarked")["cost"], json!(0.005));
            }
            let asked = fake.asked.lock().expect("the fake").clone();
            assert_eq!(fake.calls(), ["POST /tweets", "POST /tweets", "POST /tweets", "POST /users/100/retweets", "POST /users/100/likes", "POST /users/100/bookmarks", "POST /users/100/bookmarks"]);
            assert_eq!(asked.iter().take(4).map(|asked| asked.body.as_str()).collect::<Vec<_>>(), [r#"{"text":"hello"}"#, r#"{"text":"see example.com","reply":{"in_reply_to_tweet_id":"10"}}"#, r#"{"text":"well said","quote_tweet_id":"10"}"#, r#"{"tweet_id":"11"}"#]);
        });
    }

    #[test]
    fn a_write_x_refuses_costs_nothing_and_may_be_tried_again() {
        block_on(async {
            let Some((state, fake)) = faked("write_refused").await else { return };
            seed(&state, true, Some(at(7200))).await;
            // Rule 4.
            fake.answer(403, json!({ "title": "Forbidden", "detail": "You are not allowed to create a Tweet with duplicate content." }));
            let refused = post(&state, Posting::Reply("10"), "hello", at(0)).await.expect_err("refused").to_string();
            assert_eq!(refused, "X refused, with status 403: Forbidden: You are not allowed to create a Tweet with duplicate content.");
            let instance = state.store.instance(&state.client).await.expect("the database");
            assert_eq!(money::spent(instance, at(0)).await, Ok(0));
            fake.answer(201, json!({ "data": { "id": "901" } }));
            assert_eq!(post(&state, Posting::Reply("10"), "hello", at(1)).await.expect("replied")["cost"], json!(0.015));
            // Rule 5: 0.985 is left, and five posts with links would cost a dollar.
            for second in 2..6 {
                fake.answer(201, json!({ "data": { "id": "9" } }));
                post(&state, Posting::New, "x.com/a", at(second)).await.expect("posted");
            }
            let asked = fake.count();
            assert!(post(&state, Posting::New, "x.com/a", at(6)).await.expect_err("too much").to_string().contains("`create_post` could cost 0.2 US dollars, and 0.185 is left"));
            // What is left still covers one without a link, and what is not text is refused first.
            assert!(post(&state, Posting::New, "", at(6)).await.is_err());
            assert!(act(&state, Act::Like, "not-an-id", at(6)).await.is_err());
            assert_eq!(fake.count(), asked);
        });
    }

    #[test]
    fn a_user_is_followed_once_until_it_is_unfollowed() {
        block_on(async {
            let Some((state, fake)) = faked("write_follow").await else { return };
            seed(&state, true, Some(at(7200))).await;
            fake.answer(200, json!({ "data": { "id": "7", "username": "Bob" } }));
            fake.answer(200, json!({ "data": { "following": true } }));
            // The user is read, which costs, and then followed.
            assert_eq!(follow(&state, "@Bob", false, at(0)).await.expect("followed"), json!({ "handle": "Bob", "following": true, "cost": 0.025, "left": 0.975 }));
            // Rule 3: whatever its case, and before anything is asked.
            assert!(follow(&state, "bob", false, at(1)).await.expect_err("once").to_string().contains("follows @bob already"));
            assert_eq!(fake.count(), 2);
            // Unfollowed, with the user from the cache, it may be followed again.
            fake.answer(200, json!({ "data": { "following": false } }));
            assert_eq!(follow(&state, "bob", true, at(2)).await.expect("unfollowed"), json!({ "handle": "Bob", "following": false, "cost": 0.01, "left": 0.965 }));
            fake.answer(200, json!({ "data": { "following": true } }));
            assert_eq!(follow(&state, "BOB", false, at(3)).await.expect("followed")["cost"], json!(0.015));
            assert_eq!(fake.calls()[1..], ["POST /users/100/following", "DELETE /users/100/following/7", "POST /users/100/following"]);
            assert_eq!(fake.asked.lock().expect("the fake")[1].body, r#"{"target_user_id":"7"}"#);
        });
    }
}
