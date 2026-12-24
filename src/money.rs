//! What X charges, what was spent, and what is left.
//!
//! X sells its API by use, and states no cost in its answers. So the
//! tool counts what each call costs, by X's price list as X's pricing
//! page stated it on 2026-12-11.
//!
//! The rules:
//!
//! 1. **Money is counted in [`Mills`]**, thousandths of a US dollar,
//!    and said in dollars.
//! 2. **A read costs what it gave back**: each post, each user, and
//!    each picture or video beside a post, at its price. X's page
//!    does not say that it charges for what comes beside a post, and
//!    counting it means the tool never spends more than it says.
//! 3. **Nothing is counted as free.** X says it charges an App for
//!    one post or user once in a UTC day, and calls that no promise;
//!    whatever else calls X with the App is not seen here either. So
//!    the tool counts every one it is given, each time.
//! 4. **A write is charged its price once**, when X takes it.
//! 5. **What is spent is kept for 24 hours**, each with when and by
//!    which call, in the instance's database. The quota is over the
//!    last 24 hours, at every moment.
//! 6. **A call is refused where what is left would not cover the most
//!    it could cost.**
//! 7. **A call holds the most it could cost while it runs**, and what
//!    is held is left to no other call. Holds are taken one at a
//!    time. So calls that run at once cannot together spend past the
//!    quota: each was covered by what the others had not held. What a
//!    call did not spend of its hold is free again when it ends.
//! 8. **A call is covered by the quota, and then by the App's
//!    balance**: see [`covered`], and [`balance`](crate::balance).
//!    The quota is this agent's, and the balance every agent's. Both
//!    are taken from by the most the call could cost before X is
//!    asked, and both are left what it did not spend when it ends.

use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use chrono::{DateTime, TimeDelta, Utc};
use sqlx::{PgPool, Row as _};

use crate::arguments::Mills;
use crate::balance::{self, Taken};
use crate::credentials::Ready;
use crate::state::State;
use crate::store::failed;
use crate::x::client::Failure;

/// X's "Posts: Read", for each post a read gives back.
pub const POST: Mills = 5;
/// X's "User: Read" and "Following/Followers: Read", for each user.
pub const USER: Mills = 10;
/// What a picture or a video beside a post is counted at: rule 2.
pub const MEDIA: Mills = 5;
/// How many pictures and videos a post has at most.
pub const MEDIA_OF_A_POST: Mills = 4;
/// X's "Post: Create".
pub const CREATE: Mills = 15;
/// X's "Post: Create (with URL)".
pub const CREATE_WITH_LINK: Mills = 200;
/// X's "User Interaction: Create", taken to be a like, a repost and a
/// follow.
pub const INTERACT: Mills = 15;
/// X's "Interaction: Delete", taken to be an unfollow.
pub const UNDO: Mills = 10;
/// X's "Bookmark".
pub const BOOKMARK: Mills = 5;

/// How long what was spent counts against the quota: rule 5.
const DAY: i64 = 86_400;

/// An amount, in US dollars: rule 1.
pub fn usd(mills: Mills) -> f64 {
    // Exact: a quota is far below the integers a float holds.
    #[expect(clippy::cast_precision_loss, reason = "amounts are far below 2^52 mills")]
    let dollars = mills as f64 / 1000.0;
    dollars
}

/// What was spent in the 24 hours before `now`: rule 5.
pub async fn spent(instance: &PgPool, now: DateTime<Utc>) -> Result<Mills, String> {
    sqlx::query("select coalesce(sum(mills), 0)::bigint as spent from x_spent where at > $1").bind(now - TimeDelta::seconds(DAY)).fetch_one(instance).await.map_err(failed)?.try_get("spent").map_err(failed)
}

/// What is left of `quota` at `now`. Never less than nothing.
pub async fn left(instance: &PgPool, quota: Mills, now: DateTime<Utc>) -> Result<Mills, String> {
    Ok((quota - spent(instance, now).await?).max(0))
}

