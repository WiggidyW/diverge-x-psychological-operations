//! The X App's credit balance: what every tool of the image spends
//! from.
//!
//! X bills one account for every call made with the App, whichever
//! agent's account made it, and says in no answer what a call cost. It
//! does say what is left: [`CREDITS`]. The tool keeps that in the
//! image's database, where every tool of the image reads it and
//! changes it.
//!
//! The rules:
//!
//! 1. **One row for the App**: its balance, in [`Mills`], and when X
//!    was last asked for it. The balance is what X states as bought
//!    and what it states as given, together: X's own total hides a
//!    debt, which what is bought next pays first.
//! 2. **A call that spends takes the most it could cost from the
//!    balance first, in one statement**, and only where the balance
//!    is no older than [`FRESH`] and covers it. The statement says
//!    which it was.
//! 3. **A balance that is older is read from X, by one tool at a
//!    time.** Whoever needs it takes the image's lock for it, looks
//!    again, since another may have read it meanwhile, and only then
//!    asks X. It writes what X said less what its call takes, and
//!    lets the lock go. Where what X said does not cover the call, it
//!    is written as it is, and the call is refused.
//! 4. **When the call ends, what it took and did not spend is put
//!    back**, in one statement, in place. It is not put back where X
//!    was asked again since: X's figure took the estimate's place
//!    then, and putting back would count it twice.
//! 5. **Nothing reads the balance to change it.** Every change is
//!    arithmetic in the statement that makes it, so changes made at
//!    once are all made. The balance may go below nothing, as X's
//!    may.
//! 6. **A balance X will not state is no balance**: the call is
//!    refused, with X's reason, and X is asked for nothing else.

use chrono::{DateTime, SecondsFormat, TimeDelta, Utc};
use serde_json::Value;
use sqlx::{PgExecutor, PgPool, Row as _};

use crate::arguments::Mills;
use crate::credentials::Ready;
use crate::money::usd;
use crate::state::State;
use crate::store::failed;
use crate::x::client::Failure;

/// How old, in seconds, the balance may be for a call to spend from
/// it without X being asked: rule 2.
pub const FRESH: i64 = 60;

/// Where X states the balance: a path of its API.
pub const CREDITS: &str = "/usage/credits";

/// What every tool of the image locks, to be the one that asks X for
/// the balance: a number of the tool's own choosing. Rule 3.
const LOCK: i64 = 0x5850_5359_4f50_5302;

/// The tool an agent is told to call where the balance is too low.
pub const REQUEST: &str = "request_credits";

/// The balance, as it is kept: rule 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Balance {
    /// What is left.
    pub mills: Mills,
    /// When X was asked.
    pub fetched: DateTime<Utc>,
}

/// The balance X states in what it answered [`CREDITS`]: rule 1.
pub fn stated(body: &Value) -> Option<Mills> {
    let of = |name: &str| body.pointer(&format!("/data/{name}")).and_then(Value::as_f64);
    let dollars = of("prepaid_balance")? + of("free_balance")?;
    if !dollars.is_finite() || dollars.abs() > 1e12 {
        return None;
    }
    #[expect(clippy::cast_possible_truncation, reason = "checked to be within 1e12")]
    Some((dollars * 1000.0).round() as Mills)
}

/// The App's balance, where one is kept.
pub async fn kept(image: &PgPool, app: &str) -> Result<Option<Balance>, String> {
    let row = sqlx::query("select mills, fetched from x_balance where app = $1").bind(app).fetch_optional(image).await.map_err(failed)?;
    row.map(|row| Ok(Balance { mills: row.try_get("mills").map_err(failed)?, fetched: row.try_get("fetched").map_err(failed)? })).transpose()
}

/// What trying to take from the balance came to: rule 2.
enum Tried {
    /// It was taken, from the balance X stated then.
    Took(DateTime<Utc>),
    /// The balance is young enough, and does not cover it.
    Short(Balance),
    /// There is no balance young enough.
    Stale,
}

