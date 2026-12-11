//! The tools that read X, and the tool's status.
//!
//! The rules:
//!
//! 1. **Every read is one or two reads of X's API**, each made through
//!    [`x::read`]: answered from the cache where it can be, and
//!    otherwise checked against the quota, asked, charged and kept.
//! 2. **Every answer states `cost`**, what the call did cost, and
//!    `left`, what is left of the quota; and of its main read, whether
//!    it was `cached` and when it was `fetched`.
//! 3. **A list is asked `count` at a time**: 20 where absent, 100 at
//!    most, and no fewer than X takes for that list. It answers `next`
//!    where there is a page after, which `after` asks for.
//! 4. **A user is named by its handle**, with or without its `@`, and
//!    read first where X wants its id: a read as any other.

use base64::Engine as _;
use chrono::{DateTime, SecondsFormat, Utc};
use rmcp::model::{ContentBlock, ResourceContents};
use serde_json::{Map, Value, json};

use crate::arguments::Mills;
use crate::credentials::{self, Ready};
use crate::money::{self, Hold, POST, USER, usd};
use crate::state::State;
use crate::x::client::Failure;
use crate::x::model::{self, Post, User};
use crate::x::{self, Asked, Got, Kind, calls};

/// How many a list answers where `count` is absent: rule 3.
pub const COUNT: u64 = 20;

/// How many a list answers at most: rule 3.
pub const MOST: u64 = 100;

/// A list of posts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Posts<'a> {
    /// X's recent search, for a query.
    Search(&'a str),
    /// The conversation of a post, which its replies are among.
    Replies(&'a str),
    /// The posts that mention the account.
    Mentions,
    /// The account's home timeline.
    Timeline,
    /// The account's bookmarks.
    Bookmarks,
}

impl Posts<'_> {
    /// The fewest X takes as a page of this list.
    pub fn least(self) -> u64 {
        match self {
            Posts::Search(_) | Posts::Replies(_) => 10,
            Posts::Mentions => 5,
            Posts::Timeline | Posts::Bookmarks => 1,
        }
    }
}

/// A time, as it is said.
pub fn said(time: DateTime<Utc>) -> String {
    time.to_rfc3339_opts(SecondsFormat::Secs, true)
}

/// A handle, without its `@`: rule 4. What is no handle is refused.
pub fn handle(given: &str) -> Result<String, Failure> {
    let handle = given.trim().trim_start_matches('@');
    if handle.is_empty() || handle.len() > 15 || !handle.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'_') {
        return Err(Failure::Broken(format!("`{given}` is no handle: one is 1 to 15 letters, digits and underscores, with or without its `@`")));
    }
    Ok(handle.to_string())
}

/// A post's id. What is no id is refused.
pub fn post_id(given: &str) -> Result<&str, Failure> {
    if given.is_empty() || given.len() > 20 || !given.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(Failure::Broken(format!("`{given}` is no post's id: one is digits, as `get_post` and every list state it")));
    }
    Ok(given)
}

/// How many of a list are asked for: rule 3.
pub fn counted(count: Option<u64>, least: u64) -> Result<u64, Failure> {
    match count.unwrap_or(COUNT.max(least)) {
        count if count > MOST => Err(Failure::Broken(format!("`count` is {MOST} at most, and {count} was asked for"))),
        count if count < least => Err(Failure::Broken(format!("`count` is {least} at least for this list, which is the fewest X gives a page of, and {count} was asked for"))),
        count => Ok(count),
    }
}

/// What a tool that read X answers: `of`, and rule 2. `got` is its
/// main read, and `cost` what every read of it cost together.
async fn answered(state: &State, mut of: Map<String, Value>, got: &Got, cost: Mills, now: DateTime<Utc>) -> Result<Value, Failure> {
    let instance = state.store.instance(&state.client).await?;
    of.insert("cost".to_string(), json!(usd(cost)));
    of.insert("left".to_string(), json!(usd(money::left(instance, state.own()?.quota, now).await?)));
    of.insert("cached".to_string(), json!(got.cached));
    of.insert("fetched".to_string(), json!(said(got.fetched)));
    Ok(Value::Object(of))
}

