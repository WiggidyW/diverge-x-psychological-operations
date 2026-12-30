//! The write queue: the replies and quotes X would not take through
//! its API, kept for a person to post by hand.
//!
//! X's API refuses a reply or a quote where the account "has not been
//! mentioned or is not part of the conversation thread". X's own site
//! refuses the same account nothing of the kind. So what the API
//! refuses that way is kept, and a person posts it in the frontend's
//! browser, as the agent's account.
//!
//! The rules:
//!
//! 1. **Only that refusal is kept**: X's status 403, with a reason
//!    that holds [`REASON`]. Any other refusal is the agent's to read.
//! 2. **What is kept is done**: the post is replied to, or quoted,
//!    once, and one that waits here counts. The agent that removes it
//!    may do it again.
//! 3. **[`MOST`] wait at most.** One past that is refused, with X's
//!    reason.
//! 4. **The oldest is the front one**, and the one a person is shown.
//! 5. **A timer begins when one joins**, and begins again with each
//!    that joins after it: see [`since`]. A person is asked only when
//!    it has run out, so that an agent in the middle of many replies
//!    has people asked once.
//! 6. **The agent is told nothing when a person posts one.** It leaves
//!    the queue, and `list_write_queue` no longer lists it.
//! 7. **People are asked when the timer has run out**, posts wait, the
//!    tool is idle, and no gather is scrolled for or waits in line to
//!    be. The tool is then in the mode [`Mode::Deliver`], the least of
//!    its modes: its frontend is the front post's page on X, with a
//!    panel that holds the post's text.
//! 8. **A request stands while it is in the mode**, as the X App's
//!    and the account's do: one sentence and a link. It takes no
//!    answer, and is made again where the civilization let it go and posts
//!    still wait.
//! 9. **One that joins meanwhile joins, and begins no timer**: the
//!    person who is posting comes to it.
//! 10. **The mode ends when the queue is empty, or when another takes
//!     its place**: a gather's scroll, or a sign-in that lapsed. Where
//!     posts are left, the timer begins again.
//! 11. **A person says when a post is posted**, and nothing is
//!     detected. It is the front one that is taken, and only by what
//!     names it: a second click, for one already taken, takes nothing.
//! 12. **The timer is kept in the database**, so a tool that was
//!     stopped before it ran out finds it when it next starts.

use std::io::Write as _;
use std::time::Duration;

use chrono::{DateTime, TimeDelta, Utc};
use serde_json::{Value, json};
use sqlx::{PgPool, Row as _};

use crate::asks;
use crate::gate::{Asking, Mode};
use crate::page::{self, Asked};
use crate::read::said;
use crate::state::{Shared, State};
use crate::store::failed;
use crate::x::client::Failure;

/// Why people are asked, for whoever authorizes it.
const WHY: &str = "To ask people to post what waits in the agent's write queue.";

/// What X's reason holds, where the refusal is the one kept: rule 1.
pub const REASON: &str = "not allowed because";

/// How many wait at most: rule 3.
pub const MOST: i64 = 100;

/// What a person is to post.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A reply to a post.
    Reply,
    /// A quote of a post.
    Quote,
}

impl Kind {
    /// It, as it is kept and said.
    pub fn name(self) -> &'static str {
        match self {
            Kind::Reply => "reply",
            Kind::Quote => "quote",
        }
    }

    /// What it is kept as done by: rule 2.
    pub fn action(self) -> &'static str {
        match self {
            Kind::Reply => "reply",
            Kind::Quote => "share",
        }
    }

    fn named(name: &str) -> Kind {
        if name == "quote" { Kind::Quote } else { Kind::Reply }
    }
}

/// One that waits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    /// Its place in the queue, which names it.
    pub id: i64,
    /// What it is.
    pub kind: Kind,
    /// The post it replies to, or quotes.
    pub post_id: String,
    /// What it says.
    pub text: String,
    /// Why X would not take it.
    pub why: String,
    /// When it joined.
    pub queued: DateTime<Utc>,
}

