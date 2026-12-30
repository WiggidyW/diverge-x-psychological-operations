//! The wait for a person to scroll X's For You feed and save posts
//! from it, and the saving.
//!
//! X's API does not give the For You feed: a person sees it at x.com,
//! in the frontend's browser. So a gather whose psyop has a `for_you`
//! source asks a person, and waits.
//!
//! The rules:
//!
//! 1. **A gather waits only where its psyop has a `for_you` source**,
//!    and for that source alone: until enough posts are saved, or the
//!    gather's time runs out.
//! 2. **The tool is then in the mode [`Mode::Scroll`]**, which only an
//!    idle tool goes into, or one whose write queue is being delivered,
//!    which it cuts off: its frontend shows X, as it does when idle,
//!    and a panel with a Save button.
//! 3. **A request stands while it waits**: one sentence and a link,
//!    made again where the civilization let it go. A reply ends the wait,
//!    and what is saved is counted at once: enough, the gather goes
//!    on, and its answer holds the reply; short, the gather is an
//!    error that holds it. Nothing is read from X for the count.
//! 4. **Nothing is captured until a person clicks Save.** A Save is
//!    the page as it is at that moment, read for its posts: see
//!    [`feed`](crate::feed).
//! 5. **A saved post is kept only where the psyop could take it**: it
//!    passes the source's filter by what the page showed of it, and
//!    the psyop has not delivered it before. So nothing is kept that
//!    would not be paid for.
//! 6. **Enough is the source's `max_posts`**, counted in posts kept.
//! 7. **However the wait ends, the tool leaves the mode and the
//!    request is withdrawn**: enough saved, a reply, the time run out, the run
//!    cancelled, the call let go, or the account's sign-in lapsed.
//!    Unless enough were saved, what was saved is forgotten.
//! 8. **One psyop is scrolled for at a time**: the tool has one
//!    browser. What was saved is that psyop's gather's until the
//!    gather ends, and is forgotten then, however it ends.
//! 9. **The rest wait in line**, in the order they were called, each
//!    until the gather before it has ended. A gather's time runs from
//!    its call, so one still in line when its time runs out is an
//!    error, and nobody was asked for it.
//! 10. **Where the authorizer refuses the request, the wait ends at
//!     once**, with what it said: nobody is asked again until the tool
//!     next starts.

use std::time::Duration;

use chrono::{DateTime, Utc};
use serde_json::{Value, json};
use sqlx::{PgPool, Row as _};
use tokio::time::Instant;

use crate::asks;
use crate::feed;
use crate::gate::{Asking, Mode};
use crate::gather::{foreseen, scrolled};
use crate::psyops::{Filter, Kept, POSTS, SourceType};
use crate::state::State;
use crate::store::failed;

/// Why people are asked, for whoever authorizes it.
const WHY: &str = "To ask people to save posts from X's For You feed for a psyop.";

/// What a person is scrolling for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scroll {
    /// The psyop.
    pub psyop: String,
    /// How many posts it wants: rule 6.
    pub wanted: u64,
    /// Which posts its source keeps: rule 5.
    pub filter: Option<Filter>,
}

/// What takes the tool out of the mode, however the wait ends: rule 7.
struct Leaving<'a>(&'a State);

impl Drop for Leaving<'_> {
    fn drop(&mut self) {
        self.0.scroll.send_replace(None);
        self.0.mode.send_if_modified(|mode| {
            let scrolling = *mode == Mode::Scroll;
            if scrolling {
                *mode = Mode::Idle;
            }
            scrolling
        });
    }
}

/// What the request says: rule 3.
pub fn text(agent: Option<&str>, psyop: &str, wanted: u64, frontend: Option<&str>) -> String {
    let agent = agent.map_or_else(|| "An agent".to_string(), |name| format!("The agent `{name}`"));
    let place = match frontend {
        Some(frontend) => format!("[open the tool's frontend]({frontend})"),
        None => "open the tool's frontend".to_string(),
    };
    format!("{agent} wants {wanted} posts from its For You feed on X, for its psyop `{psyop}`: {place}, scroll the feed, and click Save as you go, until it has them. A reply ends the wait, and is given to the agent.")
}