/// A value's members.
fn members(of: Value) -> Map<String, Value> {
    match of {
        Value::Object(members) => members,
        _ => Map::new(),
    }
}

/// The user of a handle, and the read it was: rule 4.
async fn user(state: &State, ready: &Ready, call: &str, given: &str, age: u64, now: DateTime<Utc>) -> Result<(User, Got), Failure> {
    let handle = handle(given)?;
    let got = x::read(state, ready, &Asked { call, path: calls::user(&handle), kind: Kind::Users, own: false, age, most: USER, hold: None }, now).await?;
    match model::users(&got.body).into_iter().next() {
        Some(user) => Ok((user, got)),
        None => Err(Failure::Broken(format!("X has no user with the handle `{handle}`"))),
    }
}

/// One post, and the read it was.
async fn post(state: &State, ready: &Ready, call: &str, id: &str, age: u64, now: DateTime<Utc>) -> Result<(Post, Got), Failure> {
    let id = post_id(id)?;
    let got = x::read(state, ready, &Asked { call, path: calls::post(id), kind: Kind::Posts, own: false, age, most: POST + USER, hold: None }, now).await?;
    match model::posts(&got.body).into_iter().next() {
        Some(post) => Ok((post, got)),
        None => Err(Failure::Broken(format!("X has no post {id}, or does not show it to this account"))),
    }
}

/// Which page of a list is asked for.
#[derive(Clone, Copy)]
pub struct Paging<'a> {
    /// How many X is asked for, checked by whoever asks.
    pub count: u64,
    /// The `next` of the page before.
    pub after: Option<&'a str>,
    /// How old, in seconds, an answer from the cache may be.
    pub age: u64,
    /// What the call holds of the quota for all its pages together,
    /// where it does: see [`Asked`].
    pub hold: Option<&'a Hold>,
}

/// A page of a list of posts, what asks for the next, and the read it
/// was: rules 1 and 3.
pub async fn page(state: &State, ready: &Ready, call: &str, list: Posts<'_>, paging: Paging<'_>, now: DateTime<Utc>) -> Result<(Vec<Post>, Option<String>, Got), Failure> {
    let Paging { count, after, age, hold } = paging;
    let me = ready.account.user_id.as_str();
    let path = match list {
        Posts::Search(query) => calls::search(query, count, after),
        Posts::Replies(id) => calls::search(&format!("conversation_id:{id}"), count, after),
        Posts::Mentions => calls::mentions(me, count, after),
        Posts::Timeline => calls::timeline(me, count, after),
        Posts::Bookmarks => calls::bookmarks(me, count, after),
    };
    let most = Mills::try_from(count).unwrap_or(Mills::MAX).saturating_mul(POST + USER);
    let got = x::read(state, ready, &Asked { call, path, kind: Kind::Posts, own: false, age, most, hold }, now).await?;
    let mut posts = model::posts(&got.body);
    if let Posts::Replies(id) = list {
        posts.retain(|post| post.in_reply_to.as_deref() == Some(id));
    }
    Ok((posts, model::next(&got.body), got))
}

/// Several posts, by their ids, 100 at most, in the order of the ids,
/// and the read it was. One X does not have, or does not show this
/// account, is not among them.
pub async fn batch(state: &State, ready: &Ready, call: &str, ids: &[&str], age: u64, hold: Option<&Hold>, now: DateTime<Utc>) -> Result<(Vec<Post>, Got), Failure> {
    let most = Mills::try_from(ids.len()).unwrap_or(Mills::MAX).saturating_mul(POST + USER);
    let got = x::read(state, ready, &Asked { call, path: calls::posts(ids), kind: Kind::Posts, own: false, age, most, hold }, now).await?;
    let mut posts = model::posts(&got.body);
    posts.sort_by_key(|post| ids.iter().position(|id| *id == post.id));
    Ok((posts, got))
}

/// `get_me`.
pub async fn get_me(state: &State, age: u64, now: DateTime<Utc>) -> Result<Value, Failure> {
    let ready = credentials::ready(state, now).await?;
    let got = x::read(state, &ready, &Asked { call: "get_me", path: calls::me(), kind: Kind::Users, own: true, age, most: USER, hold: None }, now).await?;
    let Some(me) = model::users(&got.body).into_iter().next() else { return Err(Failure::Broken("X did not say which account this is".to_string())) };
    answered(state, members(json!(me)), &got, got.cost, now).await
}

