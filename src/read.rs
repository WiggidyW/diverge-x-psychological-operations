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
//! 5. **A post states its author's id, and nothing else of its
//!    author**: X charges for an author as for a user, so it is read
//!    only when asked for, by `get_users`. **Its pictures and videos
//!    are read where `media` asks for them**, since X gives each
//!    beside the post; without, a post says how many it has.

use base64::Engine as _;
use chrono::{DateTime, SecondsFormat, Utc};
use rmcp::model::{ContentBlock, ResourceContents};
use serde_json::{Map, Value, json};

use crate::arguments::Mills;
use crate::credentials::{self, Ready};
use crate::money::{self, Hold, USER, usd};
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

/// A user's id. What is no id is refused.
pub fn user_id(given: &str) -> Result<&str, Failure> {
    if given.is_empty() || given.len() > 20 || !given.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(Failure::Broken(format!("`{given}` is no user's id: one is digits, as a post states its `author_id` and `get_user` states an `id`")));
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

/// One post, with its `media` or without, and the read it was. It is
/// kept for the account that read it: it may be a protected account's.
async fn post(state: &State, ready: &Ready, call: &str, id: &str, media: bool, age: u64, now: DateTime<Utc>) -> Result<(Post, Got), Failure> {
    let id = post_id(id)?;
    let got = x::read(state, ready, &Asked { call, path: calls::post(id, media), kind: Kind::Posts, own: true, age, most: money::of_posts(1, media), hold: None }, now).await?;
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
    /// Whether the posts' pictures and videos are asked for.
    pub media: bool,
    /// How old, in seconds, an answer from the cache may be.
    pub age: u64,
    /// What the call holds of the quota for all its pages together,
    /// where it does: see [`Asked`].
    pub hold: Option<&'a Hold>,
}

/// A page of a list of posts, what asks for the next, and the read it
/// was: rules 1 and 3.
pub async fn page(state: &State, ready: &Ready, call: &str, list: Posts<'_>, paging: Paging<'_>, now: DateTime<Utc>) -> Result<(Vec<Post>, Option<String>, Got), Failure> {
    let Paging { count, after, media, age, hold } = paging;
    let me = ready.account.user_id.as_str();
    let path = match list {
        Posts::Search(query) => calls::search(query, count, after, media),
        Posts::Replies(id) => calls::search(&format!("conversation_id:{id}"), count, after, media),
        Posts::Mentions => calls::mentions(me, count, after, media),
        Posts::Timeline => calls::timeline(me, count, after, media),
        Posts::Bookmarks => calls::bookmarks(me, count, after, media),
    };
    let got = x::read(state, ready, &Asked { call, path, kind: Kind::Posts, own: false, age, most: money::of_posts(count, media), hold }, now).await?;
    let mut posts = model::posts(&got.body);
    if let Posts::Replies(id) = list {
        posts.retain(|post| post.in_reply_to.as_deref() == Some(id));
    }
    Ok((posts, model::next(&got.body), got))
}

/// What is read by ids, and how.
#[derive(Clone, Copy)]
pub struct Batch<'a> {
    /// The ids: 100 at most.
    pub ids: &'a [&'a str],
    /// Of posts, whether their pictures and videos are asked for.
    pub media: bool,
    /// How old, in seconds, an answer from the cache may be.
    pub age: u64,
    /// What the call holds of the quota for all its reads together,
    /// where it does: see [`Asked`].
    pub hold: Option<&'a Hold>,
}

/// How many ids are read.
fn many(ids: &[&str]) -> u64 {
    u64::try_from(ids.len()).unwrap_or(u64::MAX)
}

/// Several posts, by their ids, in the order of the ids, and the read
/// it was. One X does not have, or does not show this account, is not
/// among them. Kept for the account that read them, as one post is.
pub async fn batch(state: &State, ready: &Ready, call: &str, batch: Batch<'_>, now: DateTime<Utc>) -> Result<(Vec<Post>, Got), Failure> {
    let Batch { ids, media, age, hold } = batch;
    let got = x::read(state, ready, &Asked { call, path: calls::posts(ids, media), kind: Kind::Posts, own: true, age, most: money::of_posts(many(ids), media), hold }, now).await?;
    let mut posts = model::posts(&got.body);
    posts.sort_by_key(|post| ids.iter().position(|id| *id == post.id));
    Ok((posts, got))
}