/// Take `most` from the App's balance at `now`, where it is young
/// enough and covers it: rule 2, the one statement.
async fn tried<'e>(on: impl PgExecutor<'e>, app: &str, most: Mills, now: DateTime<Utc>) -> Result<Tried, String> {
    let young = now - TimeDelta::seconds(FRESH);
    let row = sqlx::query(
        "with had as (select mills, fetched from x_balance where app = $1), \
         took as (update x_balance set mills = mills - $2 where app = $1 and fetched > $3 and mills >= $2 returning fetched) \
         select had.mills, had.fetched, (select fetched from took) as took from had",
    )
    .bind(app)
    .bind(most)
    .bind(young)
    .fetch_optional(on)
    .await
    .map_err(failed)?;
    let Some(row) = row else { return Ok(Tried::Stale) };
    if let Some(took) = row.try_get::<Option<DateTime<Utc>>, _>("took").map_err(failed)? {
        return Ok(Tried::Took(took));
    }
    let had = Balance { mills: row.try_get("mills").map_err(failed)?, fetched: row.try_get("fetched").map_err(failed)? };
    Ok(if had.fetched > young { Tried::Short(had) } else { Tried::Stale })
}

/// What a call took from the balance, to be settled when it ends:
/// rule 4.
pub struct Taken {
    image: PgPool,
    app: String,
    /// When X stated the balance it was taken from.
    fetched: DateTime<Utc>,
}

impl Taken {
    /// Put `back` what the call took and did not spend: rule 4. Less
    /// than nothing is taken, where it spent past what it took.
    pub async fn settle(&self, back: Mills) -> Result<(), String> {
        if back != 0 {
            sqlx::query("update x_balance set mills = mills + $2 where app = $1 and fetched = $3").bind(&self.app).bind(back).bind(self.fetched).execute(&self.image).await.map_err(failed)?;
        }
        Ok(())
    }
}

/// What a call the balance does not cover is told.
fn short(call: &str, most: Mills, has: Balance) -> Failure {
    Failure::Balance(format!(
        "the X App's credit balance does not cover this: `{call}` could cost {} US dollars, and the balance is {}, as X stated it at {}. Every agent of this tool spends from that one balance. Call `{REQUEST}` with a `minimum_usd` of {} at least: it asks a person to add credits at X, and waits for them",
        usd(most),
        usd(has.mills),
        has.fetched.to_rfc3339_opts(SecondsFormat::Secs, true),
        usd(most)
    ))
}

/// What X states the balance is, asked now: rules 1 and 6.
async fn asked(state: &State, ready: &Ready) -> Result<Mills, Failure> {
    let unread = |why: String| format!("the X App's credit balance could not be read, and nothing is spent from a balance that is not known: {why}");
    let body = match state.x.get(&ready.account.access_token, CREDITS).await {
        Ok(body) => body,
        Err(Failure::Refused { status, why }) => return Err(Failure::Refused { status, why: unread(why) }),
        Err(Failure::Broken(why)) => return Err(Failure::Broken(unread(why))),
        Err(other) => return Err(other),
    };
    stated(&body).ok_or_else(|| Failure::Broken(unread("X answered, and did not state a balance".to_string())))
}

/// Write the App's balance as `mills`, stated by X at `now`, and
/// answer when it is kept as stated.
async fn write<'e>(on: impl PgExecutor<'e>, app: &str, mills: Mills, now: DateTime<Utc>) -> Result<DateTime<Utc>, String> {
    sqlx::query("insert into x_balance (app, mills, fetched) values ($1, $2, $3) on conflict (app) do update set mills = excluded.mills, fetched = excluded.fetched returning fetched")
        .bind(app)
        .bind(mills)
        .bind(now)
        .fetch_one(on)
        .await
        .map_err(failed)?
        .try_get("fetched")
        .map_err(failed)
}