impl Item {
    fn of(row: &sqlx::postgres::PgRow) -> Result<Item, String> {
        let kind: String = row.try_get("kind").map_err(failed)?;
        Ok(Item { id: row.try_get("id").map_err(failed)?, kind: Kind::named(&kind), post_id: row.try_get("post_id").map_err(failed)?, text: row.try_get("text").map_err(failed)?, why: row.try_get("why").map_err(failed)?, queued: row.try_get("queued").map_err(failed)? })
    }

    fn said(&self) -> Value {
        json!({ "id": self.id, "kind": self.kind.name(), "post_id": self.post_id, "text": self.text, "why": self.why, "queued": said(self.queued) })
    }
}

/// X's reason, where `failure` is the refusal that is kept: rule 1.
pub fn reason(failure: &Failure) -> Option<&str> {
    match failure {
        Failure::Refused { status: 403, why } if why.contains(REASON) => Some(why),
        _ => None,
    }
}

/// How many wait.
pub async fn count(instance: &PgPool) -> Result<u64, String> {
    let count: i64 = sqlx::query("select count(*) as waiting from write_queue").fetch_one(instance).await.map_err(failed)?.try_get("waiting").map_err(failed)?;
    Ok(u64::try_from(count).unwrap_or_default())
}

/// When the timer began, where one has: rule 5.
pub async fn since(instance: &PgPool) -> Result<Option<DateTime<Utc>>, String> {
    let row = sqlx::query("select since from write_timer").fetch_optional(instance).await.map_err(failed)?;
    row.map(|row| row.try_get("since").map_err(failed)).transpose()
}

/// Begin the timer again, at `now`: rule 5.
pub async fn begun(instance: &PgPool, now: DateTime<Utc>) -> Result<(), String> {
    sqlx::query("insert into write_timer (since) values ($1) on conflict (one) do update set since = excluded.since").bind(now).execute(instance).await.map_err(failed)?;
    Ok(())
}

/// Keep what X refused, for a person: rules 3 and 5. Answers what
/// names it in the queue.
pub async fn put(state: &State, kind: Kind, post_id: &str, text: &str, why: &str, now: DateTime<Utc>) -> Result<i64, String> {
    let instance = state.store.instance(&state.client).await?;
    let kept = sqlx::query("insert into write_queue (kind, post_id, text, why, queued) select $1, $2, $3, $4, $5 where (select count(*) from write_queue) < $6 returning id").bind(kind.name()).bind(post_id).bind(text).bind(why).bind(now).bind(MOST).fetch_optional(instance).await.map_err(failed)?;
    let Some(kept) = kept else {
        return Err(format!("X refused this through its API, with: {why}. A person could post it by hand, and {MOST} posts wait for one already, which is the most: `list_write_queue` lists them, and `remove_from_write_queue` makes room"));
    };
    // Rules 5 and 9.
    if *state.mode.borrow() != Mode::Deliver {
        begun(instance, now).await?;
    }
    state.queued.notify_one();
    kept.try_get("id").map_err(failed)
}

/// The front one, where any waits: rule 4.
pub async fn front(instance: &PgPool) -> Result<Option<Item>, String> {
    let row = sqlx::query("select id, kind, post_id, text, why, queued from write_queue order by id limit 1").fetch_optional(instance).await.map_err(failed)?;
    row.as_ref().map(Item::of).transpose()
}

/// `list_write_queue`: what waits for a person, the oldest first.
pub async fn list(state: &State, asked: Asked<'_>) -> Result<Value, String> {
    let instance = state.store.instance(&state.client).await?;
    let rows = sqlx::query("select id, kind, post_id, text, why, queued from write_queue order by id").fetch_all(instance).await.map_err(failed)?;
    let all: Vec<Item> = rows.iter().map(Item::of).collect::<Result<_, _>>()?;
    // The queue is in the order posts joined, so a cursor is one in it.
    let (page, more_before, more_after) = page::cut(all, asked, |queue, cursor| match queue.iter().position(|item| item.id.to_string() == cursor) {
        Some(place) => Ok((place, place + 1)),
        None => Err(format!("{cursor} names nothing in the write queue, so nothing is before or after it")),
    })?;
    Ok(page::answered("writes", page.iter().map(Item::said).collect(), more_before, more_after))
}