/// Several users, by their ids, in the order of the ids, and the read
/// it was: rule 5. One X does not have is not among them.
pub async fn people(state: &State, ready: &Ready, call: &str, batch: Batch<'_>, now: DateTime<Utc>) -> Result<(Vec<User>, Got), Failure> {
    let Batch { ids, age, hold, .. } = batch;
    let got = x::read(state, ready, &Asked { call, path: calls::users(ids), kind: Kind::Users, own: false, age, most: money::of_users(many(ids)), hold }, now).await?;
    let mut users = model::users(&got.body);
    users.sort_by_key(|user| ids.iter().position(|id| *id == user.id));
    Ok((users, got))
}

/// `get_me`.
pub async fn get_me(state: &State, age: u64, now: DateTime<Utc>) -> Result<Value, Failure> {
    let ready = credentials::ready(state, now).await?;
    let got = x::read(state, &ready, &Asked { call: "get_me", path: calls::me(), kind: Kind::Users, own: true, age, most: USER, hold: None }, now).await?;
    let Some(me) = model::users(&got.body).into_iter().next() else { return Err(Failure::Broken("X did not say which account this is".to_string())) };
    answered(state, members(json!(me)), &got, got.cost, now).await
}

/// `get_post`.
pub async fn get_post(state: &State, id: &str, media: bool, age: u64, now: DateTime<Utc>) -> Result<Value, Failure> {
    post_id(id)?;
    let ready = credentials::ready(state, now).await?;
    let (post, got) = post(state, &ready, "get_post", id, media, age, now).await?;
    answered(state, members(json!(post)), &got, got.cost, now).await
}

/// What a list of posts is asked.
#[derive(Debug, Clone, Copy, Default)]
pub struct Listed<'a> {
    /// How many, where it says.
    pub count: Option<u64>,
    /// The `next` of the page before.
    pub after: Option<&'a str>,
    /// Whether the posts' pictures and videos are asked for.
    pub media: bool,
}