/// Take `most` from the App's balance for `call`, at `now`: rules 2
/// and 3. Refused where the balance does not cover it.
pub async fn take(state: &State, ready: &Ready, most: Mills, call: &str, now: DateTime<Utc>) -> Result<Taken, Failure> {
    let image = state.store.image(&state.client).await?;
    let app = ready.app.client_id.as_str();
    let taken = |fetched| Taken { image: image.clone(), app: app.to_string(), fetched };
    // Rule 2.
    match tried(image, app, most, now).await? {
        Tried::Took(fetched) => return Ok(taken(fetched)),
        // What it is by now, which calls at once may have changed.
        Tried::Short(had) => return Err(short(call, most, kept(image, app).await?.unwrap_or(had))),
        Tried::Stale => {}
    }
    // Rule 3: one of this tool's calls at a time, and then one tool of the image.
    let _one = state.balancing.lock().await;
    let mut locked = image.begin().await.map_err(failed)?;
    sqlx::query("select pg_advisory_xact_lock($1)").bind(LOCK).execute(&mut *locked).await.map_err(failed)?;
    match tried(&mut *locked, app, most, now).await? {
        Tried::Took(fetched) => {
            locked.commit().await.map_err(failed)?;
            return Ok(taken(fetched));
        }
        Tried::Short(had) => {
            locked.commit().await.map_err(failed)?;
            return Err(short(call, most, had));
        }
        Tried::Stale => {}
    }
    // Rule 6: a failure here lets the lock go, and writes nothing.
    let mills = asked(state, ready).await?;
    let covers = mills >= most;
    let fetched = write(&mut *locked, app, if covers { mills - most } else { mills }, now).await?;
    locked.commit().await.map_err(failed)?;
    if covers { Ok(taken(fetched)) } else { Err(short(call, most, Balance { mills, fetched })) }
}

/// The App's balance at `now`: as it is kept where that is young
/// enough, and otherwise as X states it now, which is then kept. With
/// `anew`, X is asked however young it is. Rule 3.
#[cfg_attr(not(test), expect(dead_code, reason = "what `request_credits` reads the balance with"))]
pub async fn read(state: &State, ready: &Ready, anew: bool, now: DateTime<Utc>) -> Result<Balance, Failure> {
    let image = state.store.image(&state.client).await?;
    let app = ready.app.client_id.as_str();
    let young = |balance: &Balance| balance.fetched > now - TimeDelta::seconds(FRESH);
    if !anew && let Some(balance) = kept(image, app).await?.filter(young) {
        return Ok(balance);
    }
    let _one = state.balancing.lock().await;
    let mut locked = image.begin().await.map_err(failed)?;
    sqlx::query("select pg_advisory_xact_lock($1)").bind(LOCK).execute(&mut *locked).await.map_err(failed)?;
    if !anew {
        let row = sqlx::query("select mills, fetched from x_balance where app = $1").bind(app).fetch_optional(&mut *locked).await.map_err(failed)?;
        if let Some(row) = row {
            let balance = Balance { mills: row.try_get("mills").map_err(failed)?, fetched: row.try_get("fetched").map_err(failed)? };
            if young(&balance) {
                locked.commit().await.map_err(failed)?;
                return Ok(balance);
            }
        }
    }
    let mills = asked(state, ready).await?;
    let fetched = write(&mut *locked, app, mills, now).await?;
    locked.commit().await.map_err(failed)?;
    Ok(Balance { mills, fetched })
}

/// Take `mills` from the App's balance, whatever it is: what was
/// spent at X with nothing taken first. Rule 5.
pub async fn spent(image: &PgPool, app: &str, mills: Mills) -> Result<(), String> {
    sqlx::query("update x_balance set mills = mills - $2 where app = $1").bind(app).bind(mills).execute(image).await.map_err(failed)?;
    Ok(())
}

#[cfg(test)]
pub mod tests {
    use serde_json::json;

    use super::*;
    use crate::credentials::{self, seed};
    use crate::state::{at, beside, block_on, faked};

    /// What X answers [`CREDITS`], for a test.
    pub fn credits(prepaid: f64, free: f64) -> Value {
        json!({ "data": { "total_balance": (prepaid + free).max(0.0), "prepaid_balance": prepaid, "free_balance": free, "free_grants": [] } })
    }

    /// Set the balance kept, as stated at `fetched`.
    pub async fn set(state: &State, mills: Mills, fetched: DateTime<Utc>) {
        let image = state.store.image(&state.client).await.expect("the database");
        write(image, "app-1", mills, fetched).await.expect("written");
    }

    /// The balance kept.
    pub async fn has(state: &State) -> Balance {
        kept(state.store.image(&state.client).await.expect("the database"), "app-1").await.expect("read").expect("a balance")
    }