/// When the oldest spending that still counts leaves the 24 hours,
/// where anything was spent in them.
pub async fn frees(instance: &PgPool, now: DateTime<Utc>) -> Result<Option<DateTime<Utc>>, String> {
    let oldest: Option<DateTime<Utc>> = sqlx::query("select min(at) as oldest from x_spent where at > $1 and mills > 0").bind(now - TimeDelta::seconds(DAY)).fetch_one(instance).await.map_err(failed)?.try_get("oldest").map_err(failed)?;
    Ok(oldest.map(|oldest| oldest + TimeDelta::seconds(DAY)))
}

/// What the calls that run now hold of the quota: rule 7.
#[derive(Default)]
pub struct Holds {
    /// Held by whoever takes a hold, so that holds are taken one at a
    /// time.
    taking: tokio::sync::Mutex<()>,
    /// What is held, by all of them together.
    held: Mutex<Mills>,
}

impl Holds {
    /// What is held now, by all the calls that run.
    pub fn held(&self) -> Mills {
        *self.held.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Hold `most` of `quota` for `call`, which could cost that:
    /// rules 6 and 7. Refused where what is neither spent nor held
    /// would not cover it.
    pub async fn take(self: &Arc<Holds>, instance: &PgPool, quota: Mills, most: Mills, call: &str, now: DateTime<Utc>) -> Result<Hold, Failure> {
        let _one = self.taking.lock().await;
        // What is held is read before what was spent, and a hold that
        // spends keeps it spent before it lets go of it: so whatever
        // is spent meanwhile is counted here once at least.
        let held = self.held();
        let spent = spent(instance, now).await?;
        let free = (quota - spent - held).max(0);
        if free < most {
            let holding = if held > 0 { format!(" {} more is held for calls that run now, and is free again as they end.", usd(held)) } else { String::new() };
            let frees = match frees(instance, now).await? {
                Some(frees) => format!(" The oldest of what was spent leaves the 24 hours at {}.", frees.to_rfc3339_opts(chrono::SecondsFormat::Secs, true)),
                None => String::new(),
            };
            return Err(Failure::Quota(format!("the quota does not cover this: `{call}` could cost {} US dollars, and {} is left of the {} this agent may spend at X in 24 hours.{holding}{frees}", usd(most), usd(free), usd(quota))));
        }
        *self.held.lock().unwrap_or_else(PoisonError::into_inner) += most;
        Ok(Hold { holds: Arc::clone(self), left: AtomicI64::new(most), spent: AtomicI64::new(0), taken: None })
    }
}

/// Cover `call`, which could cost `most`, at `now`: rule 8. The quota
/// first, and then the App's balance, which X may be asked for. One
/// that either does not cover is refused, and holds nothing.
pub async fn covered(state: &State, ready: &Ready, most: Mills, call: &str, now: DateTime<Utc>) -> Result<Hold, Failure> {
    let instance = state.store.instance(&state.client).await?;
    let mut hold = state.holds.take(instance, state.own()?.quota, most, call, now).await?;
    hold.taken = Some((balance::take(state, ready, most, call, now).await?, most));
    Ok(hold)
}

/// What one call holds of the quota while it runs: rule 7. Let go of,
/// what is left of it is free again.
pub struct Hold {
    holds: Arc<Holds>,
    /// What it still holds.
    left: AtomicI64,
    /// What it has spent.
    spent: AtomicI64,
    /// What it took of the App's balance, and how much, until that is
    /// settled: rule 8.
    taken: Option<(Taken, Mills)>,
}

impl Hold {
    /// What it still holds.
    pub fn left(&self) -> Mills {
        self.left.load(Ordering::SeqCst)
    }

    /// Refuse a part of the call that could cost `most`, where what is
    /// still held would not cover it.
    pub fn covers(&self, most: Mills, call: &str) -> Result<(), Failure> {
        let left = self.left();
        if left >= most {
            return Ok(());
        }
        Err(Failure::Quota(format!("the quota does not cover this: a read of `{call}` could cost {} US dollars, and {} is left of what the call held of the quota when it began", usd(most), usd(left))))
    }

    /// Keep that `call` spent `mills` of what is held, at `now`: it is
    /// kept as spent first, and held no longer then.
    pub async fn spend(&self, instance: &PgPool, call: &str, mills: Mills, now: DateTime<Utc>) -> Result<(), String> {
        spend(instance, call, mills, now).await?;
        self.spent.fetch_add(mills, Ordering::SeqCst);
        self.free(mills);
        Ok(())
    }