/// Take `id` out of the queue. Answers it, where it was there.
async fn taken(instance: &PgPool, id: i64) -> Result<Option<Item>, String> {
    let row = sqlx::query("delete from write_queue where id = $1 returning id, kind, post_id, text, why, queued").bind(id).fetch_optional(instance).await.map_err(failed)?;
    row.as_ref().map(Item::of).transpose()
}

/// `remove_from_write_queue`: the agent withdraws one, and may do it
/// again: rule 2.
pub async fn remove(state: &State, id: u64) -> Result<Value, String> {
    let instance = state.store.instance(&state.client).await?;
    let Some(item) = taken(instance, i64::try_from(id).unwrap_or(i64::MAX)).await? else {
        return Err(format!("{id} names nothing in the write queue: `list_write_queue` lists what waits"));
    };
    crate::write::forget(instance, item.kind.action(), &item.post_id).await?;
    state.queued.notify_one();
    Ok(json!({ "removed": item.said(), "write_queue": count(instance).await? }))
}

/// The page of a post on X, where a person replies to it or quotes it.
pub fn address(post_id: &str) -> String {
    format!("https://x.com/i/web/status/{post_id}")
}

/// What the request says: rule 8.
pub fn text(agent: Option<&str>, waiting: u64, frontend: Option<&str>) -> String {
    let agent = agent.map_or_else(|| "An agent".to_string(), |name| format!("The agent `{name}`"));
    let posts = if waiting == 1 { "1 post".to_string() } else { format!("{waiting} posts") };
    let place = match frontend {
        Some(frontend) => format!("[open the tool's frontend]({frontend})"),
        None => "open the tool's frontend".to_string(),
    };
    format!("{agent} has {posts} that X would not take from a program, to be posted by hand as its X account: {place}, and post each as the panel there says.")
}

/// What the frontend's panel shows of the front one, where the queue
/// is delivered and holds any.
pub async fn shown(state: &State) -> Option<Value> {
    let instance = state.store.instance(&state.client).await.ok()?;
    let front = front(instance).await.ok()??;
    let waiting = count(instance).await.ok()?;
    Some(json!({ "id": front.id, "kind": front.kind.name(), "post_id": front.post_id, "text": front.text, "waiting": waiting }))
}

/// A person says the post `id` is posted: rule 11. Answers whether it
/// was the front one, and so taken, and how many wait.
pub async fn posted(state: &State, id: u64) -> Result<Value, String> {
    let instance = state.store.instance(&state.client).await?;
    let taken = sqlx::query("delete from write_queue where id = $1 and id = (select min(id) from write_queue) returning id").bind(i64::try_from(id).unwrap_or(i64::MAX)).fetch_optional(instance).await.map_err(failed)?;
    state.queued.notify_one();
    Ok(json!({ "posted": taken.is_some(), "write_queue": count(instance).await? }))
}

/// Wait until the timer has run out and posts wait: rules 5 and 12.
async fn due(state: &State, instance: &PgPool) -> Result<(), String> {
    loop {
        let rest = match (count(instance).await?, since(instance).await?) {
            (0, _) => None,
            // Posts with no timer were never timed: they are due.
            (_, None) => Some(Duration::ZERO),
            (_, Some(since)) => Some((since + TimeDelta::from_std(state.pace.settle).unwrap_or(TimeDelta::MAX) - Utc::now()).to_std().unwrap_or(Duration::ZERO)),
        };
        match rest {
            Some(rest) if rest.is_zero() => return Ok(()),
            Some(rest) => {
                tokio::select! {
                    () = tokio::time::sleep(rest) => {}
                    () = state.queued.notified() => {}
                }
            }
            None => state.queued.notified().await,
        }
    }
}