/// Forget what was saved.
pub async fn forgotten(instance: &PgPool) -> Result<(), String> {
    sqlx::query("delete from for_you").execute(instance).await.map_err(failed)?;
    Ok(())
}

/// A wait that ended with enough saved. While it is held, what was
/// saved is this gather's, and no other psyop is scrolled for: rule
/// 8.
pub struct Waited<'a> {
    /// How long the wait took.
    pub took: Duration,
    /// What a person replied, where a reply ended the wait: rule 3.
    pub reply: Option<Vec<rmcp::model::ContentBlock>>,
    /// What keeps another psyop from being scrolled for, where a
    /// person was waited for.
    one: Option<tokio::sync::MutexGuard<'a, ()>>,
}

impl Waited<'_> {
    /// Whether a person was waited for.
    pub fn scrolled(&self) -> bool {
        self.one.is_some()
    }
}

/// Wait for a person to save what the psyop's For You source wants:
/// rules 1 to 3 and 6 to 8. At once, where it has no such source.
pub async fn waited<'a>(state: &'a State, kept: &Kept, timeout: Duration) -> Result<Waited<'a>, String> {
    // Rule 1.
    let Some(source) = kept.psyop.sources.iter().find(|source| source.r#type == SourceType::ForYou) else { return Ok(Waited { took: Duration::ZERO, reply: None, one: None }) };
    let wanted = source.max_posts.unwrap_or(POSTS);
    let instance = state.store.instance(&state.client).await?;
    let began = Instant::now();
    let until = began + timeout;
    // Rules 8 and 9.
    let Ok(one) = tokio::time::timeout_at(until, state.scrolling.lock()).await else {
        return Err(format!("the psyop was still in line after {} seconds, behind another of this agent's that is scrolled for: the tool has one browser, and nobody was asked for this one. `run_psyop_gather` joins the line again", timeout.as_secs()));
    };
    // Rule 10, for a request refused before.
    let refused = |why: &str| format!("nobody is asked to save posts from the For You feed: {why}");
    if let Some(why) = state.asks.refused() {
        return Err(refused(why));
    }
    // Rule 2.
    if !matches!(*state.mode.borrow(), Mode::Idle | Mode::Deliver) {
        return Err("the tool is not idle, so nobody can be asked to scroll: `get_status` says what it waits for".to_string());
    }
    forgotten(instance).await?;
    state.scroll.send_replace(Some(Scroll { psyop: kept.name.clone(), wanted, filter: source.filter.clone() }));
    // Taken from the delivery of the write queue, where that was on:
    // it is told, and withdraws what it asks.
    state.mode.send_replace(Mode::Scroll);
    state.queued.notify_one();
    let _leaving = Leaving(state);
    let own = state.own()?;
    let text = text(own.agent.name.as_deref(), &kept.name, wanted, asks::frontend(own).as_deref());
    // Rule 3.
    let mut asking = Asking::begun(true, WHY);
    let outcome = loop {
        // Rule 7.
        if *state.mode.borrow() != Mode::Scroll {
            break Err("the tool left scroll mode before enough posts were saved: `get_status` says what it waits for now".to_string());
        }
        let saved = match scrolled(instance).await {
            Ok(saved) => saved,
            Err(why) => break Err(why),
        };
        // Rule 6.
        if saved >= wanted {
            break Ok((began.elapsed(), None));
        }
        // Rule 10.
        if let Some(why) = state.asks.refused() {
            break Err(refused(why));
        }
        if Instant::now() >= until {
            break Err(format!("nobody saved enough posts from the For You feed in {} seconds: {saved} of {wanted} were saved, and nothing is kept of them. A person was asked; `run_psyop_gather` asks again", timeout.as_secs()));
        }
        // Rule 3: a reply, against what is saved by then.
        if let Some(reply) = asking.pass(state, &text, &state.saved).await {
            break match scrolled(instance).await {
                Ok(saved) if saved >= wanted => Ok((began.elapsed(), Some(reply))),
                Ok(saved) => Err(format!("a person answered before enough posts were saved from the For You feed: {saved} of {wanted} were saved, nothing is kept of them, and `run_psyop_gather` asks again. {}", asks::replied(&reply))),
                Err(why) => Err(why),
            };
        }
    };
    asking.ended().await;
    if outcome.is_err() {
        forgotten(instance).await?;
    }
    outcome.map(|(took, reply)| Waited { took, reply, one: Some(one) })
}