    #[test]
    fn the_balance_is_what_x_bought_and_gave_together() {
        assert_eq!((stated(&credits(12.5, 0.25)), stated(&credits(0.0, 0.0)), stated(&credits(-0.031, 0.0)), stated(&credits(-1.0, 0.4))), (Some(12_750), Some(0), Some(-31), Some(-600)));
        // What states no balance is none.
        for no in [json!({}), json!({ "data": { "total_balance": 1.0 } }), json!({ "data": { "prepaid_balance": "1", "free_balance": 0 } }), json!({ "errors": [{ "title": "Forbidden" }] }), json!({ "data": { "prepaid_balance": 1e300, "free_balance": 0 } })] {
            assert_eq!(stated(&no), None, "{no}");
        }
    }

    #[test]
    fn a_young_balance_is_taken_from_in_one_statement_and_never_past_it() {
        block_on(async {
            let Some((state, fake)) = faked("balance_take").await else { return };
            seed(&state, true, Some(at(172_800))).await;
            let ready = credentials::ready(&state, at(0)).await.expect("ready");
            set(&state, 100, at(0)).await;
            // Rule 2: taken, and X is not asked.
            let taken = take(&state, &ready, 60, "search_posts", at(59)).await.expect("taken");
            assert_eq!((has(&state).await, fake.count()), (Balance { mills: 40, fetched: at(0) }, 0));
            // What it does not cover is refused, and says what there is and what to call.
            let refused = take(&state, &ready, 41, "get_users", at(59)).await.err().expect("short").to_string();
            assert_eq!(refused, "the X App's credit balance does not cover this: `get_users` could cost 0.041 US dollars, and the balance is 0.04, as X stated it at 2027-01-15T08:00:00Z. Every agent of this tool spends from that one balance. Call `request_credits` with a `minimum_usd` of 0.041 at least: it asks a person to add credits at X, and waits for them");
            assert_eq!((has(&state).await.mills, fake.count()), (40, 0));
            // Rule 4: what it did not spend is put back.
            taken.settle(45).await.expect("settled");
            assert_eq!(has(&state).await.mills, 85);
            // Rule 5: taken at once, never past it: of 85, eight calls of 10 are covered, and no ninth.
            let all = futures_util::future::join_all((0..12).map(|_| take(&state, &ready, 10, "get_post", at(59)))).await;
            assert_eq!((all.iter().filter(|taken| taken.is_ok()).count(), has(&state).await.mills, fake.count()), (8, 5, 0));
            // Put back at once, all of it is.
            futures_util::future::join_all(all.iter().flatten().map(|taken| taken.settle(10))).await;
            assert_eq!(has(&state).await.mills, 85);
            // A call that spent past what it took takes the rest.
            all[0].as_ref().expect("taken").settle(-90).await.expect("settled");
            assert_eq!(has(&state).await.mills, -5);
        });
    }

