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
//! 2. **A read is charged for each post and each user X gave back.**
//!    A post's author comes beside it and is counted as a user: X's
//!    page does not say whether it charges for one, and counting it
//!    means the tool never spends more than it says.
//! 3. **X charges an App for one post or user once in a UTC day.** So
//!    the image's database keeps which it charged an App for on the
//!    current day, and one that is there costs nothing again, to any
//!    tool of the image.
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

use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use chrono::{DateTime, TimeDelta, Utc};
use sqlx::{PgPool, Row as _};

use crate::arguments::Mills;
use crate::store::failed;
use crate::x::client::Failure;

/// X's "Posts: Read", for each post a read gives back.
pub const POST: Mills = 5;
/// X's "User: Read" and "Following/Followers: Read", for each user.
pub const USER: Mills = 10;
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
        Ok(Hold { holds: Arc::clone(self), left: AtomicI64::new(most) })
    }
}

/// What one call holds of the quota while it runs: rule 7. Let go of,
/// what is left of it is free again.
pub struct Hold {
    holds: Arc<Holds>,
    /// What it still holds.
    left: AtomicI64,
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
        self.free(mills);
        Ok(())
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
    }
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

/// What X charges `app` for giving back `posts` and `users` at `now`,
/// which are then kept as charged for the day: rules 2 and 3.
pub async fn charge(image: &PgPool, app: &str, posts: &[String], users: &[String], now: DateTime<Utc>) -> Result<Mills, String> {
    let (mut kinds, mut ids) = (Vec::with_capacity(posts.len() + users.len()), Vec::with_capacity(posts.len() + users.len()));
    for (kind, of) in [("post", posts), ("user", users)] {
        for id in of {
            kinds.push(kind.to_string());
            ids.push(id.clone());
        }
    }
    if ids.is_empty() {
        return Ok(0);
    }
    let rows = sqlx::query("insert into x_charged (app, day, kind, id) select distinct $1, $2, kind, id from unnest($3::text[], $4::text[]) as given (kind, id) on conflict do nothing returning kind").bind(app).bind(now.date_naive()).bind(&kinds).bind(&ids).fetch_all(image).await.map_err(failed)?;
    let mut mills = 0;
    for row in rows {
        mills += if row.try_get::<String, _>("kind").map_err(failed)? == "post" { POST } else { USER };
    }
    Ok(mills)
}

/// Forget what X charged for on any day before `now`'s: rule 3.
pub async fn forget(image: &PgPool, now: DateTime<Utc>) -> Result<(), String> {
    sqlx::query("delete from x_charged where day < $1").bind(now.date_naive()).execute(image).await.map_err(failed)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{at, block_on, faked};

    fn ids(of: &[&str]) -> Vec<String> {
        of.iter().map(ToString::to_string).collect()
    }

    #[test]
    fn an_amount_is_said_in_dollars() {
        assert_eq!((usd(5), usd(2500), usd(0), usd(215)), (0.005, 2.5, 0.0, 0.215));
    }

    #[test]
    fn x_charges_for_a_post_or_a_user_once_in_a_utc_day() {
        block_on(async {
            let Some((state, _fake)) = faked("charge").await else { return };
            let image = state.store.image(&state.client).await.expect("the database");
            // `at(0)` is 08:00 UTC, so `at(57_599)` is the day's last second.
            assert_eq!(charge(image, "app-1", &ids(&["1", "2", "2"]), &ids(&["7"]), at(0)).await, Ok(POST + POST + USER));
            // Rule 3: again that day, nothing, and only the new one is charged.
            assert_eq!(charge(image, "app-1", &ids(&["1", "3"]), &ids(&["7"]), at(57_599)).await, Ok(POST));
            // A post and a user of one id are two things, and another App's bill is its own.
            assert_eq!(charge(image, "app-1", &[], &ids(&["1"]), at(0)).await, Ok(USER));
            assert_eq!(charge(image, "app-2", &ids(&["1"]), &[], at(0)).await, Ok(POST));
            // The next UTC day, again.
            assert_eq!(charge(image, "app-1", &ids(&["1"]), &ids(&["7"]), at(57_600)).await, Ok(POST + USER));
            assert_eq!(charge(image, "app-1", &[], &[], at(0)).await, Ok(0));
            // What was charged on an earlier day is forgotten.
            forget(image, at(57_600)).await.expect("forgotten");
            let kept: i64 = sqlx::query("select count(*) as kept from x_charged").fetch_one(image).await.expect("counted").try_get("kept").expect("a number");
            assert_eq!(kept, 2);
        });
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