/// A person clicked Save: rules 4 and 5. Answers how many posts were
/// on the page, how many of them were new and kept, and how many are
/// saved of how many wanted.
pub async fn saved(state: &State, now: DateTime<Utc>) -> Result<Value, String> {
    let scroll = state.scroll.borrow().clone();
    let Some(scroll) = scroll else { return Err("no psyop is waiting for posts to be saved now".to_string()) };
    // Rule 4.
    let seen = feed::read(&state.desktop.page().await?);
    let instance = state.store.instance(&state.client).await?;
    // Rule 5.
    let ids: Vec<&str> = seen.iter().map(|seen| seen.id.as_str()).collect();
    let before: Vec<String> = sqlx::query("select post_id from delivered where psyop = $1 and post_id = any($2)").bind(&scroll.psyop).bind(&ids).fetch_all(instance).await.map_err(failed)?.iter().map(|row| row.try_get("post_id").map_err(failed)).collect::<Result<_, _>>()?;
    let count = |count: Option<u64>| count.and_then(|count| i64::try_from(count).ok());
    // One Save is kept whole or not at all, and counted as it is kept:
    // the gather that waits sees all of it at once, and takes what was
    // saved only after this has counted it.
    let mut whole = instance.begin().await.map_err(failed)?;
    let mut new = 0;
    for post in &seen {
        if before.contains(&post.id) || scroll.filter.as_ref().is_some_and(|filter| !foreseen(filter, &post.noted, now)) {
            continue;
        }
        let kept = sqlx::query("insert into for_you (post_id, seen, likes, reposts, replies, views, posted) values ($1, $2, $3, $4, $5, $6, $7) on conflict (post_id) do nothing")
            .bind(&post.id)
            .bind(now)
            .bind(count(post.noted.likes))
            .bind(count(post.noted.reposts))
            .bind(count(post.noted.replies))
            .bind(count(post.noted.views))
            .bind(post.noted.posted)
            .execute(&mut *whole)
            .await
            .map_err(failed)?;
        new += kept.rows_affected();
    }
    let saved: i64 = sqlx::query("select count(*) as saved from for_you").fetch_one(&mut *whole).await.map_err(failed)?.try_get("saved").map_err(failed)?;
    whole.commit().await.map_err(failed)?;
    let saved = u64::try_from(saved).unwrap_or(0).min(scroll.wanted);
    // The wait looks at once.
    state.saved.notify_one();
    Ok(json!({ "on_page": seen.len(), "new": new, "saved": saved, "wanted": scroll.wanted }))
}