/// Keep the request standing while the tool is in the mode and posts
/// wait, and the browser at the front one's page: rules 8 and 10.
async fn asked(state: &State, instance: &PgPool) -> Result<(), String> {
    let own = state.own()?;
    let frontend = asks::frontend(own);
    let mut asking = Asking::begun(false, WHY);
    let outcome = loop {
        // Rule 10.
        if *state.mode.borrow() != Mode::Deliver {
            break Ok(());
        }
        let (front, waiting) = match (front(instance).await, count(instance).await) {
            (Ok(Some(front)), Ok(waiting)) => (front, waiting),
            (Ok(None), _) => break Ok(()),
            (Err(why), _) | (_, Err(why)) => break Err(why),
        };
        // The browser follows the front one: the desktop looks again
        // when the mode is told, changed or not.
        let moved = state.front.send_if_modified(|at| {
            let moved = at.as_deref() != Some(front.post_id.as_str());
            if moved {
                *at = Some(front.post_id.clone());
            }
            moved
        });
        if moved {
            state.mode.send_modify(|_| {});
        }
        asking.pass(state, &text(own.agent.name.as_deref(), waiting, frontend.as_deref()), &state.queued).await;
    };
    asking.ended().await;
    outcome
}

/// One delivery, from the timer's running out to the mode's end: rules
/// 7 to 10.
async fn pass(state: &State) -> Result<(), String> {
    let instance = state.store.instance(&state.client).await?;
    due(state, instance).await?;
    // Rule 7: the least of the modes. A gather that is scrolled for, or
    // waits in line to be, holds or is owed what this tries.
    let free = state.scrolling.try_lock().is_ok()
        && state.mode.send_if_modified(|mode| {
            let idle = *mode == Mode::Idle;
            if idle {
                *mode = Mode::Deliver;
            }
            idle
        });
    if !free {
        let mut mode = state.mode.subscribe();
        tokio::select! {
            _ = mode.changed() => {}
            () = tokio::time::sleep(state.pace.every) => {}
        }
        return Ok(());
    }
    let outcome = asked(state, instance).await;
    state.front.send_replace(None);
    state.mode.send_if_modified(|mode| {
        let delivering = *mode == Mode::Deliver;
        if delivering {
            *mode = Mode::Idle;
        }
        delivering
    });
    // Rule 10.
    if count(instance).await? > 0 {
        begun(instance, Utc::now()).await?;
    }
    outcome
}