/// `get_post`.
pub async fn get_post(state: &State, id: &str, age: u64, now: DateTime<Utc>) -> Result<Value, Failure> {
    post_id(id)?;
    let ready = credentials::ready(state, now).await?;
    let (post, got) = post(state, &ready, "get_post", id, age, now).await?;
    answered(state, members(json!(post)), &got, got.cost, now).await
}

/// `search_posts`, `list_replies`, `list_mentions`, `list_timeline`
/// and `list_bookmarks`, each named by `call`.
pub async fn list_posts(state: &State, call: &str, list: Posts<'_>, count: Option<u64>, after: Option<&str>, age: u64, now: DateTime<Utc>) -> Result<Value, Failure> {
    let count = counted(count, list.least())?;
    if let Posts::Replies(id) = list {
        post_id(id)?;
    }
    let ready = credentials::ready(state, now).await?;
    let (posts, next, got) = page(state, &ready, call, list, Paging { count, after, age, hold: None }, now).await?;
    let mut of = Map::new();
    of.insert("posts".to_string(), json!(posts));
    if let Some(next) = next {
        of.insert("next".to_string(), json!(next));
    }
    answered(state, of, &got, got.cost, now).await
}

/// `get_user`.
pub async fn get_user(state: &State, given: &str, age: u64, now: DateTime<Utc>) -> Result<Value, Failure> {
    handle(given)?;
    let ready = credentials::ready(state, now).await?;
    let (user, got) = user(state, &ready, "get_user", given, age, now).await?;
    answered(state, members(json!(user)), &got, got.cost, now).await
}

/// `list_following`, or with `followers`, `list_followers`.
pub async fn list_users(state: &State, followers: bool, given: &str, count: Option<u64>, after: Option<&str>, age: u64, now: DateTime<Utc>) -> Result<Value, Failure> {
    let count = counted(count, 1)?;
    handle(given)?;
    let call = if followers { "list_followers" } else { "list_following" };
    let ready = credentials::ready(state, now).await?;
    // Rule 4.
    let (of_user, looked) = user(state, &ready, call, given, age, now).await?;
    let path = if followers { calls::followers(&of_user.id, count, after) } else { calls::following(&of_user.id, count, after) };
    let most = Mills::try_from(count).unwrap_or(Mills::MAX).saturating_mul(USER);
    let got = x::read(state, &ready, &Asked { call, path, kind: Kind::Users, own: false, age, most, hold: None }, now).await?;
    let mut of = Map::new();
    of.insert("of".to_string(), json!(of_user.handle));
    of.insert("users".to_string(), json!(model::users(&got.body)));
    if let Some(next) = model::next(&got.body) {
        of.insert("next".to_string(), json!(next));
    }
    answered(state, of, &got, looked.cost + got.cost, now).await
}

/// `open_attachment`: a picture or a video of a post, as content. The
/// first block says of it; the second is it.
pub async fn open_attachment(state: &State, id: &str, url: &str, age: u64, now: DateTime<Utc>) -> Result<Vec<ContentBlock>, Failure> {
    post_id(id)?;
    let ready = credentials::ready(state, now).await?;
    let (post, got) = post(state, &ready, "open_attachment", id, age, now).await?;
    // Only an address the post itself has is fetched.
    let Some(media) = post.media.iter().find(|media| media.url == url || media.preview.as_deref() == Some(url)) else {
        return Err(Failure::Broken(format!("post {id} has no picture or video at `{url}`: `get_post` states the addresses it has")));
    };
    let (bytes, kind) = state.x.fetch(url).await?;
    let picture = media.r#type == "photo" || media.preview.as_deref() == Some(url);
    let kind = kind.filter(|kind| kind.contains('/')).unwrap_or_else(|| if picture { "image/jpeg" } else { "video/mp4" }.to_string());
    let of = answered(state, members(json!({ "post_id": id, "url": url, "type": kind, "bytes": bytes.len() })), &got, got.cost, now).await?;
    let data = base64::engine::general_purpose::STANDARD.encode(&bytes);
    let it = if kind.starts_with("image/") { ContentBlock::image(data, kind) } else { ContentBlock::resource(ResourceContents::blob(data, url).with_mime_type(kind)) };
    Ok(vec![ContentBlock::text(of.to_string()), it])
}