    /// The call has ended: the App's balance is left what the call
    /// took of it and did not spend, and what is still held of the
    /// quota is free again. Rule 8.
    pub async fn settled(mut self) {
        if let Some((taken, most)) = self.taken.take()
            && let Err(why) = taken.settle(most - self.spent.load(Ordering::SeqCst)).await
        {
            unsettled(&why);
        }
    }

    /// Hold `mills` less, or nothing where less than that is held.
    fn free(&self, mills: Mills) {
        let mut freed = 0;
        let _ = self.left.try_update(Ordering::SeqCst, Ordering::SeqCst, |left| {
            freed = mills.clamp(0, left);
            Some(left - freed)
        });
        *self.holds.held.lock().unwrap_or_else(PoisonError::into_inner) -= freed;
    }
}

impl Drop for Hold {
    fn drop(&mut self) {
        self.free(Mills::MAX);
        // A call that ended without settling, as one that was
        // cancelled does: it is settled all the same, by a task of
        // its own.
        if let Some((taken, most)) = self.taken.take()
            && let Ok(runtime) = tokio::runtime::Handle::try_current()
        {
            let back = most - self.spent.load(Ordering::SeqCst);
            runtime.spawn(async move {
                if let Err(why) = taken.settle(back).await {
                    unsettled(&why);
                }
            });
        }
    }
}

/// A balance that could not be settled is said where a container's
/// log is read. It is right again when X is next asked for it.
fn unsettled(why: &str) {
    use std::io::Write as _;
    let _ = writeln!(std::io::stderr(), "the X App's balance was not settled after a call: {why}");
}

/// Keep that `call` spent `mills` at `now`, and forget what no longer
/// counts: rule 5. Nothing is kept of a call that cost nothing.
pub async fn spend(instance: &PgPool, call: &str, mills: Mills, now: DateTime<Utc>) -> Result<(), String> {
    if mills > 0 {
        sqlx::query("insert into x_spent (at, call, mills) values ($1, $2, $3)").bind(now).bind(call).bind(mills).execute(instance).await.map_err(failed)?;
        sqlx::query("delete from x_spent where at <= $1").bind(now - TimeDelta::seconds(DAY)).execute(instance).await.map_err(failed)?;
    }
    Ok(())
}

/// The most a read of `posts` posts could cost, with their `media` or
/// without: rule 2.
pub fn of_posts(posts: u64, media: bool) -> Mills {
    let each = if media { POST + MEDIA_OF_A_POST * MEDIA } else { POST };
    Mills::try_from(posts).unwrap_or(Mills::MAX).saturating_mul(each)
}

/// The most a read of `users` users could cost.
pub fn of_users(users: u64) -> Mills {
    Mills::try_from(users).unwrap_or(Mills::MAX).saturating_mul(USER)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{at, block_on, faked};

    #[test]
    fn an_amount_is_said_in_dollars() {
        assert_eq!((usd(5), usd(2500), usd(0), usd(215)), (0.005, 2.5, 0.0, 0.215));
    }

    #[test]
    fn a_read_could_cost_what_it_asks_for_at_its_price() {
        assert_eq!((of_posts(1, false), of_posts(100, false), of_posts(1, true), of_posts(20, true)), (5, 500, 25, 500));
        assert_eq!((of_users(1), of_users(100), of_users(0)), (10, 1000, 0));
        assert_eq!((of_posts(u64::MAX, true), of_users(u64::MAX)), (Mills::MAX, Mills::MAX));
    }

    #[test]
    fn what_is_spent_counts_for_twenty_four_hours() {
        block_on(async {
            let Some((state, _fake)) = faked("spent").await else { return };
            let instance = state.store.instance(&state.client).await.expect("the database");
            assert_eq!((spent(instance, at(0)).await, left(instance, 100, at(0)).await, frees(instance, at(0)).await), (Ok(0), Ok(100), Ok(None)));
            spend(instance, "search_posts", 60, at(0)).await.expect("spent");
            spend(instance, "get_post", 0, at(5)).await.expect("nothing spent");
            spend(instance, "like_post", 15, at(3600)).await.expect("spent");
            assert_eq!((spent(instance, at(3600)).await, left(instance, 100, at(3600)).await, frees(instance, at(3600)).await), (Ok(75), Ok(25), Ok(Some(at(DAY)))));
            // Rule 6.
            let holds = Arc::new(Holds::default());
            drop(holds.take(instance, 100, 25, "get_post", at(3600)).await.expect("covered"));
            let refused = holds.take(instance, 100, 30, "search_posts", at(3600)).await.err().expect("too much").to_string();
            assert!(refused.contains("`search_posts` could cost 0.03 US dollars, and 0.025 is left of the 0.1") && refused.contains("2027-01-16T08:00:00Z") && !refused.contains("is held"), "{refused}");
            // Rule 5: 24 hours on, the first has left, and is forgotten at the next spending.
            assert_eq!((spent(instance, at(DAY)).await, frees(instance, at(DAY)).await), (Ok(15), Ok(Some(at(DAY + 3600)))));
            spend(instance, "like_post", 15, at(DAY)).await.expect("spent");
            let kept: i64 = sqlx::query("select count(*) as kept from x_spent").fetch_one(instance).await.expect("counted").try_get("kept").expect("a number");
            assert_eq!(kept, 2);
            // More was spent than a smaller quota: nothing is left, and not less.
            assert_eq!(left(instance, 10, at(DAY)).await, Ok(0));
        });
    }

    #[test]
    fn what_a_call_holds_is_left_to_no_other() {
        block_on(async {
            let Some((state, _fake)) = faked("held").await else { return };
            let instance = state.store.instance(&state.client).await.expect("the database");
            let holds = Arc::new(Holds::default());
            // Rule 7: of 100, one call holds 60, and another cannot hold 50.
            let first = holds.take(instance, 100, 60, "run_psyop_gather", at(0)).await.expect("held");
            assert_eq!((holds.held(), first.left()), (60, 60));
            let refused = holds.take(instance, 100, 50, "search_posts", at(0)).await.err().expect("held by another").to_string();
            assert!(refused.contains("`search_posts` could cost 0.05 US dollars, and 0.04 is left of the 0.1") && refused.contains("0.06 more is held for calls that run now"), "{refused}");
            let second = holds.take(instance, 100, 40, "search_posts", at(0)).await.expect("held");
            assert!(holds.take(instance, 100, 1, "get_post", at(0)).await.is_err());
            // What a hold spends is spent, and held no longer: nothing is counted twice.
            first.spend(instance, "run_psyop_gather", 45, at(1)).await.expect("spent");
            assert_eq!((spent(instance, at(1)).await, holds.held(), first.left()), (Ok(45), 55, 15));
            assert!(holds.take(instance, 100, 1, "get_post", at(1)).await.is_err());
            // A part of a call is covered by what the call still holds, and by nothing else.
            assert_eq!(first.covers(15, "run_psyop_gather"), Ok(()));
            assert!(first.covers(16, "run_psyop_gather").expect_err("past the hold").to_string().contains("0.015 is left of what the call held"));
            // Let go of, what it did not spend is free again.
            drop(first);
            assert_eq!(holds.held(), 40);
            drop(holds.take(instance, 100, 15, "get_post", at(1)).await.expect("free again"));
            assert!(holds.take(instance, 100, 16, "get_post", at(1)).await.is_err());
            // One that spends past what it holds holds nothing, and not less.
            second.spend(instance, "search_posts", 50, at(2)).await.expect("spent");
            assert_eq!((holds.held(), second.left(), spent(instance, at(2)).await), (0, 0, Ok(95)));
            drop(second);
            assert_eq!(holds.held(), 0);
            // Taken at once, holds are taken one at a time: of 5 left, five calls of 1 hold, and no sixth.
            let taken = futures_util::future::join_all((0..12).map(|_| holds.take(instance, 100, 1, "get_post", at(2)))).await;
            assert_eq!((taken.iter().filter(|taken| taken.is_ok()).count(), holds.held()), (5, 5));
        });
    }
}
