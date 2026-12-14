//! Gathering: the posts a psyop's sources give, filtered, put in
//! order, each taken once.
//!
//! The rules:
//!
//! 1. **Each source reads `max_posts` at most**, a page at a time, as
//!    any read is made: from the cache where it can be, and otherwise
//!    paid for. The posts' pictures and videos are asked for where a
//!    stage of the psyop shows them, and not otherwise.
//! 2. **Gathering ends where the quota would not cover the next
//!    page.** What was gathered by then is what there is, and why it
//!    ended is said.
//! 3. **Where X says to wait, the gathering waits**, until X says the
//!    wait ends, and asks again.
//! 4. **Any other failure ends the run.**
//! 5. **A source's `filter` keeps the posts that pass every member it
//!    gives.**
//! 6. **Posts of a lower `priority` come first**, and those of a
//!    source with none come last. Within one priority, `sort` orders
//!    them.
//! 7. **A post is taken once**, from the first place it has in that
//!    order, and never one the psyop delivered before.
//! 11. **Who wrote the posts is read last, and only where a stage of
//!     the psyop shows it**: the authors of the posts that were kept,
//!     each once, a hundred to a read. X charges for each as for a
//!     user. Where the quota does not cover them, the posts stay
//!     without, and why is said.
//! 8. **The For You source reads what a person scrolled past.** X's
//!    API does not give that feed. The ids of the posts a person saw
//!    in it are put in the instance's table `for_you` by whatever
//!    shows the person X, which is not this program. The source takes
//!    the newest of them, `max_posts` at most, reads those posts
//!    through the API, as any read is made, and clears what it took.
//!    Where nobody has scrolled, it gives nothing, and waits for
//!    nobody.
//! 9. **What a For You source does not take is not kept for a later
//!    run**, as no other source keeps anything from one run to the
//!    next: the ids past `max_posts` are cleared, unread and unpaid
//!    for. Only what a run meant to take and the quota did not cover
//!    stays, since X cannot be asked for it again.
//! 10. **A For You source's filter is applied before anything is
//!     paid for**, where it can be. Whatever fills the table may note
//!     beside a post's id what X's page showed of it: its likes, its
//!     reposts, its replies, its views, and when it was made. A post
//!     that fails the filter by what was noted is cleared, and is
//!     never asked of X. One with nothing noted is read, and filtered
//!     then, as rule 5 has it: the filter is always applied again to
//!     what X answers, which is exact where the page's numbers are
//!     rounded and older. `max_posts` counts the posts that pass this
//!     first filter, since passing it costs nothing.

use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::time::Duration;

use chrono::{DateTime, Utc};
use sqlx::{PgPool, Row as _};

use crate::arguments::Mills;
use crate::cache;
use crate::credentials::Ready;
use crate::money::Hold;
use crate::psyops::{Filter, POSTS, Psyop, Sort, Source, SourceType};
use crate::read::{self, Batch, Paging, Posts};
use crate::state::State;
use crate::store::failed;
use crate::x::client::Failure;
use crate::x::model::Post;

/// How long a wait is where X does not say: rule 3.
const WAIT: Duration = Duration::from_secs(60);

/// What gathering gave.
#[derive(Debug, Clone, PartialEq)]
pub struct Gathered {
    /// The posts, in order, each once: rules 6 and 7.
    pub posts: Vec<Post>,
    /// What reading them cost.
    pub cost: Mills,
    /// Why gathering ended before every source was read, where it did:
    /// rule 2.
    pub stopped: Option<String>,
}

/// Whether a post passes a filter at `now`: rule 5.
pub fn passes(filter: &Filter, post: &Post, now: DateTime<Utc>) -> bool {
    let within = |value: u64, least: Option<u64>, most: Option<u64>| least.is_none_or(|least| value >= least) && most.is_none_or(|most| value <= most);
    let age = post.created_at.map(|made| u64::try_from((now - made).num_seconds()).unwrap_or(0));
    within(post.likes, filter.min_likes, filter.max_likes)
        && within(post.reposts, filter.min_reposts, filter.max_reposts)
        && within(post.replies, filter.min_replies, filter.max_replies)
        && within(post.views, filter.min_views, filter.max_views)
        // A post that does not say when it was made passes no test of its age.
        && (filter.min_age_seconds.is_none() && filter.max_age_seconds.is_none() || age.is_some_and(|age| within(age, filter.min_age_seconds, filter.max_age_seconds)))
}