/// What the frontend's panel shows of the wait, where there is one.
pub async fn shown(state: &State) -> Option<Value> {
    let scroll = state.scroll.borrow().clone()?;
    let instance = state.store.instance(&state.client).await.ok()?;
    let saved = scrolled(instance).await.ok()?.min(scroll.wanted);
    Some(json!({ "psyop": scroll.psyop, "saved": saved, "wanted": scroll.wanted }))
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::asks::Ended;
    use crate::credentials::seed;
    use crate::psyops::tests::psyop;
    use crate::state::{Shared, at, block_on, faked};
    use crate::x::calls;
    use crate::x::model::answered;
    use crate::{psyops, run};

    /// Wait for `what` to hold, looking often, for a few seconds at
    /// most.
    async fn until(what: impl Fn() -> bool, of: &str) {
        for _ in 0..400 {
            if what() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("it never came to be that {of}");
    }

    fn mode(state: &Shared) -> Mode {
        *state.mode.borrow()
    }

    /// A tool that is set up and idle, with a psyop `fy` that wants
    /// two For You posts of ten likes at least, and has no stage.
    async fn idle(what: &str) -> Option<(Shared, Arc<crate::x::client::fake::Fake>)> {
        let (state, x) = faked(what).await?;
        seed(&state, true, Some(at(172_800))).await;
        state.mode.send_replace(Mode::Idle);
        psyops::set(&state, "fy", psyop(json!({ "sources": [{ "type": "for_you", "max_posts": 2, "filter": { "min_likes": 10 } }] })), at(0)).await.expect("set");
        Some((state, x))
    }

    /// The page the browser is at, for a test.
    fn at_page(state: &Shared, posts: &[(&str, &str, Option<&str>)]) {
        state.desktop.shows.send_replace(Some(feed::page(posts)));
    }

    #[test]
    fn a_request_names_the_agent_the_psyop_and_how_many_are_wanted() {
        assert_eq!(text(Some("alice"), "eth", 30, Some("diverge://x")), "The agent `alice` wants 30 posts from its For You feed on X, for its psyop `eth`: [open the tool's frontend](diverge://x), scroll the feed, and click Save as you go, until it has them. A reply ends the wait, and is given to the agent.");
        assert!(text(None, "eth", 1, None).starts_with("An agent wants 1 posts"));
    }

    #[test]
    fn a_gather_waits_for_a_person_to_save_enough() {
        block_on(async {
            let Some((state, x)) = idle("scroll").await else { return };
            let asks = state.asks_fake();
            let gathering = {
                let state = Arc::clone(&state);
                tokio::spawn(async move { run::gather(&state, "fy", Duration::from_secs(3600), at(0)).await })
            };
            // Rules 2 and 3.
            until(|| mode(&state) == Mode::Scroll && asks.texts().len() == 1, "a person is asked to scroll").await;
            assert!(asks.texts()[0].contains("wants 2 posts from its For You feed on X, for its psyop `fy`"));
            assert_eq!(shown(&state).await, Some(json!({ "psyop": "fy", "saved": 0, "wanted": 2 })));
            // Rule 5: one of these two has too few likes, by what the page shows.
            at_page(&state, &[("101", "12.3K", Some("1.4M views")), ("102", "7", None)]);
            assert_eq!(saved(&state, at(1)).await, Ok(json!({ "on_page": 2, "new": 1, "saved": 1, "wanted": 2 })));
            // Saved again, nothing is new.
            assert_eq!(saved(&state, at(2)).await.expect("saved")["new"], json!(0));
            // Rule 3: let go by the civilization while posts are wanted, the request is made again.
            asks.end(0, Ended::Over);
            until(|| asks.texts().len() == 2, "the request is made again").await;
            assert_eq!(mode(&state), Mode::Scroll);
            // One this psyop delivered before is not kept either.
            let instance = state.store.instance(&state.client).await.expect("the database");
            sqlx::query("insert into delivered (psyop, post_id) values ('fy', '104')").execute(instance).await.expect("delivered");
            at_page(&state, &[("104", "500", None), ("103", "50", None)]);
            x.answer(200, answered(&[("103", "7", "c", 50), ("101", "8", "a", 12_300)], None));
            assert_eq!(saved(&state, at(3)).await, Ok(json!({ "on_page": 2, "new": 1, "saved": 2, "wanted": 2 })));
            // Rules 6 and 7: enough. The gather goes on, and reads what was saved through the API.
            let gathered = gathering.await.expect("the gather").expect("gathered");
            assert_eq!((gathered["gathered"].clone(), gathered["queued"].clone(), gathered["ended"].clone()), (json!(2), json!(2), json!("delivered")));
            assert_eq!(x.calls(), [format!("GET {}", calls::posts(&["103", "101"], false))]);
            assert_eq!((mode(&state), asks.withdrawn(1), scrolled(instance).await, shown(&state).await), (Mode::Idle, true, Ok(0), None));
            // Outside the mode, a Save is refused.
            assert!(saved(&state, at(4)).await.expect_err("no wait").contains("no psyop is waiting"));
        });
    }

    #[test]
    fn a_wait_that_runs_out_or_is_cancelled_leaves_nothing() {
        block_on(async {
            let Some((state, x)) = idle("scroll_ends").await else { return };
            let asks = state.asks_fake();
            let instance = state.store.instance(&state.client).await.expect("the database");
            // Rule 7: the time runs out, with one of two saved.
            let gathering = {
                let state = Arc::clone(&state);
                tokio::spawn(async move { run::gather(&state, "fy", Duration::from_millis(400), at(0)).await })
            };
            until(|| mode(&state) == Mode::Scroll, "the tool is scrolled for").await;
            at_page(&state, &[("101", "50", None)]);
            saved(&state, at(1)).await.expect("saved");
            let why = gathering.await.expect("the gather").expect_err("ran out");
            assert!(why.contains("the psyop `fy` gathered nothing: nobody saved enough posts from the For You feed in 0 seconds: 1 of 2 were saved"), "{why}");
            assert_eq!((mode(&state), asks.withdrawn(0), scrolled(instance).await, x.count()), (Mode::Idle, true, Ok(0), 0));
            assert_eq!(psyops::get(&state, "fy").await.expect("a psyop").get("progress"), None);
            // Cancelled while it waits.
            let gathering = {
                let state = Arc::clone(&state);
                tokio::spawn(async move { run::gather(&state, "fy", Duration::from_secs(3600), at(10)).await })
            };
            until(|| mode(&state) == Mode::Scroll && asks.texts().len() == 2, "a person is asked again").await;
            at_page(&state, &[("105", "50", None)]);
            saved(&state, at(11)).await.expect("saved");
            // Rule 9: another psyop waits in line meanwhile, and one whose time runs out there asked nobody.
            psyops::set(&state, "other", psyop(json!({ "sources": [{ "type": "for_you", "max_posts": 2 }] })), at(11)).await.expect("set");
            assert!(run::gather(&state, "other", Duration::from_millis(300), at(11)).await.expect_err("in line").contains("the psyop was still in line after 0 seconds"));
            assert_eq!((asks.texts().len(), shown(&state).await.expect("a wait")["psyop"].clone(), state.holds.held()), (2, json!("fy"), 10));
            assert_eq!(run::cancel(&state, "fy", at(12)).await, Ok(json!({ "name": "fy", "cancelled": true, "was": "a gather in progress" })));
            assert!(gathering.await.expect("the gather").expect_err("cancelled").contains("the run was cancelled"));
            assert_eq!((mode(&state), asks.withdrawn(1), scrolled(instance).await), (Mode::Idle, true, Ok(0)));
            // A tool that is not idle asks nobody.
            state.mode.send_replace(Mode::Account);
            assert!(run::gather(&state, "fy", Duration::from_secs(60), at(13)).await.expect_err("not idle").contains("the tool is not idle"));
            assert_eq!(mode(&state), Mode::Account);
            // And one that leaves the mode while it waits ends the wait.
            state.mode.send_replace(Mode::Idle);
            let gathering = {
                let state = Arc::clone(&state);
                tokio::spawn(async move { run::gather(&state, "fy", Duration::from_secs(3600), at(20)).await })
            };
            until(|| mode(&state) == Mode::Scroll, "the tool is scrolled for").await;
            state.mode.send_replace(Mode::Account);
            assert!(gathering.await.expect("the gather").expect_err("left").contains("the tool left scroll mode"));
            assert_eq!(mode(&state), Mode::Account);
            // Rule 8: a gather that fails at X, after a person saved enough, keeps nothing of it either.
            state.mode.send_replace(Mode::Idle);
            let gathering = {
                let state = Arc::clone(&state);
                tokio::spawn(async move { run::gather(&state, "fy", Duration::from_secs(3600), at(30)).await })
            };
            until(|| mode(&state) == Mode::Scroll, "the tool is scrolled for").await;
            x.answer(401, json!({ "title": "Unauthorized" }));
            at_page(&state, &[("106", "50", None), ("107", "60", None)]);
            saved(&state, at(31)).await.expect("saved");
            assert!(gathering.await.expect("the gather").expect_err("refused").contains("status 401"));
            assert_eq!((mode(&state), scrolled(instance).await, state.holds.held()), (Mode::Idle, Ok(0), 0));
        });
    }

    #[test]
    fn gathers_that_need_a_person_wait_in_line() {
        block_on(async {
            let Some((state, x)) = idle("scroll_line").await else { return };
            let asks = state.asks_fake();
            psyops::set(&state, "other", psyop(json!({ "sources": [{ "type": "for_you", "max_posts": 1 }] })), at(0)).await.expect("set");
            let gathering = |name: &'static str| {
                let state = Arc::clone(&state);
                tokio::spawn(async move { run::gather(&state, name, Duration::from_secs(3600), at(0)).await })
            };
            let scrolled_for = |name: &str| {
                let scroll = state.scroll.borrow().clone();
                mode(&state) == Mode::Scroll && scroll.is_some_and(|scroll| scroll.psyop == name)
            };
            // Rules 8 and 9: the first is scrolled for, and the second is asked for nothing yet.
            let first = gathering("fy");
            until(|| scrolled_for("fy") && asks.texts().len() == 1, "the first is scrolled for").await;
            let second = gathering("other");
            tokio::time::sleep(Duration::from_millis(150)).await;
            assert!(scrolled_for("fy") && asks.texts().len() == 1 && !second.is_finished());
            // Each holds what it could cost, in line as at the front.
            assert_eq!(state.holds.held(), 15);
            // A cancel takes one out of the line, and leaves the one at the front as it is.
            assert_eq!(run::cancel(&state, "other", at(1)).await.expect("cancelled")["cancelled"], json!(true));
            assert!(second.await.expect("the gather").expect_err("cancelled").contains("the run was cancelled"));
            assert!(scrolled_for("fy") && asks.texts().len() == 1 && !asks.withdrawn(0));
            // In line again, it comes to the front when the first has ended: gathered, and delivered.
            let second = gathering("other");
            tokio::time::sleep(Duration::from_millis(150)).await;
            x.answer(200, answered(&[("201", "7", "a", 50), ("202", "8", "b", 60)], None));
            at_page(&state, &[("201", "50", None), ("202", "60", None)]);
            saved(&state, at(2)).await.expect("saved");
            assert_eq!(first.await.expect("the gather").expect("gathered")["queued"], json!(2));
            until(|| scrolled_for("other") && asks.texts().len() == 2, "the second is scrolled for").await;
            assert!(asks.withdrawn(0) && asks.texts()[1].contains("wants 1 posts from its For You feed on X, for its psyop `other`"));
            // What was saved for the first is not the second's.
            assert_eq!(shown(&state).await, Some(json!({ "psyop": "other", "saved": 0, "wanted": 1 })));
            x.answer(200, answered(&[("203", "9", "c", 1)], None));
            at_page(&state, &[("203", "1", None)]);
            saved(&state, at(3)).await.expect("saved");
            assert_eq!(second.await.expect("the gather").expect("gathered")["queued"], json!(1));
            assert_eq!((mode(&state), asks.withdrawn(1), state.holds.held()), (Mode::Idle, true, 0));
        });
    }

    #[test]
    fn a_reply_or_a_refusal_ends_the_wait_and_a_refused_tool_asks_nobody_again() {
        block_on(async {
            let Some((state, x)) = idle("scroll_refused").await else { return };
            let asks = state.asks_fake();
            let gathering = || {
                let state = Arc::clone(&state);
                tokio::spawn(async move { run::gather(&state, "fy", Duration::from_secs(3600), at(0)).await })
            };
            // Rule 3: a reply, and too few are saved.
            let answered = gathering();
            until(|| asks.texts().len() == 1, "a person is asked").await;
            asks.end(0, Ended::Answered(vec![rmcp::model::ContentBlock::text("Not now.")]));
            let why = answered.await.expect("the gather").expect_err("too few");
            assert!(why.contains("0 of 2 were saved") && why.ends_with("Their reply: Not now."), "{why}");
            // Rule 10: refused, it ends at once, and gives back all it held.
            let refused = gathering();
            until(|| asks.texts().len() == 2, "a person is asked").await;
            assert!(state.holds.held() > 0);
            asks.end(1, Ended::Refused(Some("ask Dana first".to_string())));
            let why = refused.await.expect("the gather").expect_err("refused");
            assert!(why.contains("nobody is asked to save posts from the For You feed: this tool is not authorized to ask people for anything: ask Dana first"), "{why}");
            assert_eq!((mode(&state), shown(&state).await, state.holds.held(), state.running.borrow().len()), (Mode::Idle, None, 0, 0));
            // And the next one is told so without anyone being asked.
            let why = gathering().await.expect("the gather").expect_err("refused before");
            assert!(why.contains("ask Dana first"), "{why}");
            assert_eq!((asks.texts().len(), mode(&state), state.holds.held(), x.count()), (2, Mode::Idle, 0, 0));
        });
    }
}