    #[test]
    fn an_old_balance_is_read_from_x_once_and_by_one_tool() {
        block_on(async {
            let Some((alice, fake)) = faked("balance_old").await else { return };
            seed(&alice, true, Some(at(172_800))).await;
            let bob = beside(&alice, "balance_old_bob").await;
            seed(&bob, false, Some(at(172_800))).await;
            let (hers, his) = (credentials::ready(&alice, at(0)).await.expect("ready"), credentials::ready(&bob, at(0)).await.expect("ready"));
            // Rule 3: there is none yet. Twelve calls at once, of two tools: X is asked once.
            let image = alice.store.image(&alice.client).await.expect("the database");
            sqlx::query("delete from x_balance").execute(image).await.expect("none");
            fake.answer(200, credits(1.0, 0.5));
            let all = futures_util::future::join_all((0..12).map(|turn| if turn % 2 == 0 { take(&alice, &hers, 100, "get_post", at(0)) } else { take(&bob, &his, 100, "get_post", at(0)) })).await;
            assert_eq!((all.iter().filter(|taken| taken.is_ok()).count(), has(&alice).await, fake.calls()), (12, Balance { mills: 300, fetched: at(0) }, vec![format!("GET {CREDITS}")]));
            assert_eq!(fake.asked.lock().expect("the fake")[0].authorization, "Bearer access-1");
            // At 60 seconds it is old. What X states then does not cover the call: it is kept as stated, and the call refused.
            fake.answer(200, credits(-0.05, 0.25));
            let refused = take(&bob, &his, 201, "search_posts", at(60)).await.err().expect("short").to_string();
            assert!(refused.contains("`search_posts` could cost 0.201 US dollars, and the balance is 0.2, as X stated it at 2027-01-15T08:01:00Z"), "{refused}");
            assert_eq!((has(&alice).await, fake.count()), (Balance { mills: 200, fetched: at(60) }, 2));
            // It is young again, for both tools: nothing more is asked of X.
            let covered = take(&alice, &hers, 200, "search_posts", at(119)).await.expect("taken");
            assert_eq!((has(&alice).await.mills, fake.count()), (0, 2));
            // Rule 4: X is asked again meanwhile, and what was taken before is not put back onto what X states now.
            fake.answer(200, credits(0.15, 0.0));
            let later = take(&bob, &his, 50, "get_post", at(120)).await.expect("taken");
            assert_eq!(has(&alice).await, Balance { mills: 100, fetched: at(120) });
            covered.settle(200).await.expect("settled");
            assert_eq!(has(&alice).await.mills, 100);
            later.settle(50).await.expect("settled");
            assert_eq!(has(&alice).await.mills, 150);
        });
    }

    #[test]
    fn a_balance_x_will_not_state_refuses_the_call_and_writes_nothing() {
        block_on(async {
            let Some((state, fake)) = faked("balance_unread").await else { return };
            seed(&state, true, Some(at(172_800))).await;
            let ready = credentials::ready(&state, at(0)).await.expect("ready");
            set(&state, 500, at(0)).await;
            // Rule 6.
            fake.answer(403, json!({ "title": "Forbidden", "detail": "This token may not read usage." }));
            let refused = take(&state, &ready, 10, "get_post", at(60)).await.err().expect("unread").to_string();
            assert_eq!(refused, "X refused, with status 403: the X App's credit balance could not be read, and nothing is spent from a balance that is not known: Forbidden: This token may not read usage.");
            fake.answer(200, json!({ "data": {} }));
            assert!(take(&state, &ready, 10, "get_post", at(60)).await.err().expect("unstated").to_string().contains("X answered, and did not state a balance"));
            fake.wait(1_800_000_600);
            assert!(take(&state, &ready, 10, "get_post", at(60)).await.err().expect("wait").to_string().contains("X says to wait"));
            assert_eq!((has(&state).await, fake.count()), (Balance { mills: 500, fetched: at(0) }, 3));
            // The lock was let go each time: the next that asks is answered.
            fake.answer(200, credits(0.3, 0.0));
            take(&state, &ready, 10, "get_post", at(60)).await.expect("taken");
            assert_eq!(has(&state).await, Balance { mills: 290, fetched: at(60) });
        });
    }

    #[test]
    fn the_balance_is_read_as_kept_while_young_and_anew_when_asked() {
        block_on(async {
            let Some((state, fake)) = faked("balance_read").await else { return };
            seed(&state, true, Some(at(172_800))).await;
            let ready = credentials::ready(&state, at(0)).await.expect("ready");
            set(&state, 500, at(0)).await;
            assert_eq!((read(&state, &ready, false, at(59)).await, fake.count()), (Ok(Balance { mills: 500, fetched: at(0) }), 0));
            // Old, it is asked for; and young, it is asked for where that is said.
            fake.answer(200, credits(2.0, 0.0));
            assert_eq!(read(&state, &ready, false, at(60)).await, Ok(Balance { mills: 2000, fetched: at(60) }));
            fake.answer(200, credits(7.0, 0.0));
            assert_eq!(read(&state, &ready, true, at(61)).await, Ok(Balance { mills: 7000, fetched: at(61) }));
            assert_eq!((has(&state).await, fake.count()), (Balance { mills: 7000, fetched: at(61) }, 2));
            // What was spent with nothing taken first is taken in place.
            spent(state.store.image(&state.client).await.expect("the database"), "app-1", 10).await.expect("spent");
            assert_eq!(has(&state).await.mills, 6990);
        });
    }
}