/// Put the posts of sources of one priority in order: rule 6.
pub fn sorted(posts: &mut [Post], sort: Sort) {
    match sort {
        Sort::Newest => posts.sort_by_key(|post| Reverse(post.created_at)),
        Sort::Oldest => posts.sort_by_key(|post| post.created_at),
        Sort::Likes => posts.sort_by_key(|post| Reverse(post.likes)),
        Sort::Reposts => posts.sort_by_key(|post| Reverse(post.reposts)),
        Sort::Replies => posts.sort_by_key(|post| Reverse(post.replies)),
    }
}

/// How many posts a person scrolled past wait for a psyop to take
/// them: rule 8.
pub async fn scrolled(instance: &PgPool) -> Result<u64, String> {
    let count: i64 = sqlx::query("select count(*) as scrolled from for_you").fetch_one(instance).await.map_err(failed)?.try_get("scrolled").map_err(failed)?;
    Ok(u64::try_from(count).unwrap_or_default())
}

/// Ask, and where X says to wait, wait and ask again: rule 3.
async fn patient<T, A: Future<Output = Result<T, Failure>>>(ask: impl Fn() -> A) -> Result<T, Failure> {
    loop {
        match ask().await {
            Err(Failure::Wait { until }) => tokio::time::sleep(until.map_or(WAIT, |until| (until - Utc::now()).to_std().unwrap_or_default())).await,
            other => return other,
        }
    }
}

/// What X's page showed of a post a person scrolled past, where it
/// was noted: rule 10.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Noted {
    /// Its likes.
    pub likes: Option<u64>,
    /// Its reposts.
    pub reposts: Option<u64>,
    /// Its replies.
    pub replies: Option<u64>,
    /// Its views.
    pub views: Option<u64>,
    /// When it was made.
    pub posted: Option<DateTime<Utc>>,
}

/// Whether a post could pass a filter, by what was noted of it: rule
/// 10. What was not noted fails nothing.
pub fn foreseen(filter: &Filter, noted: &Noted, now: DateTime<Utc>) -> bool {
    let within = |value: Option<u64>, least: Option<u64>, most: Option<u64>| value.is_none_or(|value| least.is_none_or(|least| value >= least) && most.is_none_or(|most| value <= most));
    let age = noted.posted.map(|made| u64::try_from((now - made).num_seconds()).unwrap_or(0));
    within(noted.likes, filter.min_likes, filter.max_likes) && within(noted.reposts, filter.min_reposts, filter.max_reposts) && within(noted.replies, filter.min_replies, filter.max_replies) && within(noted.views, filter.min_views, filter.max_views) && within(age, filter.min_age_seconds, filter.max_age_seconds)
}

/// What a gathering reads with.
struct With<'a> {
    state: &'a State,
    ready: &'a Ready,
    /// What the gather holds of the quota, for all its reads.
    hold: &'a Hold,
    /// Whether the posts' pictures and videos are asked for: where a
    /// stage of the psyop shows them.
    media: bool,
    now: DateTime<Utc>,
}

/// What a gathering has come to.
#[derive(Default)]
struct Tally {
    /// What its reads cost.
    cost: Mills,
    /// Why it ended early, where it did: rule 2.
    stopped: Option<String>,
}

