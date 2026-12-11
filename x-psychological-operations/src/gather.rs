//! Gathering: the posts a psyop's sources give, filtered, put in
//! order, each taken once.
//!
//! The rules:
//!
//! 1. **Each source reads `max_posts` at most**, a page at a time, as
//!    any read is made: from the cache where it can be, and otherwise
//!    paid for.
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

use std::cmp::Reverse;
use std::collections::HashSet;
use std::time::Duration;

use chrono::{DateTime, Utc};
use sqlx::{PgPool, Row as _};

use crate::arguments::Mills;
use crate::cache;
use crate::credentials::Ready;
use crate::psyops::{Filter, POSTS, Psyop, Sort, Source, SourceType};
use crate::read::{self, Paging, Posts};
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

/// What one source gives: rules 1 to 5. `stopped` is set where the
/// quota ended it.
async fn source(state: &State, ready: &Ready, source: &Source, cost: &mut Mills, stopped: &mut Option<String>, now: DateTime<Utc>) -> Result<Vec<Post>, Failure> {
    let list = match source.r#type {
        SourceType::Search => Posts::Search(source.query.as_deref().unwrap_or_default()),
        SourceType::Timeline => Posts::Timeline,
        SourceType::Mentions => Posts::Mentions,
    };
    let most = usize::try_from(source.max_posts.unwrap_or(POSTS)).unwrap_or(usize::MAX);
    let (mut read, mut kept, mut after) = (0, Vec::new(), None::<String>);
    while read < most {
        // No fewer than X gives a page of, and no more than a page holds.
        let count = u64::try_from(most - read).unwrap_or(read::MOST).clamp(list.least(), read::MOST);
        let page = loop {
            match read::page(state, ready, "run_psyop", list, Paging { count, after: after.as_deref(), age: cache::USUAL }, now).await {
                // Rule 3.
                Err(Failure::Wait { until }) => tokio::time::sleep(until.map_or(WAIT, |until| (until - Utc::now()).to_std().unwrap_or_default())).await,
                other => break other,
            }
        };
        let (posts, next, got) = match page {
            Ok(page) => page,
            // Rule 2.
            Err(Failure::Quota(why)) => {
                *stopped = Some(why);
                break;
            }
            // Rule 4.
            Err(other) => return Err(other),
        };
        *cost += got.cost;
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

/// What the psyop `name` gathers at `now`.
pub async fn gather(state: &State, ready: &Ready, name: &str, psyop: &Psyop, now: DateTime<Utc>) -> Result<Gathered, Failure> {
    // Rule 6: the sources by priority, those of none last, and as given within one.
    let mut order: Vec<&Source> = psyop.sources.iter().collect();
    order.sort_by_key(|source| source.priority.map_or((1, 0), |priority| (0, priority)));
    let (mut cost, mut stopped, mut posts) = (0, None, Vec::new());
    let mut index = 0;
    while index < order.len() && stopped.is_none() {
        let priority = order[index].priority;
        let mut bucket = Vec::new();
        while index < order.len() && order[index].priority == priority && stopped.is_none() {
            bucket.extend(source(state, ready, order[index], &mut cost, &mut stopped, now).await?);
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
    Ok(Gathered { posts, cost, stopped })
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
            let gathered = gather(&state, &ready, "eth", &it, at(0)).await.expect("gathered");
            // Rules 5 to 7: the search's by likes, without the one filtered out and the one delivered; then the mention that is new.
            assert_eq!(gathered.posts.iter().map(|post| post.id.as_str()).collect::<Vec<_>>(), ["3", "1", "5"]);
            // Five posts at 0.005, and authors 7, 8 and 9 at 0.010.
            assert_eq!((gathered.cost, gathered.stopped.clone()), (55, None));
            assert_eq!(fake.calls(), [format!("GET {}", calls::search("eth", 12, None)), format!("GET {}", calls::search("eth", 10, Some("page-2"))), format!("GET {}", calls::mentions("100", 5, None))]);
            // Rule 1: again inside 15 minutes, it is all from the cache.
            let again = gather(&state, &ready, "eth", &it, at(60)).await.expect("gathered");
            assert_eq!((again.posts.len(), again.cost, fake.count()), (3, 0, 3));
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
            let waited = gather(&state, &ready, "p", &psyop(json!({ "sources": [{ "type": "timeline", "max_posts": 60 }] })), at(0)).await.expect("gathered");
            assert_eq!((waited.posts.len(), fake.count()), (1, 2));
            // Rule 2: of a dollar, 0.985 is left. A page of 60 could cost 0.90; one of 100 could cost 1.50.
            fake.answer(200, answered(&[("2", "7", "b", 5)], None));
            let it = psyop(json!({ "sources": [{ "type": "search", "query": "a", "max_posts": 60, "priority": 1 }, { "type": "search", "query": "b", "max_posts": 100, "priority": 2 }, { "type": "mentions" }] }));
            let stopped = gather(&state, &ready, "p", &it, at(0)).await.expect("gathered");
            assert_eq!(stopped.posts.iter().map(|post| post.id.as_str()).collect::<Vec<_>>(), ["2"]);
            assert!(stopped.stopped.expect("why").contains("the quota does not cover this"));
            // The mentions were not asked for after it.
            assert_eq!(fake.count(), 3);
            // Rule 4.
            fake.answer(401, json!({ "title": "Unauthorized" }));
            assert!(gather(&state, &ready, "p", &psyop(json!({ "sources": [{ "type": "mentions", "max_posts": 5 }] })), at(0)).await.expect_err("refused").to_string().contains("status 401"));
        });
    }
}