/// The delivery of the write queue, for the container's life. It is
/// begun once, when the tool is registered: so a timer that ran out
/// while the tool was stopped is found then. Rule 12.
pub async fn run(state: Shared) {
    loop {
        if let Err(why) = pass(&state).await {
            let _ = writeln!(std::io::stderr(), "{why}");
            tokio::time::sleep(state.pace.later).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use tokio::time::Instant;

    use super::*;
    use crate::asks::Ended;
    use crate::credentials::seed;
    use crate::psyops::tests::psyop;
    use crate::state::{at, block_on, faked};
    use crate::write::{Posting, post};
    use crate::{desktop, psyops};

    /// Wait for `what` to hold, looking often, for a few seconds at
    /// most.
    async fn until(what: impl Fn() -> bool, of: &str) {
        for _ in 0..600 {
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

    /// Where the browser would be.
    fn browser(state: &Shared) -> String {
        desktop::showing(state).expect("a browser").address
    }

    const LINK: &str = "diverge://tools/77aa/9f2c/0/frontend";

    #[test]
    fn a_request_names_the_agent_how_many_wait_and_the_frontend() {
        assert_eq!(text(Some("alice"), 3, Some(LINK)), format!("The agent `alice` has 3 posts that X would not take from a program, to be posted by hand as its X account: [open the tool's frontend]({LINK}), and post each as the panel there says."));
        assert!(text(None, 1, None).starts_with("An agent has 1 post that X"));
        assert_eq!(address("10"), "https://x.com/i/web/status/10");
    }

    #[test]
    fn people_are_asked_once_the_timer_has_run_out() {
        block_on(async {
            let Some((state, _x)) = faked("deliver").await else { return };
            state.mode.send_replace(Mode::Idle);
            let asks = state.asks_fake();
            let instance = state.store.instance(&state.client).await.expect("the database");
            let task = tokio::spawn(run(Arc::clone(&state)));
            // Nothing waits, so nothing is asked.
            tokio::time::sleep(Duration::from_millis(150)).await;
            assert_eq!((mode(&state), asks.texts().len()), (Mode::Idle, 0));
            // Rule 5: one joins, and another: the timer is from the last.
            put(&state, Kind::Reply, "10", "well said", "why", Utc::now()).await.expect("kept");
            assert_eq!(mode(&state), Mode::Idle);
            tokio::time::sleep(Duration::from_millis(100)).await;
            let last = Instant::now();
            put(&state, Kind::Quote, "11", "look", "why", Utc::now()).await.expect("kept");
            // Rule 7.
            until(|| mode(&state) == Mode::Deliver && asks.texts().len() == 1, "people are asked").await;
            assert!(last.elapsed() >= state.pace.settle, "asked {:?} after the last joined", last.elapsed());
            assert_eq!(asks.texts()[0], text(Some("alice"), 2, Some(LINK)));
            until(|| browser(&state) == address("10"), "the browser is at the front post").await;
            assert_eq!(shown(&state).await, Some(json!({ "id": 1, "kind": "reply", "post_id": "10", "text": "well said", "waiting": 2 })));
            // Rule 9: one that joins meanwhile begins no timer.
            let before = since(instance).await.expect("read");
            put(&state, Kind::Reply, "12", "yes", "why", Utc::now()).await.expect("kept");
            assert_eq!((since(instance).await.expect("read"), mode(&state)), (before, Mode::Deliver));
            // Rule 8: it takes no answer; let go by the civilization while posts wait, it is made again, of what waits then.
            assert!(!asks.respondable(0));
            asks.end(0, Ended::Over);
            until(|| asks.texts().len() == 2, "the request is made again").await;
            assert_eq!(asks.texts()[1], text(Some("alice"), 3, Some(LINK)));
            // Rule 11: only the front one is taken, and the browser goes to the next.
            assert_eq!(posted(&state, 2).await, Ok(json!({ "posted": false, "write_queue": 3 })));
            assert_eq!(posted(&state, 1).await, Ok(json!({ "posted": true, "write_queue": 2 })));
            assert_eq!(posted(&state, 1).await, Ok(json!({ "posted": false, "write_queue": 2 })));
            until(|| browser(&state) == address("11"), "the browser is at the next post").await;
            assert_eq!(shown(&state).await.expect("the front")["kind"], json!("quote"));
            // Rule 10: emptied, the mode ends and the request is withdrawn.
            posted(&state, 2).await.expect("posted");
            posted(&state, 3).await.expect("posted");
            until(|| mode(&state) == Mode::Idle && asks.withdrawn(1), "the delivery is over").await;
            assert_eq!((browser(&state), shown(&state).await, asks.texts().len()), (desktop::HOME.to_string(), None, 2));
            task.abort();
        });
    }

    #[test]
    fn a_timer_that_ran_out_is_found_at_the_start_and_another_mode_takes_its_place() {
        block_on(async {
            let Some((state, _x)) = faked("deliver_start").await else { return };
            seed(&state, true, Some(at(172_800))).await;
            state.mode.send_replace(Mode::Idle);
            let asks = state.asks_fake();
            let instance = state.store.instance(&state.client).await.expect("the database");
            // Rule 12: what joined an hour ago, before the tool was stopped, is due when it starts.
            put(&state, Kind::Reply, "10", "well said", "why", Utc::now() - TimeDelta::hours(1)).await.expect("kept");
            let began = Instant::now();
            let task = tokio::spawn(run(Arc::clone(&state)));
            until(|| mode(&state) == Mode::Deliver && asks.texts().len() == 1, "people are asked at the start").await;
            assert!(began.elapsed() < state.pace.settle);
            // Rule 10: a sign-in that lapsed takes the mode, and the timer begins again.
            let before = since(instance).await.expect("read").expect("a timer");
            state.mode.send_replace(Mode::Account);
            until(|| asks.withdrawn(0), "the request is withdrawn").await;
            until(|| state.front.borrow().is_none(), "the delivery has ended").await;
            let mut again = before;
            for _ in 0..600 {
                again = since(instance).await.expect("read").expect("a timer");
                if again > before {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            assert!(again > before && mode(&state) == Mode::Account && asks.texts().len() == 1);
            // Idle again, people are asked once it has run out.
            state.mode.send_replace(Mode::Idle);
            until(|| mode(&state) == Mode::Deliver && asks.texts().len() == 2, "people are asked again").await;
            assert!(Utc::now() - again >= TimeDelta::from_std(state.pace.settle).expect("a time"));
            // Rule 7: a gather that needs a person takes the mode, and the delivery waits for it.
            psyops::set(&state, "fy", psyop(json!({ "sources": [{ "type": "for_you", "max_posts": 2 }] })), at(0)).await.expect("set");
            let gathering = {
                let state = Arc::clone(&state);
                tokio::spawn(async move { crate::run::gather(&state, "fy", Duration::from_secs(3600), at(0)).await })
            };
            until(|| mode(&state) == Mode::Scroll && asks.withdrawn(1), "the gather took the mode").await;
            assert_eq!(browser(&state), desktop::HOME);
            until(|| asks.texts().len() == 3, "a person is asked to scroll").await;
            assert!(asks.texts()[2].contains("For You"));
            // While it is scrolled for, nobody is asked to deliver, however long.
            tokio::time::sleep(state.pace.settle + Duration::from_millis(150)).await;
            assert_eq!((mode(&state), asks.texts().len()), (Mode::Scroll, 3));
            // The gather over, the delivery comes back.
            crate::run::cancel(&state, "fy", at(1)).await.expect("cancelled");
            assert!(gathering.await.expect("the gather").is_err());
            until(|| mode(&state) == Mode::Deliver && asks.texts().len() == 4, "people are asked again").await;
            assert_eq!(asks.texts()[3], text(Some("alice"), 1, Some(LINK)));
            // The agent withdraws the last one, and the delivery is over.
            remove(&state, 1).await.expect("removed");
            until(|| mode(&state) == Mode::Idle && asks.withdrawn(3), "the delivery is over").await;
            task.abort();
        });
    }

    /// X's refusal of a reply to a thread the account is no part of.
    fn restricted() -> Value {
        json!({ "title": "Forbidden", "detail": "You are not allowed because you have not been mentioned or are not part of the conversation thread.", "status": 403 })
    }

    #[test]
    fn only_the_refusal_of_a_conversation_is_kept() {
        let refused = |status: u16, why: &str| Failure::Refused { status, why: why.to_string() };
        assert_eq!(reason(&refused(403, "Forbidden: You are not allowed because you have not been mentioned")), Some("Forbidden: You are not allowed because you have not been mentioned"));
        for other in [refused(403, "Forbidden: You are not allowed to create a Tweet with duplicate content."), refused(401, "not allowed because"), refused(429, "Too Many Requests"), Failure::Broken("not allowed because".to_string())] {
            assert_eq!(reason(&other), None, "{other}");
        }
    }

    #[test]
    fn what_x_will_not_take_waits_for_a_person() {
        block_on(async {
            let Some((state, fake)) = faked("write_queue").await else { return };
            seed(&state, true, Some(at(172_800))).await;
            let instance = state.store.instance(&state.client).await.expect("the database");
            // Rule 1: the reply is kept, and answered as queued, at no cost.
            fake.answer(403, restricted());
            let queued = post(&state, Posting::Reply("10"), "well said", at(0)).await.expect("queued");
            assert_eq!((queued["queued"].clone(), queued["write_queue_id"].clone(), queued["cost"].clone(), queued["left"].clone()), (json!(true), json!(1), json!(0.0), json!(1.0)));
            assert!(queued["why"].as_str().expect("why").contains("not allowed because"));
            // Rule 5: the timer began then.
            assert_eq!((count(instance).await, since(instance).await), (Ok(1), Ok(Some(at(0)))));
            // Rule 2: it counts as done, and X is not asked again.
            assert!(post(&state, Posting::Reply("10"), "again", at(1)).await.expect_err("once").to_string().contains("replied to post 10 already"));
            // A quote is kept the same way, and the timer begins again.
            fake.answer(403, restricted());
            assert_eq!(post(&state, Posting::Quote("10"), "look", at(60)).await.expect("queued")["write_queue_id"], json!(2));
            assert_eq!(since(instance).await, Ok(Some(at(60))));
            assert!(crate::write::act(&state, crate::write::Act::Repost, "10", at(61)).await.expect_err("once").to_string().contains("quoted or reposted post 10 already"));
            // Rule 1: another refusal is the agent's to read, and is not kept, nor done.
            fake.answer(403, json!({ "title": "Forbidden", "detail": "You are not allowed to create a Tweet with duplicate content.", "status": 403 }));
            assert!(post(&state, Posting::Reply("11"), "same", at(62)).await.expect_err("refused").to_string().contains("status 403"));
            // A post of its own is never kept.
            fake.answer(403, restricted());
            assert!(post(&state, Posting::New, "hello", at(63)).await.is_err());
            assert_eq!((count(instance).await, since(instance).await, fake.count()), (Ok(2), Ok(Some(at(60))), 4));
            // Rule 4, and the list.
            assert_eq!(front(instance).await.expect("read").expect("one").post_id, "10");
            let listed = list(&state, Asked::default()).await.expect("listed");
            assert_eq!(listed["writes"], json!([
                { "id": 1, "kind": "reply", "post_id": "10", "text": "well said", "why": queued["why"], "queued": "2027-01-15T08:00:00Z" },
                { "id": 2, "kind": "quote", "post_id": "10", "text": "look", "why": queued["why"], "queued": "2027-01-15T08:01:00Z" }
            ]));
            let after = list(&state, Asked { after: Some("1"), before: None, count: Some(1) }).await.expect("listed");
            assert_eq!((after["writes"][0]["id"].clone(), after["more_after"].clone()), (json!(2), json!(false)));
            assert!(list(&state, Asked { after: Some("9"), before: None, count: None }).await.expect_err("no place").contains("9 names nothing in the write queue"));
            // Rule 2: removed, it may be replied to again.
            let removed = remove(&state, 1).await.expect("removed");
            assert_eq!((removed["removed"]["post_id"].clone(), removed["write_queue"].clone()), (json!("10"), json!(1)));
            assert!(remove(&state, 1).await.expect_err("gone").contains("1 names nothing in the write queue"));
            fake.answer(201, json!({ "data": { "id": "900" } }));
            assert_eq!(post(&state, Posting::Reply("10"), "well said", at(70)).await.expect("replied")["id"], json!("900"));
            // The status counts what waits.
            assert_eq!(crate::read::get_status(&state, at(71)).await.expect("the status")["write_queue"], json!(1));
        });
    }

    #[test]
    fn the_queue_holds_a_hundred_at_most() {
        block_on(async {
            let Some((state, fake)) = faked("write_queue_full").await else { return };
            seed(&state, true, Some(at(172_800))).await;
            let instance = state.store.instance(&state.client).await.expect("the database");
            for place in 0..MOST {
                put(&state, Kind::Reply, &place.to_string(), "t", "why", at(0)).await.expect("kept");
            }
            // Rule 3: the next is refused with X's reason, and is not kept as done.
            fake.answer(403, restricted());
            let full = post(&state, Posting::Reply("500"), "one more", at(1)).await.expect_err("full").to_string();
            assert!(full.contains("not allowed because") && full.contains("100 posts wait for one already"), "{full}");
            assert_eq!(count(instance).await, Ok(100));
            fake.answer(201, json!({ "data": { "id": "900" } }));
            post(&state, Posting::Reply("500"), "one more", at(2)).await.expect("replied");
        });
    }
}