/// What the For You source gives: rules 8 to 10, and rules 2 to 5 as
/// of any source.
async fn for_you(with: &With<'_>, source: &Source, tally: &mut Tally) -> Result<Vec<Post>, Failure> {
    let With { state, ready, hold, media, now } = *with;
    let instance = state.store.instance(&state.client).await?;
    let most = usize::try_from(source.max_posts.unwrap_or(POSTS)).unwrap_or(usize::MAX);
    let rows = sqlx::query("select post_id, likes, reposts, replies, views, posted from for_you order by seen desc, post_id desc").fetch_all(instance).await.map_err(failed)?;
    let (mut scrolled, mut extras) = (Vec::new(), Vec::new());
    for row in &rows {
        let count = |name: &str| row.try_get::<Option<i64>, _>(name).map(|count| count.and_then(|count| u64::try_from(count).ok())).map_err(failed);
        let noted = Noted { likes: count("likes")?, reposts: count("reposts")?, replies: count("replies")?, views: count("views")?, posted: row.try_get("posted").map_err(failed)? };
        let id: String = row.try_get("post_id").map_err(failed)?;
        // Rule 10, and then rule 9.
        if scrolled.len() < most && source.filter.as_ref().is_none_or(|filter| foreseen(filter, &noted, now)) {
            scrolled.push(id);
        } else {
            extras.push(id);
        }
    }
    if !extras.is_empty() {
        sqlx::query("delete from for_you where post_id = any($1)").bind(&extras).execute(instance).await.map_err(failed)?;
    }
    let mut kept = Vec::new();
    for taken in scrolled.chunks(100) {
        // What is no post's id is taken, and asked of nobody.
        let ids: Vec<&str> = taken.iter().map(String::as_str).filter(|id| read::post_id(id).is_ok()).collect();
        if !ids.is_empty() {
            let (posts, got) = match patient(|| read::batch(state, ready, "run_psyop_gather", Batch { ids: &ids, media, age: cache::USUAL, hold: Some(hold) }, now)).await {
                Ok(batch) => batch,
                Err(Failure::Quota(why)) => {
                    tally.stopped = Some(why);
                    break;
                }
                Err(other) => return Err(other),
            };
            tally.cost += got.cost;
            kept.extend(posts.into_iter().filter(|post| source.filter.as_ref().is_none_or(|filter| passes(filter, post, now))));
        }
        // Taken once: a post X no longer has is not asked for again.
        sqlx::query("delete from for_you where post_id = any($1)").bind(taken).execute(instance).await.map_err(failed)?;
    }
    Ok(kept)
}

/// What one source gives: rules 1 to 5. `stopped` is set where the
/// quota ended it.
async fn source(with: &With<'_>, source: &Source, tally: &mut Tally) -> Result<Vec<Post>, Failure> {
    let With { state, ready, hold, media, now } = *with;
    let list = match source.r#type {
        SourceType::Search => Posts::Search(source.query.as_deref().unwrap_or_default()),
        SourceType::Timeline => Posts::Timeline,
        SourceType::Mentions => Posts::Mentions,
        SourceType::ForYou => return for_you(with, source, tally).await,
    };
    let most = usize::try_from(source.max_posts.unwrap_or(POSTS)).unwrap_or(usize::MAX);
    let (mut read, mut kept, mut after) = (0, Vec::new(), None::<String>);
    while read < most {
        // No fewer than X gives a page of, and no more than a page holds.
        let count = u64::try_from(most - read).unwrap_or(read::MOST).clamp(list.least(), read::MOST);
        let page = patient(|| read::page(state, ready, "run_psyop_gather", list, Paging { count, after: after.as_deref(), media, age: cache::USUAL, hold: Some(hold) }, now)).await;
        let (posts, next, got) = match page {
            Ok(page) => page,
            // Rule 2.
            Err(Failure::Quota(why)) => {
                tally.stopped = Some(why);
                break;
            }
            // Rule 4.
            Err(other) => return Err(other),
        };
        tally.cost += got.cost;
        let given = posts.len();
        read += given;
        // Rule 5.
        kept.extend(posts.into_iter().filter(|post| source.filter.as_ref().is_none_or(|filter| passes(filter, post, now))));
        match next {
            Some(next) if given > 0 => after = Some(next),
            _ => break,
        }
    }
    kept.truncate(most);
    Ok(kept)
}