/// `search_posts`, `list_replies`, `list_mentions`, `list_timeline`
/// and `list_bookmarks`, each named by `call`.
pub async fn list_posts(state: &State, call: &str, list: Posts<'_>, listed: Listed<'_>, age: u64, now: DateTime<Utc>) -> Result<Value, Failure> {
    let Listed { count, after, media } = listed;
    let count = counted(count, list.least())?;
    if let Posts::Replies(id) = list {
        post_id(id)?;
    }
    let ready = credentials::ready(state, now).await?;
    let (posts, next, got) = page(state, &ready, call, list, Paging { count, after, media, age, hold: None }, now).await?;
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

/// `get_users`: the users of ids, 100 at most. Rule 5.
pub async fn get_users(state: &State, given: &[String], age: u64, now: DateTime<Utc>) -> Result<Value, Failure> {
    if given.is_empty() || given.len() > 100 {
        return Err(Failure::Broken(format!("`user_ids` is 1 to 100 ids, and {} were given", given.len())));
    }
    let mut ids: Vec<&str> = Vec::with_capacity(given.len());
    for id in given {
        // One named twice is read once.
        if !ids.contains(&user_id(id)?) {
            ids.push(id);
        }
    }
    let ready = credentials::ready(state, now).await?;
    let (users, got) = people(state, &ready, "get_users", Batch { ids: &ids, media: false, age, hold: None }, now).await?;
    let missing: Vec<&str> = ids.iter().copied().filter(|id| !users.iter().any(|user| user.id == *id)).collect();
    let mut of = Map::new();
    of.insert("users".to_string(), json!(users));
    if !missing.is_empty() {
        of.insert("missing".to_string(), json!(missing));
    }
    answered(state, of, &got, got.cost, now).await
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
    // Whom a protected account follows, and who follows it, only its followers may see.
    let got = x::read(state, &ready, &Asked { call, path, kind: Kind::Users, own: of_user.protected, age, most: money::of_users(count), hold: None }, now).await?;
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
    let (post, got) = post(state, &ready, "open_attachment", id, true, age, now).await?;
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

/// `get_status`: whether X is set up, what was spent, what the App
/// has left at X, and what waits.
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
    // The App's balance, as it is kept: X is asked for nothing here.
    if let Some(app) = &app
        && let Some(balance) = crate::balance::kept(image, &app.client_id).await?
    {
        of.insert("balance".to_string(), json!(usd(balance.mills)));
        of.insert("balance_fetched".to_string(), json!(said(balance.fetched)));
    }
    of.insert("queued".to_string(), json!(crate::queue::count(instance).await?));
    of.insert("write_queue".to_string(), json!(crate::deliver::count(instance).await?));
    of.insert("for_you".to_string(), json!(crate::gather::scrolled(instance).await?));
    // Nobody is asked for what only a person can do, any more.
    if let Some(why) = state.asks.refused() {
        of.insert("nobody_asked".to_string(), json!(why));
    }
    Ok(Value::Object(of))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::credentials::seed;
    use crate::state::{at, block_on, faked};
    use crate::x::model::{answered as posts, people as users};

    /// A tool with X set up, its token good for two days.
    async fn set_up(what: &str) -> Option<(crate::state::Shared, std::sync::Arc<crate::x::client::fake::Fake>)> {
        let (state, fake) = faked(what).await?;
        seed(&state, true, Some(at(172_800))).await;
        Some((state, fake))
    }

    /// A list asked `count`, with its media or without.
    fn listed(count: Option<u64>, media: bool) -> Listed<'static> {
        Listed { count, after: None, media }
    }

    #[test]
    fn a_handle_an_id_and_a_count_are_checked() {
        assert_eq!((handle(" @Bob_1 ").expect("a handle"), handle("carol").expect("a handle")), ("Bob_1".to_string(), "carol".to_string()));
        for no in ["", "@", "has space", "sixteen_letters_", "bob/../me"] {
            assert!(handle(no).expect_err("no handle").to_string().contains("is no handle"), "{no}");
        }
        assert_eq!((post_id("1894512345678901234"), user_id("44196397")), (Ok("1894512345678901234"), Ok("44196397")));
        for no in ["", "12a", "1/2", "123456789012345678901"] {
            assert!(post_id(no).is_err() && user_id(no).expect_err("no id").to_string().contains("is no user's id"), "{no}");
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
    fn a_read_is_cached_and_says_what_it_cost() {
        block_on(async {
            let Some((state, fake)) = set_up("read_post").await else { return };
            fake.answer(200, posts(&[("1", "7", "hello", 3)], None));
            let first = get_post(&state, "1", false, 900, at(0)).await.expect("a post");
            // Rule 5: a post states its author's id, and nothing else of the author.
            assert_eq!((first["id"].clone(), first["author_id"].clone(), first.get("author"), first["text"].clone(), first["likes"].clone()), (json!("1"), json!("7"), None, json!("hello"), json!(3)));
            // Rule 2: a post, and no author.
            assert_eq!((first["cost"].clone(), first["left"].clone(), first["cached"].clone(), first["fetched"].clone()), (json!(0.005), json!(0.995), json!(false), json!("2027-01-15T08:00:00Z")));
            // Rule 1: again inside 15 minutes, from the cache, for nothing.
            let again = get_post(&state, "1", false, 900, at(900)).await.expect("a post");
            assert_eq!((again["text"].clone(), again["cost"].clone(), again["left"].clone(), again["cached"].clone(), again["fetched"].clone()), (json!("hello"), json!(0.0), json!(0.995), json!(true), json!("2027-01-15T08:00:00Z")));
            assert_eq!(fake.count(), 1);
            // Asked afresh, X is asked, and what it gives is paid for again: nothing is counted as free.
            fake.answer(200, posts(&[("1", "7", "hello, edited", 4)], None));
            let fresh = get_post(&state, "1", false, 0, at(901)).await.expect("a post");
            assert_eq!((fresh["text"].clone(), fresh["cost"].clone(), fresh["cached"].clone()), (json!("hello, edited"), json!(0.005), json!(false)));
            assert_eq!(fake.calls()[0], format!("GET {}", calls::post("1", false)));
            assert_eq!(fake.asked.borrow()[0].authorization, "Bearer access-1");
            // A post X does not have costs nothing.
            fake.answer(200, json!({ "errors": [{ "title": "Not Found Error", "detail": "Could not find tweet with id: [2]." }] }));
            assert!(get_post(&state, "2", false, 900, at(902)).await.expect_err("no post").to_string().contains("X has no post 2"));
            assert_eq!(get_status(&state, at(902)).await.expect("the status"), json!({ "set_up": true, "account": "alice", "quota": 1.0, "spent": 0.01, "left": 0.99, "held": 0.0, "frees": "2027-01-16T08:00:00Z", "balance": 999.99, "balance_fetched": said(at(crate::credentials::SEEDED.1)), "queued": 0, "write_queue": 0, "for_you": 0 }));
        });
    }

    #[test]
    fn a_search_is_every_agents_and_what_only_some_may_see_is_each_accounts() {
        block_on(async {
            let Some((alice, fake)) = set_up("read_shared").await else { return };
            // Another agent's tool of the image: its own database, the same image's.
            let bob = crate::state::beside(&alice, "read_shared_bob").await;
            seed(&bob, false, Some(at(7200))).await;
            let own = bob.store.instance(&bob.client).await.expect("the database");
            sqlx::query("update x_account set user_id = '200', handle = 'bob'").execute(own).await.expect("another account");
            // A search gives what everyone may see: one asks X, and the other is answered what it was.
            fake.answer(200, posts(&[("1", "7", "hello", 3)], None));
            assert_eq!(list_posts(&alice, "search_posts", Posts::Search("eth"), listed(None, false), 900, at(0)).await.expect("a page")["cost"], json!(0.005));
            let shared = list_posts(&bob, "search_posts", Posts::Search("eth"), listed(None, false), 900, at(60)).await.expect("a page");
            assert_eq!((shared["posts"][0]["text"].clone(), shared["cached"].clone(), shared["cost"].clone(), shared["left"].clone()), (json!("hello"), json!(true), json!(0.0), json!(1.0)));
            assert_eq!(fake.count(), 1);
            // A post by its id may be a protected account's, and nothing says which: each account asks X for it.
            fake.answer(200, posts(&[("1", "7", "hello", 3)], None));
            fake.answer(200, posts(&[("1", "7", "hello", 3)], None));
            assert_eq!(get_post(&alice, "1", false, 900, at(60)).await.expect("a post")["cached"], json!(false));
            assert_eq!(get_post(&bob, "1", false, 900, at(61)).await.expect("a post")["cached"], json!(false));
            assert_eq!(get_post(&alice, "1", false, 900, at(62)).await.expect("a post")["cached"], json!(true));
            // `get_me` is each account's own: both ask X, and both pay.
            let me = json!({ "data": { "id": "100", "username": "alice", "name": "Alice" } });
            fake.answer(200, me.clone());
            fake.answer(200, me);
            let mine = get_me(&alice, 900, at(62)).await.expect("me");
            assert_eq!((mine["handle"].clone(), mine["cost"].clone()), (json!("alice"), json!(0.01)));
            assert_eq!(get_me(&bob, 900, at(63)).await.expect("me")["cost"], json!(0.01));
            assert_eq!(get_me(&alice, 900, at(64)).await.expect("me")["cached"], json!(true));
            assert_eq!(fake.count(), 5);
            // Whom a protected account follows is its followers' to see: the user is everyone's, the list is not.
            fake.answer(200, json!({ "data": { "id": "7", "username": "carol", "protected": true } }));
            fake.answer(200, users(&["8"]));
            fake.answer(200, users(&["8"]));
            assert_eq!(list_users(&alice, false, "carol", None, None, 900, at(64)).await.expect("following")["cached"], json!(false));
            let theirs = list_users(&bob, false, "carol", None, None, 900, at(65)).await.expect("following");
            assert_eq!((theirs["cached"].clone(), theirs["cost"].clone()), (json!(false), json!(0.01)));
            assert_eq!(fake.count(), 8);
        });
    }

    #[test]
    fn a_failure_is_not_kept_and_costs_nothing() {
        block_on(async {
            let Some((state, fake)) = set_up("read_unkept").await else { return };
            fake.answer(200, posts(&[("1", "7", "kept", 0)], None));
            assert_eq!(get_post(&state, "1", false, 900, at(0)).await.expect("a post")["cached"], json!(false));
            // A failure is said, costs nothing, and is asked again next time.
            fake.wait(1_800_000_600);
            assert_eq!(get_post(&state, "2", false, 900, at(2)).await.expect_err("wait").to_string(), "X says to wait: it takes no more of this call until 2027-01-15T08:10:00Z");
            fake.answer(401, json!({ "title": "Unauthorized", "detail": "Unauthorized" }));
            assert!(get_post(&state, "2", false, 900, at(3)).await.expect_err("refused").to_string().contains("status 401"));
            assert_eq!(fake.count(), 3);
            let status = get_status(&state, at(3)).await.expect("the status");
            assert_eq!((status["spent"].clone(), status["held"].clone()), (json!(0.005), json!(0.0)));
        });
    }

    #[test]
    fn a_read_the_quota_does_not_cover_is_refused_before_x_is_asked() {
        block_on(async {
            let Some((state, fake)) = set_up("read_quota").await else { return };
            // The quota is 1 dollar: a page of 100 with their media could cost 2.50.
            let refused = list_posts(&state, "search_posts", Posts::Search("eth"), listed(Some(100), true), 900, at(0)).await.expect_err("too much").to_string();
            assert!(refused.contains("`search_posts` could cost 2.5 US dollars, and 1 is left"), "{refused}");
            assert_eq!(fake.count(), 0);
            // A page of 40 with their media could cost 1.00, and costs what it gives back: three posts, two pictures.
            let mut given = posts(&[("1", "7", "a", 1), ("2", "7", "b", 2), ("3", "8", "c", 3)], Some("page-2"));
            given["data"][0]["attachments"] = json!({ "media_keys": ["3_1", "3_2"] });
            given["includes"] = json!({ "media": [{ "media_key": "3_1", "type": "photo", "url": "https://pbs.twimg.com/a.jpg" }, { "media_key": "3_2", "type": "photo", "url": "https://pbs.twimg.com/b.jpg" }] });
            fake.answer(200, given);
            let page = list_posts(&state, "search_posts", Posts::Search("eth"), listed(Some(40), true), 900, at(0)).await.expect("a page");
            assert_eq!((page["posts"].as_array().expect("posts").len(), page["next"].clone(), page["cost"].clone(), page["left"].clone()), (3, json!("page-2"), json!(0.025), json!(0.975)));
            assert_eq!((page["posts"][0]["media_count"].clone(), page["posts"][0]["media"][1]["url"].clone(), page["posts"][1].get("media")), (json!(2), json!("https://pbs.twimg.com/b.jpg"), None));
            // Without their media, a page of 100 could cost 0.50, and is covered.
            fake.answer(200, posts(&[("4", "7", "d", 0)], None));
            assert_eq!(list_posts(&state, "search_posts", Posts::Search("btc"), listed(Some(100), false), 900, at(0)).await.expect("a page")["cost"], json!(0.005));
            assert_eq!(fake.calls(), [format!("GET {}", calls::search("eth", 40, None, true)), format!("GET {}", calls::search("btc", 100, None, false))]);
        });
    }

    #[test]
    fn the_apps_balance_covers_a_read_first_and_is_left_what_the_read_did_not_spend() {
        use crate::balance::tests::{credits, has, set};
        block_on(async {
            let Some((state, fake)) = set_up("read_balance").await else { return };
            set(&state, 300, at(0)).await;
            // A page of 60 could cost 0.30, which the balance covers. It gives three posts, and the rest is put back.
            fake.answer(200, posts(&[("1", "7", "a", 1), ("2", "7", "b", 2), ("3", "8", "c", 3)], None));
            assert_eq!(list_posts(&state, "search_posts", Posts::Search("eth"), listed(Some(60), false), 900, at(1)).await.expect("a page")["cost"], json!(0.015));
            assert_eq!(has(&state).await.mills, 285);
            // A page of 100 could cost 0.50: the quota covers it, the balance does not, and X is not asked.
            let refused = list_posts(&state, "search_posts", Posts::Search("btc"), listed(Some(100), false), 900, at(2)).await.expect_err("short").to_string();
            assert!(refused.starts_with("the X App's credit balance does not cover this: `search_posts` could cost 0.5 US dollars, and the balance is 0.285, as X stated it at 2027-01-15T08:00:00Z.") && refused.contains("Call `request_credits` with a `minimum_usd` of 0.5 at least"), "{refused}");
            assert_eq!((fake.count(), state.holds.held(), has(&state).await.mills), (1, 0, 285));
            // What X refuses costs nothing, and all that was taken for it is put back.
            fake.answer(401, json!({ "title": "Unauthorized", "detail": "Unauthorized" }));
            assert!(get_post(&state, "9", false, 900, at(3)).await.expect_err("refused").to_string().contains("status 401"));
            assert_eq!((has(&state).await.mills, state.holds.held()), (285, 0));
            // What the cache answers takes nothing.
            list_posts(&state, "search_posts", Posts::Search("eth"), listed(Some(60), false), 900, at(4)).await.expect("a page");
            let status = get_status(&state, at(4)).await.expect("the status");
            assert_eq!((status["balance"].clone(), status["balance_fetched"].clone(), status["spent"].clone()), (json!(0.285), json!("2027-01-15T08:00:00Z"), json!(0.015)));
            // At 60 seconds the balance is old: X is asked for it first, and then for the read.
            fake.answer(200, credits(0.1, 0.0));
            fake.answer(200, posts(&[("5", "7", "e", 0)], None));
            assert_eq!(get_post(&state, "5", false, 900, at(60)).await.expect("a post")["cost"], json!(0.005));
            assert_eq!(has(&state).await, crate::balance::Balance { mills: 95, fetched: at(60) });
            assert_eq!(fake.calls()[2..], [format!("GET {}", crate::balance::CREDITS), format!("GET {}", calls::post("5", false))]);
            // One the quota does not cover is refused before the balance is looked at: nothing is taken from it.
            let refused = list_posts(&state, "search_posts", Posts::Search("sol"), listed(Some(100), true), 900, at(61)).await.expect_err("too much").to_string();
            assert!(refused.contains("the quota does not cover this"), "{refused}");
            assert_eq!((has(&state).await.mills, fake.count()), (95, 4));
        });
    }

    #[test]
    fn the_lists_ask_x_what_they_are_of() {
        block_on(async {
            let Some((state, fake)) = set_up("read_lists").await else { return };
            // Rule 3: the page after.
            fake.answer(200, posts(&[("5", "7", "e", 0)], None));
            let last = list_posts(&state, "search_posts", Posts::Search("eth"), Listed { count: None, after: Some("page-2"), media: false }, 900, at(0)).await.expect("a page");
            assert_eq!(last.get("next"), None);
            // The replies are those of the conversation that answer the post itself.
            let mut conversation = posts(&[("11", "7", "to it", 0), ("12", "8", "to a reply", 0), ("13", "8", "to it too", 0)], None);
            conversation["data"][0]["referenced_tweets"] = json!([{ "type": "replied_to", "id": "10" }]);
            conversation["data"][1]["referenced_tweets"] = json!([{ "type": "replied_to", "id": "11" }]);
            conversation["data"][2]["referenced_tweets"] = json!([{ "type": "replied_to", "id": "10" }]);
            fake.answer(200, conversation);
            let replies = list_posts(&state, "list_replies", Posts::Replies("10"), listed(None, false), 900, at(0)).await.expect("replies");
            assert_eq!(replies["posts"].as_array().expect("posts").iter().map(|post| post["id"].clone()).collect::<Vec<_>>(), [json!("11"), json!("13")]);
            // The whole conversation X gave is paid for: three posts.
            assert_eq!(replies["cost"], json!(0.015));
            for (call, list) in [("list_mentions", Posts::Mentions), ("list_timeline", Posts::Timeline), ("list_bookmarks", Posts::Bookmarks)] {
                fake.answer(200, posts(&[("5", "7", "e", 0)], None));
                assert_eq!(list_posts(&state, call, list, listed(None, false), 900, at(0)).await.expect("a page")["posts"][0]["id"], json!("5"));
            }
            // Rule 4: a user is read first, and then the list of it.
            fake.answer(200, json!({ "data": { "id": "7", "username": "bob" } }));
            fake.answer(200, json!({ "data": [{ "id": "8", "username": "carol" }, { "id": "9", "username": "dave" }], "meta": { "next_token": "more" } }));
            let following = list_users(&state, false, "@bob", Some(2), None, 900, at(0)).await.expect("following");
            assert_eq!((following["of"].clone(), following["users"][1]["handle"].clone(), following["next"].clone()), (json!("bob"), json!("dave"), json!("more")));
            // The user asked of, and the two it follows.
            assert_eq!(following["cost"], json!(0.03));
            // The user is in the cache now.
            fake.answer(200, json!({ "data": [{ "id": "8", "username": "carol" }] }));
            let followers = list_users(&state, true, "bob", None, None, 900, at(1)).await.expect("followers");
            assert_eq!((followers["users"][0]["handle"].clone(), followers["cost"].clone()), (json!("carol"), json!(0.01)));
            fake.answer(200, json!({ "errors": [{ "title": "Not Found Error" }] }));
            assert!(get_user(&state, "nobody", 900, at(1)).await.expect_err("no user").to_string().contains("X has no user with the handle `nobody`"));
            assert_eq!(
                fake.calls(),
                [
                    format!("GET {}", calls::search("eth", 20, Some("page-2"), false)),
                    format!("GET {}", calls::search("conversation_id:10", 20, None, false)),
                    format!("GET {}", calls::mentions("100", 20, None, false)),
                    format!("GET {}", calls::timeline("100", 20, None, false)),
                    format!("GET {}", calls::bookmarks("100", 20, None, false)),
                    format!("GET {}", calls::user("bob")),
                    format!("GET {}", calls::following("7", 2, None)),
                    format!("GET {}", calls::followers("7", 20, None)),
                    format!("GET {}", calls::user("nobody")),
                ]
            );
        });
    }

    #[test]
    fn users_are_read_by_their_ids() {
        block_on(async {
            let Some((state, fake)) = set_up("read_users").await else { return };
            let ids = |of: &[&str]| -> Vec<String> { of.iter().map(ToString::to_string).collect() };
            // Rule 5: one named twice is asked once, in the order given, and one X does not have is said.
            fake.answer(200, users(&["9", "8"]));
            let read = get_users(&state, &ids(&["8", "9", "8", "404"]), 900, at(0)).await.expect("users");
            assert_eq!((read["users"].as_array().expect("users").iter().map(|user| user["handle"].clone()).collect::<Vec<_>>(), read["missing"].clone()), (vec![json!("user8"), json!("user9")], json!(["404"])));
            // Each user X gave back, and nothing for the one it did not.
            assert_eq!((read["cost"].clone(), read["left"].clone(), read["cached"].clone()), (json!(0.02), json!(0.98), json!(false)));
            assert_eq!(fake.calls(), [format!("GET {}", calls::users(&["8", "9", "404"]))]);
            // The same ids again are answered from the cache.
            assert_eq!(get_users(&state, &ids(&["8", "9", "404"]), 900, at(1)).await.expect("users")["cached"], json!(true));
            // None, too many, and what is no id, ask X nothing.
            assert!(get_users(&state, &[], 900, at(1)).await.expect_err("none").to_string().contains("1 to 100 ids, and 0 were given"));
            assert!(get_users(&state, &vec!["1".to_string(); 101], 900, at(1)).await.expect_err("too many").to_string().contains("and 101 were given"));
            assert!(get_users(&state, &ids(&["8", "bob"]), 900, at(1)).await.expect_err("no id").to_string().contains("`bob` is no user's id"));
            // The quota is 1 dollar, of which 0.98 is left: a hundred users could cost 1.00.
            let hundred: Vec<String> = (1000..1100).map(|id| id.to_string()).collect();
            assert!(get_users(&state, &hundred, 900, at(1)).await.expect_err("too much").to_string().contains("`get_users` could cost 1 US dollars, and 0.98 is left"));
            assert_eq!(fake.count(), 1);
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
            body["includes"] = json!({ "media": [{ "media_key": "3_1", "type": "photo", "url": picture }, { "media_key": "7_2", "type": "video", "variants": [{ "content_type": "video/mp4", "bit_rate": 1, "url": video }] }] });
            fake.answer(200, body);
            fake.bytes(&[0xff, 0xd8, 0xff], "image/jpeg");
            let content = open_attachment(&state, "1", &picture, 900, at(0)).await.expect("a picture");
            let of: Value = serde_json::from_str(&content[0].as_text().expect("text").text).expect("JSON");
            // The post, and the two things beside it.
            assert_eq!((of["type"].clone(), of["bytes"].clone(), of["cost"].clone(), of["cached"].clone()), (json!("image/jpeg"), json!(3), json!(0.015), json!(false)));
            let image = content[1].as_image().expect("an image");
            assert_eq!((image.data.as_str(), image.mime_type.as_str()), ("/9j/", "image/jpeg"));
            // The post is asked with its media, whatever `get_post` was asked.
            assert_eq!(fake.calls()[0], format!("GET {}", calls::post("1", true)));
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