/// `get_status`: whether X is set up, what was spent, and what waits.
pub async fn get_status(state: &State, now: DateTime<Utc>) -> Result<Value, Failure> {
    let image = state.store.image(&state.client).await?;
    let instance = state.store.instance(&state.client).await?;
    let (app, account) = (credentials::app(image).await?, credentials::account(instance).await?);
    let missing = credentials::missing(app.as_ref(), account.as_ref());
    let quota = state.own()?.quota;
    let mut of = Map::new();
    of.insert("set_up".to_string(), json!(missing.is_empty()));
    if !missing.is_empty() {
        of.insert("missing".to_string(), json!(missing));
    }
    if let Some(account) = &account {
        of.insert("account".to_string(), json!(account.handle));
    }
    of.insert("quota".to_string(), json!(usd(quota)));
    of.insert("spent".to_string(), json!(usd(money::spent(instance, now).await?)));
    of.insert("left".to_string(), json!(usd(money::left(instance, quota, now).await?)));
    of.insert("held".to_string(), json!(usd(state.holds.held())));
    if let Some(frees) = money::frees(instance, now).await? {
        of.insert("frees".to_string(), json!(said(frees)));
    }
    of.insert("queued".to_string(), json!(crate::queue::count(instance).await?));
    of.insert("write_queue".to_string(), json!(crate::deliver::count(instance).await?));
    of.insert("for_you".to_string(), json!(crate::gather::scrolled(instance).await?));
    Ok(Value::Object(of))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::credentials::seed;
    use crate::state::{at, block_on, faked};
    use crate::x::model::answered as posts;

    /// A tool with X set up, its token good for two days.
    async fn set_up(what: &str) -> Option<(crate::state::Shared, std::sync::Arc<crate::x::client::fake::Fake>)> {
        let (state, fake) = faked(what).await?;
        seed(&state, true, Some(at(172_800))).await;
        Some((state, fake))
    }

    #[test]
    fn a_handle_an_id_and_a_count_are_checked() {
        assert_eq!((handle(" @Bob_1 ").expect("a handle"), handle("carol").expect("a handle")), ("Bob_1".to_string(), "carol".to_string()));
        for no in ["", "@", "has space", "sixteen_letters_", "bob/../me"] {
            assert!(handle(no).expect_err("no handle").to_string().contains("is no handle"), "{no}");
        }
        assert_eq!(post_id("1894512345678901234"), Ok("1894512345678901234"));
        for no in ["", "12a", "1/2", "123456789012345678901"] {
            assert!(post_id(no).is_err(), "{no}");
        }
        // Rule 3.
        assert_eq!((counted(None, 1), counted(None, 10), counted(Some(100), 10), counted(Some(10), 10)), (Ok(20), Ok(20), Ok(100), Ok(10)));
        assert!(counted(Some(101), 1).expect_err("too many").to_string().contains("100 at most"));
        assert!(counted(Some(9), 10).expect_err("too few").to_string().contains("10 at least"));
    }

    #[test]
    fn x_not_set_up_is_said_and_nothing_is_asked() {
        block_on(async {
            let Some((state, fake)) = faked("read_unset").await else { return };
            assert!(get_me(&state, 900, at(0)).await.expect_err("not set up").to_string().contains("X is not set up"));
            assert_eq!(get_status(&state, at(0)).await.expect("the status"), json!({ "set_up": false, "missing": ["the X App: no client id and secret are registered for this image", "the account: no X account is signed in for this agent"], "quota": 1.0, "spent": 0.0, "left": 1.0, "held": 0.0, "queued": 0, "write_queue": 0, "for_you": 0 }));
            assert_eq!(fake.count(), 0);
        });
    }

    #[test]
    fn a_read_is_cached_charged_once_and_says_what_it_cost() {
        block_on(async {
            let Some((state, fake)) = set_up("read_post").await else { return };
            fake.answer(200, posts(&[("1", "7", "hello", 3)], None));
            let first = get_post(&state, "1", 900, at(0)).await.expect("a post");
            // Rule 2: a post and its author.
            assert_eq!((first["id"].clone(), first["author"].clone(), first["text"].clone(), first["likes"].clone()), (json!("1"), json!("user7"), json!("hello"), json!(3)));
            assert_eq!((first["cost"].clone(), first["left"].clone(), first["cached"].clone(), first["fetched"].clone()), (json!(0.015), json!(0.985), json!(false), json!("2027-01-15T08:00:00Z")));
            // Rule 1: again inside 15 minutes, from the cache, for nothing.
            let again = get_post(&state, "1", 900, at(900)).await.expect("a post");
            assert_eq!((again["text"].clone(), again["cost"].clone(), again["left"].clone(), again["cached"].clone(), again["fetched"].clone()), (json!("hello"), json!(0.0), json!(0.985), json!(true), json!("2027-01-15T08:00:00Z")));
            assert_eq!(fake.count(), 1);
            // Asked afresh, X is asked, and charges nothing more that day.
            fake.answer(200, posts(&[("1", "7", "hello, edited", 4)], None));
            let fresh = get_post(&state, "1", 0, at(901)).await.expect("a post");
            assert_eq!((fresh["text"].clone(), fresh["cost"].clone(), fresh["cached"].clone()), (json!("hello, edited"), json!(0.0), json!(false)));
            // The next UTC day it is charged again.
            fake.answer(200, posts(&[("1", "7", "hello, edited", 4)], None));
            assert_eq!(get_post(&state, "1", 900, at(57_600)).await.expect("a post")["cost"], json!(0.015));
            assert_eq!(fake.calls()[0], format!("GET {}", calls::post("1")));
            assert_eq!(fake.asked.lock().expect("the fake")[0].authorization, "Bearer access-1");
            // A post X does not have.
            fake.answer(200, json!({ "errors": [{ "title": "Not Found Error", "detail": "Could not find tweet with id: [2]." }] }));
            assert!(get_post(&state, "2", 900, at(57_600)).await.expect_err("no post").to_string().contains("X has no post 2"));
            assert_eq!(get_status(&state, at(57_600)).await.expect("the status"), json!({ "set_up": true, "account": "alice", "quota": 1.0, "spent": 0.03, "left": 0.97, "held": 0.0, "frees": "2027-01-16T08:00:00Z", "queued": 0, "write_queue": 0, "for_you": 0 }));
        });
    }

    #[test]
    fn the_cache_is_every_agents_and_who_am_i_is_not() {
        block_on(async {
            let Some((alice, fake)) = set_up("read_shared").await else { return };
            // Another agent's tool of the image: its own database, the same image's.
            let bob = crate::state::beside(&alice, "read_shared_bob").await;
            seed(&bob, false, Some(at(7200))).await;
            let own = bob.store.instance(&bob.client).await.expect("the database");
            sqlx::query("update x_account set user_id = '200', handle = 'bob'").execute(own).await.expect("another account");
            fake.answer(200, posts(&[("1", "7", "hello", 3)], None));
            assert_eq!(get_post(&alice, "1", 900, at(0)).await.expect("a post")["cost"], json!(0.015));
            let shared = get_post(&bob, "1", 900, at(60)).await.expect("a post");
            assert_eq!((shared["text"].clone(), shared["cached"].clone(), shared["cost"].clone(), shared["left"].clone()), (json!("hello"), json!(true), json!(0.0), json!(1.0)));
            assert_eq!(fake.count(), 1);
            // `get_me` is each account's own: both ask X, and the second is charged nothing,
            // since X charged the App for that user already today.
            let me = json!({ "data": { "id": "100", "username": "alice", "name": "Alice" } });
            fake.answer(200, me.clone());
            fake.answer(200, me);
            let mine = get_me(&alice, 900, at(60)).await.expect("me");
            assert_eq!((mine["handle"].clone(), mine["cost"].clone()), (json!("alice"), json!(0.01)));
            assert_eq!(get_me(&bob, 900, at(61)).await.expect("me")["cost"], json!(0.0));
            assert_eq!(get_me(&alice, 900, at(62)).await.expect("me")["cached"], json!(true));
            assert_eq!(fake.count(), 3);
        });
    }

    #[test]
    fn a_protected_post_and_a_failure_are_not_kept() {
        block_on(async {
            let Some((state, fake)) = set_up("read_unkept").await else { return };
            let mut hidden = posts(&[("1", "7", "for followers", 0)], None);
            hidden["includes"]["users"][0]["protected"] = json!(true);
            fake.answer(200, hidden.clone());
            fake.answer(200, hidden);
            assert_eq!(get_post(&state, "1", 900, at(0)).await.expect("a post")["cached"], json!(false));
            assert_eq!(get_post(&state, "1", 900, at(1)).await.expect("a post")["cached"], json!(false));
            // A failure is said, costs nothing, and is asked again next time.
            fake.wait(1_800_000_600);
            assert_eq!(get_post(&state, "2", 900, at(2)).await.expect_err("wait").to_string(), "X says to wait: it takes no more of this call until 2027-01-15T08:10:00Z");
            fake.answer(401, json!({ "title": "Unauthorized", "detail": "Unauthorized" }));
            assert!(get_post(&state, "2", 900, at(3)).await.expect_err("refused").to_string().contains("status 401"));
            assert_eq!(fake.count(), 4);
            assert_eq!(get_status(&state, at(3)).await.expect("the status")["spent"], json!(0.015));
        });
    }

    #[test]
    fn a_read_the_quota_does_not_cover_is_refused_before_x_is_asked() {
        block_on(async {
            let Some((state, fake)) = set_up("read_quota").await else { return };
            // The quota is 1 dollar: a page of 100 could cost 1.50.
            let refused = list_posts(&state, "search_posts", Posts::Search("eth"), Some(100), None, 900, at(0)).await.expect_err("too much").to_string();
            assert!(refused.contains("`search_posts` could cost 1.5 US dollars, and 1 is left"), "{refused}");
            assert_eq!(fake.count(), 0);
            // A page of 60 could cost 0.90, and costs what it gives back.
            fake.answer(200, posts(&[("1", "7", "a", 1), ("2", "7", "b", 2), ("3", "8", "c", 3)], Some("page-2")));
            let page = list_posts(&state, "search_posts", Posts::Search("eth"), Some(60), None, 900, at(0)).await.expect("a page");
            assert_eq!((page["posts"].as_array().expect("posts").len(), page["next"].clone(), page["cost"].clone(), page["left"].clone()), (3, json!("page-2"), json!(0.035), json!(0.965)));
            assert_eq!(fake.calls(), [format!("GET {}", calls::search("eth", 60, None))]);
        });
    }

    #[test]
    fn the_lists_ask_x_what_they_are_of() {
        block_on(async {
            let Some((state, fake)) = set_up("read_lists").await else { return };
            // Rule 3: the page after.
            fake.answer(200, posts(&[("5", "7", "e", 0)], None));
            let last = list_posts(&state, "search_posts", Posts::Search("eth"), None, Some("page-2"), 900, at(0)).await.expect("a page");
            assert_eq!(last.get("next"), None);
            // The replies are those of the conversation that answer the post itself.
            let mut conversation = posts(&[("11", "7", "to it", 0), ("12", "8", "to a reply", 0), ("13", "8", "to it too", 0)], None);
            conversation["data"][0]["referenced_tweets"] = json!([{ "type": "replied_to", "id": "10" }]);
            conversation["data"][1]["referenced_tweets"] = json!([{ "type": "replied_to", "id": "11" }]);
            conversation["data"][2]["referenced_tweets"] = json!([{ "type": "replied_to", "id": "10" }]);
            fake.answer(200, conversation);
            let replies = list_posts(&state, "list_replies", Posts::Replies("10"), None, None, 900, at(0)).await.expect("replies");
            assert_eq!(replies["posts"].as_array().expect("posts").iter().map(|post| post["id"].clone()).collect::<Vec<_>>(), [json!("11"), json!("13")]);
            // The whole conversation X gave is paid for: three posts, and two authors of whom one was paid for.
            assert_eq!(replies["cost"], json!(0.025));
            for (call, list) in [("list_mentions", Posts::Mentions), ("list_timeline", Posts::Timeline), ("list_bookmarks", Posts::Bookmarks)] {
                fake.answer(200, posts(&[("5", "7", "e", 0)], None));
                assert_eq!(list_posts(&state, call, list, None, None, 900, at(0)).await.expect("a page")["posts"][0]["id"], json!("5"));
            }
            // Rule 4: a user is read first, and then the list of it.
            fake.answer(200, json!({ "data": { "id": "7", "username": "bob" } }));
            fake.answer(200, json!({ "data": [{ "id": "8", "username": "carol" }, { "id": "9", "username": "dave" }], "meta": { "next_token": "more" } }));
            let following = list_users(&state, false, "@bob", Some(2), None, 900, at(0)).await.expect("following");
            assert_eq!((following["of"].clone(), following["users"][1]["handle"].clone(), following["next"].clone()), (json!("bob"), json!("dave"), json!("more")));
            // Bob and Carol were paid for as authors already; Dave is new.
            assert_eq!(following["cost"], json!(0.01));
            // The user is in the cache now.
            fake.answer(200, json!({ "data": [{ "id": "8", "username": "carol" }] }));
            assert_eq!(list_users(&state, true, "bob", None, None, 900, at(1)).await.expect("followers")["users"][0]["handle"], json!("carol"));
            fake.answer(200, json!({ "errors": [{ "title": "Not Found Error" }] }));
            assert!(get_user(&state, "nobody", 900, at(1)).await.expect_err("no user").to_string().contains("X has no user with the handle `nobody`"));
            assert_eq!(
                fake.calls(),
                [
                    format!("GET {}", calls::search("eth", 20, Some("page-2"))),
                    format!("GET {}", calls::search("conversation_id:10", 20, None)),
                    format!("GET {}", calls::mentions("100", 20, None)),
                    format!("GET {}", calls::timeline("100", 20, None)),
                    format!("GET {}", calls::bookmarks("100", 20, None)),
                    format!("GET {}", calls::user("bob")),
                    format!("GET {}", calls::following("7", 2, None)),
                    format!("GET {}", calls::followers("7", 20, None)),
                    format!("GET {}", calls::user("nobody")),
                ]
            );
        });
    }

    #[test]
    fn an_attachment_is_fetched_only_from_an_address_the_post_has() {
        block_on(async {
            let Some((state, fake)) = set_up("read_media").await else { return };
            let picture = format!("{}/media/a.jpg", state.x.base);
            let video = format!("{}/media/v.mp4", state.x.base);
            let mut body = posts(&[("1", "7", "look", 0)], None);
            body["data"][0]["attachments"] = json!({ "media_keys": ["3_1", "7_2"] });
            body["includes"]["media"] = json!([{ "media_key": "3_1", "type": "photo", "url": picture }, { "media_key": "7_2", "type": "video", "variants": [{ "content_type": "video/mp4", "bit_rate": 1, "url": video }] }]);
            fake.answer(200, body);
            fake.bytes(&[0xff, 0xd8, 0xff], "image/jpeg");
            let content = open_attachment(&state, "1", &picture, 900, at(0)).await.expect("a picture");
            let of: Value = serde_json::from_str(&content[0].as_text().expect("text").text).expect("JSON");
            assert_eq!((of["type"].clone(), of["bytes"].clone(), of["cost"].clone(), of["cached"].clone()), (json!("image/jpeg"), json!(3), json!(0.015), json!(false)));
            let image = content[1].as_image().expect("an image");
            assert_eq!((image.data.as_str(), image.mime_type.as_str()), ("/9j/", "image/jpeg"));
            // A video is content of its own kind, and the post is in the cache by now.
            fake.bytes(&[0, 0, 0, 24], "video/mp4");
            let content = open_attachment(&state, "1", &video, 900, at(1)).await.expect("a video");
            assert!(content[1].as_resource().is_some());
            assert_eq!(serde_json::from_str::<Value>(&content[0].as_text().expect("text").text).expect("JSON")["cost"], json!(0.0));
            // Any other address is refused, and not fetched.
            let refused = open_attachment(&state, "1", "http://169.254.169.254/latest", 900, at(2)).await.expect_err("not the post's").to_string();
            assert!(refused.contains("post 1 has no picture or video at"), "{refused}");
            assert_eq!(fake.count(), 3);
        });
    }
}