/// The ids among `posts` that the psyop `name` delivered before: rule
/// 7.
async fn delivered(instance: &PgPool, name: &str, posts: &[Post]) -> Result<HashSet<String>, String> {
    let ids: Vec<&str> = posts.iter().map(|post| post.id.as_str()).collect();
    let rows = sqlx::query("select post_id from delivered where psyop = $1 and post_id = any($2)").bind(name).bind(&ids).fetch_all(instance).await.map_err(failed)?;
    rows.iter().map(|row| row.try_get("post_id").map_err(failed)).collect()
}

/// What the psyop `name` gathers at `now`, paid for from `hold` and
/// from nothing else.
pub async fn gather(state: &State, ready: &Ready, name: &str, psyop: &Psyop, hold: &Hold, now: DateTime<Utc>) -> Result<Gathered, Failure> {
    // Rule 6: the sources by priority, those of none last, and as given within one.
    let mut order: Vec<&Source> = psyop.sources.iter().collect();
    order.sort_by_key(|source| source.priority.map_or((1, 0), |priority| (0, priority)));
    let with = With { state, ready, hold, media: psyop.media(), now };
    let (mut tally, mut posts) = (Tally::default(), Vec::new());
    let mut index = 0;
    while index < order.len() && tally.stopped.is_none() {
        let priority = order[index].priority;
        let mut bucket = Vec::new();
        while index < order.len() && order[index].priority == priority && tally.stopped.is_none() {
            bucket.extend(source(&with, order[index], &mut tally).await?);
            index += 1;
        }
        sorted(&mut bucket, psyop.sort);
        posts.extend(bucket);
    }
    // Rule 7.
    let instance = state.store.instance(&state.client).await?;
    let before = delivered(instance, name, &posts).await?;
    let mut seen = HashSet::new();
    posts.retain(|post| !before.contains(&post.id) && seen.insert(post.id.clone()));
    // Rule 11.
    if psyop.authors() {
        signed(&with, &mut posts, &mut tally).await?;
    }
    Ok(Gathered { posts, cost: tally.cost, stopped: tally.stopped })
}

/// Read who wrote `posts`, and state it on each: rule 11.
async fn signed(with: &With<'_>, posts: &mut [Post], tally: &mut Tally) -> Result<(), Failure> {
    let With { state, ready, hold, now, .. } = *with;
    let mut ids: Vec<&str> = Vec::new();
    for id in posts.iter().filter_map(|post| post.author_id.as_deref()) {
        if read::user_id(id).is_ok() && !ids.contains(&id) {
            ids.push(id);
        }
    }
    let mut authors = HashMap::new();
    for asked in ids.chunks(100) {
        let (users, got) = match patient(|| read::people(state, ready, "run_psyop_gather", Batch { ids: asked, media: false, age: cache::USUAL, hold: Some(hold) }, now)).await {
            Ok(read) => read,
            Err(Failure::Quota(why)) => {
                // What ended the gathering first is what is said.
                tally.stopped.get_or_insert(why);
                break;
            }
            Err(other) => return Err(other),
        };
        tally.cost += got.cost;
        authors.extend(users.into_iter().map(|user| (user.id, (user.handle, user.name))));
    }
    for post in posts.iter_mut() {
        if let Some((handle, name)) = post.author_id.as_ref().and_then(|id| authors.get(id)) {
            post.author = Some(handle.clone());
            post.author_name.clone_from(name);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::credentials::{self, seed};
    use crate::psyops::tests::psyop;
    use crate::state::{at, block_on, faked};
    use crate::x::calls;
    use crate::x::model::answered;

    /// What a gather of `psyop` holds: the most it could cost.
    async fn held(state: &State, psyop: &Psyop, now: DateTime<Utc>) -> Hold {
        let instance = state.store.instance(&state.client).await.expect("the database");
        state.holds.take(instance, state.own().expect("registered").quota, crate::psyops::max_cost(psyop), "run_psyop_gather", now).await.expect("held")
    }

    /// A hold of `mills`, which is less than the gather it is given
    /// to could cost: what no run takes, and a gather ends by.
    async fn short(state: &State, mills: Mills, now: DateTime<Utc>) -> Hold {
        let instance = state.store.instance(&state.client).await.expect("the database");
        state.holds.take(instance, state.own().expect("registered").quota, mills, "run_psyop_gather", now).await.expect("held")
    }

    fn post(id: &str, likes: u64, made: i64) -> Post {
        serde_json::from_value(json!({ "id": id, "text": "t", "likes": likes, "reposts": likes * 2, "replies": 1, "views": 100, "created_at": at(made) })).expect("a post")
    }

    #[test]
    fn a_filter_keeps_what_passes_every_member() {
        let filter = |value: serde_json::Value| serde_json::from_value::<Filter>(value).expect("a filter");
        let it = post("1", 5, -600);
        assert!(passes(&filter(json!({})), &it, at(0)));
        assert!(passes(&filter(json!({ "min_likes": 5, "max_likes": 5, "min_reposts": 10, "max_replies": 1, "min_views": 100, "min_age_seconds": 600, "max_age_seconds": 600 })), &it, at(0)));
        for no in [json!({ "min_likes": 6 }), json!({ "max_likes": 4 }), json!({ "max_reposts": 9 }), json!({ "min_replies": 2 }), json!({ "max_views": 99 }), json!({ "min_age_seconds": 601 }), json!({ "max_age_seconds": 599 })] {
            assert!(!passes(&filter(no.clone()), &it, at(0)), "{no}");
        }
        // A post with no time passes no test of its age, and any other.
        let timeless: Post = serde_json::from_value(json!({ "id": "2", "text": "t" })).expect("a post");
        assert!(passes(&filter(json!({ "max_likes": 0 })), &timeless, at(0)) && !passes(&filter(json!({ "max_age_seconds": 9_999_999 })), &timeless, at(0)));
    }

    #[test]
    fn posts_are_put_in_order() {
        let ids = |sort: Sort| {
            let mut posts = vec![post("a", 5, -30), post("b", 9, -10), post("c", 1, -20)];
            sorted(&mut posts, sort);
            posts.into_iter().map(|post| post.id).collect::<Vec<_>>().join("")
        };
        assert_eq!((ids(Sort::Newest), ids(Sort::Oldest), ids(Sort::Likes), ids(Sort::Reposts), ids(Sort::Replies)), ("bca".to_string(), "acb".to_string(), "bac".to_string(), "bac".to_string(), "abc".to_string()));
    }

    #[test]
    fn a_psyop_gathers_by_priority_a_page_at_a_time_and_takes_a_post_once() {
        block_on(async {
            let Some((state, fake)) = faked("gather").await else { return };
            seed(&state, true, Some(at(172_800))).await;
            let ready = credentials::ready(&state, at(0)).await.expect("ready");
            let it = psyop(json!({ "sources": [
                { "type": "mentions", "max_posts": 5 },
                { "type": "search", "query": "eth", "max_posts": 12, "priority": 1, "filter": { "min_likes": 2 } }
            ], "sort": "likes" }));
            // The search comes first, by its priority: two pages, of 12 and then of the 10 X gives at least.
            fake.answer(200, answered(&[("1", "7", "a", 5), ("2", "7", "b", 1), ("3", "8", "c", 9)], Some("page-2")));
            fake.answer(200, answered(&[("4", "8", "d", 2)], None));
            // Then the mentions, with one post the search gave already.
            fake.answer(200, answered(&[("3", "8", "c", 9), ("5", "9", "e", 0)], None));
            let instance = state.store.instance(&state.client).await.expect("the database");
            sqlx::query("insert into delivered (psyop, post_id) values ('eth', '4'), ('other', '1')").execute(instance).await.expect("delivered");
            let gathered = gather(&state, &ready, "eth", &it, &held(&state, &it, at(0)).await, at(0)).await.expect("gathered");
            // Rules 5 to 7: the search's by likes, without the one filtered out and the one delivered; then the mention that is new.
            assert_eq!(gathered.posts.iter().map(|post| post.id.as_str()).collect::<Vec<_>>(), ["3", "1", "5"]);
            // The six posts X gave, at 0.005, the one it gave twice among them: nothing is counted as free.
            assert_eq!((gathered.cost, gathered.stopped.clone()), (30, None));
            assert_eq!(fake.calls(), [format!("GET {}", calls::search("eth", 12, None, false)), format!("GET {}", calls::search("eth", 10, Some("page-2"), false)), format!("GET {}", calls::mentions("100", 5, None, false))]);
            // Rule 1: again inside 15 minutes, it is all from the cache.
            let again = gather(&state, &ready, "eth", &it, &held(&state, &it, at(60)).await, at(60)).await.expect("gathered");
            assert_eq!((again.posts.len(), again.cost, fake.count()), (3, 0, 3));
        });
    }

    #[test]
    fn who_wrote_the_posts_is_read_only_where_a_stage_shows_it() {
        use crate::x::model::people;
        block_on(async {
            let Some((state, fake)) = faked("gather_authors").await else { return };
            seed(&state, true, Some(at(172_800))).await;
            let ready = credentials::ready(&state, at(0)).await.expect("ready");
            let stage = |author: bool| json!({ "structured_decisions": [{ "type": "score", "weight": 1, "agent": { "template": "aa11", "index": 0 }, "instructions": "?", "levels": ["no", "yes"], "author": author }] });
            // Rule 11: the authors of what was kept, each once, after the posts.
            let it = psyop(json!({ "sources": [{ "type": "timeline", "max_posts": 10, "filter": { "min_likes": 1 } }], "stages": [stage(false), stage(true)] }));
            fake.answer(200, answered(&[("1", "7", "a", 5), ("2", "8", "b", 0), ("3", "7", "c", 2), ("4", "9", "d", 3)], None));
            fake.answer(200, people(&["7"]));
            let gathered = gather(&state, &ready, "p", &it, &held(&state, &it, at(0)).await, at(0)).await.expect("gathered");
            // The author of the post the filter ruled out is not read, and X has none of the id 9.
            assert_eq!(fake.calls(), [format!("GET {}", calls::timeline("100", 10, None, false)), format!("GET {}", calls::users(&["7", "9"]))]);
            assert_eq!(gathered.posts.iter().map(|post| (post.id.as_str(), post.author.as_deref(), post.author_name.as_deref())).collect::<Vec<_>>(), [("1", Some("user7"), Some("User 7")), ("3", Some("user7"), Some("User 7")), ("4", None, None)]);
            // Four posts at 0.005, and the one author X gave at 0.010.
            assert_eq!((gathered.cost, gathered.stopped.clone()), (30, None));
            // A psyop none of whose stages shows it reads no author.
            let plain = psyop(json!({ "sources": [{ "type": "timeline", "max_posts": 10 }], "stages": [stage(false)] }));
            let gathered = gather(&state, &ready, "q", &plain, &held(&state, &plain, at(1)).await, at(1)).await.expect("gathered");
            assert_eq!((gathered.posts.len(), gathered.posts[0].author.clone(), gathered.posts[0].author_id.as_deref(), fake.count()), (4, None, Some("7"), 2));
            // Where what the gather holds does not cover the authors, the posts stay without, and why is said.
            // It holds 0.06: a page of ten could cost 0.05, and gives six posts for 0.03; their six authors could cost 0.06.
            fake.answer(200, answered(&[("11", "21", "e", 1), ("12", "22", "f", 1), ("13", "23", "g", 1), ("14", "24", "h", 1), ("15", "25", "i", 1), ("16", "26", "j", 1)], None));
            let more = psyop(json!({ "sources": [{ "type": "search", "query": "x", "max_posts": 10, "filter": { "min_likes": 1 } }], "stages": [stage(true)] }));
            let gathered = gather(&state, &ready, "r", &more, &short(&state, 60, at(2)).await, at(2)).await.expect("gathered");
            assert_eq!((gathered.posts.len(), gathered.posts[0].author.clone(), gathered.cost, fake.count()), (6, None, 30, 3));
            assert!(gathered.stopped.expect("why").contains("a read of `run_psyop_gather` could cost 0.06 US dollars, and 0.03 is left of what the call held"));
        });
    }

    #[test]
    fn the_for_you_source_takes_what_a_person_scrolled_past() {
        block_on(async {
            let Some((state, fake)) = faked("gather_for_you").await else { return };
            seed(&state, true, Some(at(172_800))).await;
            let ready = credentials::ready(&state, at(0)).await.expect("ready");
            let instance = state.store.instance(&state.client).await.expect("the database");
            let it = psyop(json!({ "sources": [{ "type": "for_you", "max_posts": 3, "filter": { "min_likes": 1 } }] }));
            // Rule 8: nobody has scrolled, so there is nothing, and X is asked nothing.
            let nothing = gather(&state, &ready, "fy", &it, &held(&state, &it, at(0)).await, at(0)).await.expect("gathered");
            assert_eq!((nothing.posts.len(), nothing.cost, fake.count(), scrolled(instance).await), (0, 0, 0, Ok(0)));
            // A person scrolled past four posts, and something that is no id.
            sqlx::query("insert into for_you (post_id, seen) values ('31', $1), ('32', $2), ('not-an-id', $2), ('33', $3), ('34', $4)").bind(at(1)).bind(at(2)).bind(at(3)).bind(at(4)).execute(instance).await.expect("scrolled");
            assert_eq!(scrolled(instance).await, Ok(5));
            // X has the two newest it is asked for, and gives them out of order.
            fake.answer(200, answered(&[("33", "8", "b", 0), ("34", "7", "a", 4)], None));
            let gathered = gather(&state, &ready, "fy", &it, &held(&state, &it, at(10)).await, at(10)).await.expect("gathered");
            // The newest three are taken, the one that is no id among them, and the filter kept one.
            assert_eq!((gathered.posts.iter().map(|post| post.id.as_str()).collect::<Vec<_>>(), gathered.cost), (vec!["34"], 10));
            assert_eq!(fake.calls(), [format!("GET {}", calls::posts(&["34", "33"], false))]);
            // Rule 9: what was taken is cleared, whatever came of it, and so is what was not.
            assert_eq!(scrolled(instance).await, Ok(0));
            // What is scrolled past afterwards is the next run's.
            sqlx::query("insert into for_you (post_id, seen) values ('41', $1)").bind(at(30)).execute(instance).await.expect("scrolled");
            fake.answer(200, answered(&[("41", "7", "c", 2)], None));
            let next = gather(&state, &ready, "fy", &it, &held(&state, &it, at(40)).await, at(40)).await.expect("gathered");
            assert_eq!((next.posts.iter().map(|post| post.id.as_str()).collect::<Vec<_>>(), scrolled(instance).await), (vec!["41"], Ok(0)));
            // A gather pays from what it holds, and from nothing else: a batch of three could
            // cost 0.015, and one that holds less ends there, though the quota would cover it.
            sqlx::query("insert into for_you (post_id, seen) values ('51', $1), ('52', $1), ('53', $1), ('54', $1)").bind(at(50)).execute(instance).await.expect("scrolled");
            let ended = gather(&state, &ready, "fy", &it, &short(&state, 10, at(60)).await, at(60)).await.expect("gathered");
            assert!(ended.posts.is_empty() && ended.stopped.expect("why").contains("0.01 is left of what the call held"));
            assert_eq!((scrolled(instance).await, fake.count(), state.holds.held()), (Ok(3), 2, 0));
        });
    }

    #[test]
    fn what_was_noted_of_a_scrolled_post_filters_it_before_it_is_paid_for() {
        let filter = |value: serde_json::Value| serde_json::from_value::<Filter>(value).expect("a filter");
        let noted = Noted { likes: Some(5), reposts: None, replies: Some(0), views: Some(1200), posted: Some(at(-600)) };
        // Rule 10: by what was noted, and nothing fails for what was not.
        assert!(foreseen(&filter(json!({ "min_likes": 5, "min_reposts": 99, "max_replies": 0, "min_views": 1000, "max_age_seconds": 600 })), &noted, at(0)));
        for no in [json!({ "min_likes": 6 }), json!({ "max_likes": 4 }), json!({ "min_replies": 1 }), json!({ "max_views": 1000 }), json!({ "max_age_seconds": 599 }), json!({ "min_age_seconds": 601 })] {
            assert!(!foreseen(&filter(no.clone()), &noted, at(0)), "{no}");
        }
        assert!(foreseen(&filter(json!({ "min_likes": 1000, "max_age_seconds": 1 })), &Noted::default(), at(0)));
        block_on(async {
            let Some((state, fake)) = faked("gather_for_you_noted").await else { return };
            seed(&state, true, Some(at(172_800))).await;
            let ready = credentials::ready(&state, at(0)).await.expect("ready");
            let instance = state.store.instance(&state.client).await.expect("the database");
            let it = psyop(json!({ "sources": [{ "type": "for_you", "max_posts": 2, "filter": { "min_likes": 10 } }] }));
            // Newest first: 75 has too few likes noted; 74 has enough; 73 has none noted;
            // 72 has enough, and is past the two that are wanted; 71 has too few.
            sqlx::query("insert into for_you (post_id, seen, likes) values ('71', $1, 2), ('72', $2, 50), ('73', $3, null), ('74', $4, 11), ('75', $5, 9)").bind(at(1)).bind(at(2)).bind(at(3)).bind(at(4)).bind(at(5)).execute(instance).await.expect("scrolled");
            // X is asked for two posts, and for none that what was noted ruled out.
            fake.answer(200, answered(&[("74", "7", "a", 12), ("73", "8", "b", 3)], None));
            let gathered = gather(&state, &ready, "fy", &it, &held(&state, &it, at(10)).await, at(10)).await.expect("gathered");
            assert_eq!(fake.calls(), [format!("GET {}", calls::posts(&["74", "73"], false))]);
            // Two posts were paid for, and the filter was applied again to what X said.
            assert_eq!((gathered.posts.iter().map(|post| post.id.as_str()).collect::<Vec<_>>(), gathered.cost, scrolled(instance).await), (vec!["74"], 10, Ok(0)));
        });
    }

    #[test]
    fn gathering_waits_where_x_says_to_and_ends_where_the_quota_does() {
        block_on(async {
            let Some((state, fake)) = faked("gather_limits").await else { return };
            seed(&state, true, Some(at(172_800))).await;
            let ready = credentials::ready(&state, at(0)).await.expect("ready");
            // Rule 3: a wait that has ended already.
            fake.wait(0);
            fake.answer(200, answered(&[("1", "7", "a", 5)], None));
            let waited = gather(&state, &ready, "p", &psyop(json!({ "sources": [{ "type": "timeline", "max_posts": 60 }] })), &held(&state, &psyop(json!({ "sources": [{ "type": "timeline", "max_posts": 60 }] })), at(0)).await, at(0)).await.expect("gathered");
            assert_eq!((waited.posts.len(), fake.count()), (1, 2));
            // Rule 2: it holds 0.35. A page of 60 could cost 0.30; one of 100 could cost 0.50.
            fake.answer(200, answered(&[("2", "7", "b", 5)], None));
            let it = psyop(json!({ "sources": [{ "type": "search", "query": "a", "max_posts": 60, "priority": 1 }, { "type": "search", "query": "b", "max_posts": 100, "priority": 2 }, { "type": "mentions" }] }));
            let stopped = gather(&state, &ready, "p", &it, &short(&state, 350, at(0)).await, at(0)).await.expect("gathered");
            assert_eq!(stopped.posts.iter().map(|post| post.id.as_str()).collect::<Vec<_>>(), ["2"]);
            assert!(stopped.stopped.expect("why").contains("the quota does not cover this"));
            // The mentions were not asked for after it.
            assert_eq!(fake.count(), 3);
            // Rule 4.
            fake.answer(401, json!({ "title": "Unauthorized" }));
            assert!(gather(&state, &ready, "p", &psyop(json!({ "sources": [{ "type": "mentions", "max_posts": 5 }] })), &held(&state, &psyop(json!({ "sources": [{ "type": "mentions", "max_posts": 5 }] })), at(0)).await, at(0)).await.expect_err("refused").to_string().contains("status 401"));
        });
    }
}
