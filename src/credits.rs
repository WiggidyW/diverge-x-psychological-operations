//! Credits, asked of a person: `request_credits`.
//!
//! The X App's balance is bought at X's developer console, by the
//! account that registered the App. No program buys it. So an agent
//! whose call the balance did not cover asks for it here, and waits.
//!
//! The rules:
//!
//! 1. **Nobody is asked where the balance is enough.** It is read as
//!    every call reads it: as kept where that is young, and otherwise
//!    from X.
//! 2. **Otherwise the tool goes into the mode [`Mode::Credits`]**,
//!    which only an idle tool goes into, or one whose write queue is
//!    being delivered, which it cuts off. Its frontend then shows X's
//!    console, signed in as it was last left: see
//!    [`profile`](crate::profile). The mode offers nothing of the X
//!    App: that is registered once, and not here.
//! 3. **One tool of the image shows the console at a time**, by the
//!    image's lock: the console's sign-in is one, and two that showed
//!    it would each keep their own over the other's. A tool that does
//!    not get the lock asks nobody and shows nothing. It watches the
//!    balance, which whoever holds the lock is having raised, and
//!    tries the lock again.
//! 4. **A request stands while the tool is in the mode**: how much to
//!    add, and the link. It is made again when what is short changes.
//! 5. **The balance is asked of X every [`Pace::poll`]**, and at once
//!    when the request is answered or a person clicks Check, however
//!    young what is kept is.
//! 6. **A reply ends the wait**, and the balance is asked for at once.
//!    Enough, the call answers so, and gives the agent the reply as it
//!    was written; still short, the call is an error that says the
//!    balance and holds what the reply says.
//! 7. **The wait ends when the balance is enough, or its time runs
//!    out**, which is an error that says what the balance is.
//! 8. **However it ends, the request is withdrawn and the tool leaves
//!    the mode**, and the lock is let go only once the console's
//!    browser has ended and its sign-in is kept, so that the next tool
//!    to show the console has it.
//! 9. **One call of this tool asks at a time.** Another waits for it,
//!    within its own time.
//! 10. **Where the authorizer refuses the request, the wait ends at
//!     once**, with what it said: nobody is asked again until the tool
//!     next starts.
//!
//! [`Pace::poll`]: crate::gate::Pace::poll

use std::sync::atomic::Ordering;
use std::time::Duration;

use chrono::Utc;
use rmcp::model::ContentBlock;
use serde_json::{Value, json};
use tokio::time::Instant;

use crate::arguments::Mills;
use crate::asks;
use crate::balance::{self, Balance};
use crate::credentials;
use crate::gate::{Asking, Lock, Mode};
use crate::money::usd;
use crate::read::said;
use crate::state::State;
use crate::x::client::Failure;

/// Why people are asked, for whoever authorizes it.
const WHY: &str = "To ask people to add credits to the X App, whose balance is short.";

/// How long, in seconds, a call waits for a person where it does not
/// say.
pub const WAIT: u64 = 1800;

/// How long, in seconds, a call waits for a person at most.
pub const LONGEST: u64 = 7200;

/// The least balance that may be asked for, and the most, in US
/// dollars.
const MINIMUM: (f64, f64) = (0.001, 1_000_000_000.0);

/// How long the lock is kept for the console's browser to end and its
/// sign-in to be kept: rule 8.
const CLOSING: Duration = Duration::from_secs(60);

/// What a person is asked for, as the panel shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Wanted {
    /// The balance, as X last stated it.
    pub balance: Mills,
    /// The balance wanted.
    pub minimum: Mills,
}

/// What `request_credits` answers.
#[derive(Debug, Clone, PartialEq)]
pub enum Answered {
    /// What the balance is.
    Value(Value),
    /// What the balance is, and then a person's reply: rule 6.
    Content(Vec<ContentBlock>),
}

/// How long a call waits, where it asks `seconds`.
pub fn wait(seconds: Option<u64>) -> Result<Duration, String> {
    match seconds.unwrap_or(WAIT) {
        0 => Err("`timeout_seconds` is how long to wait for a person, and is at least 1".to_string()),
        seconds if seconds > LONGEST => Err(format!("`timeout_seconds` is {LONGEST} at most, two hours, and {seconds} was asked for")),
        seconds => Ok(Duration::from_secs(seconds)),
    }
}

/// The balance wanted, in [`Mills`], where `usd` is one that may be
/// asked for.
pub fn minimum(usd: f64) -> Result<Mills, String> {
    if !usd.is_finite() || usd < MINIMUM.0 || usd > MINIMUM.1 {
        return Err(format!("`minimum_usd` is the balance wanted, in US dollars, from 0.001, and {usd} was given"));
    }
    #[expect(clippy::cast_possible_truncation, reason = "checked to be within 1e12")]
    Ok((usd * 1000.0).round() as Mills)
}

/// What the request says: rule 4.
pub fn text(agent: Option<&str>, has: Mills, minimum: Mills, frontend: Option<&str>) -> String {
    let agent = agent.map_or_else(|| "An agent".to_string(), |name| format!("The agent `{name}`"));
    let place = match frontend {
        Some(frontend) => format!("[open the tool's frontend]({frontend})"),
        None => "open the tool's frontend".to_string(),
    };
    format!(
        "{agent} needs {} US dollars of credits added to the X App, which every agent's X tool on this civilization spends from: its balance is {}, and {} is wanted. {place}, and buy them in X's developer console, which is shown there. A reply ends the wait, and is given to the agent.",
        usd(minimum - has),
        usd(has),
        usd(minimum)
    )
}


/// What is said of the balance: whether it is enough, what it is, what
/// was wanted, and when X stated it; and `more`.
fn stated(has: Balance, minimum: Mills, more: Value) -> Value {
    let mut of = json!({ "met": has.mills >= minimum, "balance": usd(has.mills), "minimum": usd(minimum), "fetched": said(has.fetched) });
    if let (Some(of), Value::Object(more)) = (of.as_object_mut(), more) {
        of.extend(more);
    }
    of
}

/// The App's balance now: as kept where that is young, unless `anew`,
/// and otherwise as X states it.
async fn read(state: &State, anew: bool) -> Result<Balance, Failure> {
    let now = Utc::now();
    let ready = credentials::ready(state, now).await?;
    balance::read(state, &ready, anew, now).await
}

/// What takes the tool out of the mode, however the wait ends: rule 8.
struct Leaving<'a>(&'a State);

impl Drop for Leaving<'_> {
    fn drop(&mut self) {
        self.0.credits.send_replace(None);
        self.0.mode.send_if_modified(|mode| {
            let crediting = *mode == Mode::Credits;
            if crediting {
                *mode = Mode::Idle;
            }
            crediting
        });
        // The delivery of the write queue may go on.
        self.0.queued.notify_one();
    }
}

/// The console, shown by this tool: rules 2 to 4. Let go of in this
/// order, where the call is let go of before it ends.
struct Console<'a> {
    /// The image's lock.
    lock: Lock,
    /// The request.
    asking: Asking,
    /// What the request that stands says is short.
    short: Mills,
    leaving: Leaving<'a>,
}

/// What the frontend's panel shows of what is asked for, where
/// something is.
pub fn shown(state: &State) -> Option<Value> {
    let wanted = (*state.credits.borrow())?;
    Some(json!({ "balance": usd(wanted.balance), "minimum": usd(wanted.minimum), "add": usd((wanted.minimum - wanted.balance).max(0)) }))
}

/// A person clicked Check: rule 5.
pub fn checked(state: &State) {
    state.check.store(true, Ordering::SeqCst);
    state.credited.notify_one();
}

/// `request_credits`: rules 1 to 9. Wait, `timeout` at most, for the
/// App's balance to be `minimum`.
pub async fn request(state: &State, minimum: Mills, timeout: Duration) -> Result<Answered, Failure> {
    let until = Instant::now() + timeout;
    // Rule 1.
    let mut has = read(state, false).await?;
    if has.mills >= minimum {
        return Ok(Answered::Value(stated(has, minimum, json!({ "already": true }))));
    }
    // Rule 2. In the mode already, another call of this tool asks: rule 9.
    if !matches!(*state.mode.borrow(), Mode::Idle | Mode::Deliver | Mode::Credits) {
        return Err(Failure::Broken(format!("the X App's balance is {}, and {} is wanted, but this tool is not idle, so nobody can be shown X's console to add credits there: `get_status` says what it waits for", usd(has.mills), usd(minimum))));
    }
    let own = state.own()?;
    let refused = |has: Balance, why: &str| Failure::Broken(format!("nobody is asked for credits: {why}. The X App's balance is {}, as X stated it at {}, and {} was wanted", usd(has.mills), said(has.fetched), usd(minimum)));
    let ran_out = |has: Balance| Failure::Broken(format!("nobody added enough credits in {} seconds: the X App's balance is {}, as X stated it at {}, and {} was wanted. `{}` asks again", timeout.as_secs(), usd(has.mills), said(has.fetched), usd(minimum), balance::REQUEST));
    // Rule 9.
    let Ok(_one) = tokio::time::timeout_at(until, state.crediting.lock()).await else { return Err(ran_out(has)) };
    let mut console: Option<Console<'_>> = None;
    let mut next = Instant::now();
    let outcome = loop {
        // Rule 5. A balance X would not state this once is asked for again at the next.
        if Instant::now() >= next {
            if let Ok(now) = read(state, false).await {
                has = now;
            }
            next = Instant::now() + state.pace.poll;
        }
        // Rule 7.
        if has.mills >= minimum {
            break Ok(None);
        }
        if Instant::now() >= until {
            break Err(ran_out(has));
        }
        // Rule 10.
        if let Some(why) = state.asks.refused() {
            break Err(refused(has, why));
        }
        let Some(shown) = console.as_mut() else {
            // Rules 2 and 3.
            if matches!(*state.mode.borrow(), Mode::Idle | Mode::Deliver)
                && let Some(lock) = Lock::tried(&state.store.image_url(&state.client)).await?
            {
                state.credits.send_replace(Some(Wanted { balance: has.mills, minimum }));
                // Taken from the delivery of the write queue, where that was on: it is told, and withdraws what it asks.
                state.mode.send_replace(Mode::Credits);
                state.queued.notify_one();
                console = Some(Console { lock, asking: Asking::begun(true, WHY), short: minimum - has.mills, leaving: Leaving(state) });
                continue;
            }
            tokio::time::sleep_until((Instant::now() + state.pace.every).min(until)).await;
            continue;
        };
        if *state.mode.borrow() != Mode::Credits {
            break Err(Failure::Broken(format!("the tool left credits mode before the X App's balance was enough: it is {}, and {} was wanted. `get_status` says what the tool waits for now", usd(has.mills), usd(minimum))));
        }
        if !shown.lock.held().await {
            break Err(Failure::Broken("the image's lock was lost while this tool asked for credits: nobody is asked any more, and `request_credits` asks again".to_string()));
        }
        state.credits.send_replace(Some(Wanted { balance: has.mills, minimum }));
        // Rule 4: what the request says is what is short now.
        if shown.short != minimum - has.mills {
            std::mem::replace(&mut shown.asking, Asking::begun(true, WHY)).ended().await;
            shown.short = minimum - has.mills;
        }
        let reply = shown.asking.pass(state, &text(own.agent.name.as_deref(), has.mills, minimum, asks::frontend(own).as_deref()), &state.credited).await;
        // Rule 5.
        if (reply.is_some() || state.check.swap(false, Ordering::SeqCst))
            && let Ok(now) = read(state, true).await
        {
            has = now;
            next = Instant::now() + state.pace.poll;
        }
        // Rule 6.
        if let Some(reply) = reply {
            break Ok(Some(reply));
        }
    };
    // Rule 8.
    if let Some(Console { lock, asking, leaving, .. }) = console {
        asking.ended().await;
        drop(leaving);
        let mut browser = state.desktop.console.subscribe();
        let _ = tokio::time::timeout(CLOSING, browser.wait_for(|shows| !*shows)).await;
        lock.released().await;
    }
    state.check.store(false, Ordering::SeqCst);
    Ok(match outcome? {
        None => Answered::Value(stated(has, minimum, json!({}))),
        // Rule 6.
        Some(reply) if has.mills < minimum => {
            return Err(Failure::Broken(format!("a person answered the request for credits, and the X App's balance is still short: it is {}, as X stated it at {}, and {} was wanted. {}", usd(has.mills), said(has.fetched), usd(minimum), asks::replied(&reply))));
        }
        Some(reply) => {
            let mut content = vec![ContentBlock::text(stated(has, minimum, json!({ "replied": true })).to_string())];
            content.extend(reply);
            Answered::Content(content)
        }
    })
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::asks::Ended;
    use crate::balance::tests::{credits, has, set};
    use crate::credentials::seed;
    use crate::state::{Shared, at, beside, block_on, faked};

    const HOUR: Duration = Duration::from_secs(3600);

    /// A tool with X set up, idle, whose App has `mills` at X, stated now.
    async fn idle(what: &str, mills: Mills) -> Option<(Shared, Arc<crate::x::client::fake::Fake>)> {
        let (state, fake) = faked(what).await?;
        seed(&state, true, Some(at(1_000_000_000))).await;
        set(&state, mills, Utc::now()).await;
        state.mode.send_replace(Mode::Idle);
        Some((state, fake))
    }

    /// Wait until `met`, or fail saying `what` did not come.
    async fn until(met: impl Fn() -> bool, what: &str) {
        for _ in 0..500 {
            if met() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("{what} did not come");
    }

    /// `request_credits`, begun, for `minimum`.
    fn requesting(state: &Shared, minimum: Mills, timeout: Duration) -> tokio::task::JoinHandle<Result<Answered, Failure>> {
        let state = Arc::clone(state);
        tokio::spawn(async move { request(&state, minimum, timeout).await })
    }

    fn mode(state: &State) -> Mode {
        *state.mode.borrow()
    }

    /// Whether the image's lock is free: taken, and let go again.
    async fn free(state: &State) -> bool {
        match Lock::tried(&state.store.image_url(&state.client)).await.expect("the database") {
            Some(lock) => {
                lock.released().await;
                true
            }
            None => false,
        }
    }

    #[test]
    fn what_is_asked_for_is_checked_and_said() {
        // Half an hour where it does not say, and two hours at most.
        assert_eq!((wait(None), wait(Some(1)), wait(Some(3600)), wait(Some(7200))), (Ok(Duration::from_secs(1800)), Ok(Duration::from_secs(1)), Ok(HOUR), Ok(Duration::from_secs(7200))));
        assert!(wait(Some(0)).expect_err("nothing").contains("at least 1") && wait(Some(7201)).expect_err("too long").contains("7200 at most, two hours"));
        assert_eq!((minimum(0.001), minimum(2.5), minimum(12.3456)), (Ok(1), Ok(2500), Ok(12_346)));
        for no in [0.0, -1.0, 0.0004, f64::NAN, f64::INFINITY, 2e9] {
            assert!(minimum(no).expect_err("no amount").contains("from 0.001"), "{no}");
        }
        assert_eq!(
            text(Some("alice"), 100, 500, Some("diverge://tools/77aa/9f2c/0/frontend")),
            "The agent `alice` needs 0.4 US dollars of credits added to the X App, which every agent's X tool on this civilization spends from: its balance is 0.1, and 0.5 is wanted. [open the tool's frontend](diverge://tools/77aa/9f2c/0/frontend), and buy them in X's developer console, which is shown there. A reply ends the wait, and is given to the agent."
        );
        // Rule 6: what an error says of a reply.
        assert_eq!(asks::replied(&[]), "Their reply says nothing.");
        assert_eq!(asks::replied(&[ContentBlock::text(" "), ContentBlock::text(" \n\t")]), "Their reply says nothing.");
        assert_eq!(asks::replied(&[ContentBlock::text("done"), ContentBlock::image("AAAA".to_string(), "image/png".to_string())]), "Their reply: done\n[content that is not text]");
    }

    #[test]
    fn a_balance_that_is_enough_asks_nobody() {
        block_on(async {
            let Some((state, fake)) = idle("credits_met", 500).await else { return };
            let asks = state.asks_fake();
            // Rule 1.
            let Ok(Answered::Value(answered)) = request(&state, 500, HOUR).await else { panic!("a value") };
            assert_eq!((answered["met"].clone(), answered["already"].clone(), answered["balance"].clone(), answered["minimum"].clone()), (json!(true), json!(true), json!(0.5), json!(0.5)));
            assert_eq!((fake.count(), asks.texts().len(), mode(&state)), (0, 0, Mode::Idle));
            // One that is old is asked of X first, and is enough.
            set(&state, 100, Utc::now() - chrono::TimeDelta::seconds(61)).await;
            fake.answer(200, credits(0.75, 0.0));
            let Ok(Answered::Value(answered)) = request(&state, 600, HOUR).await else { panic!("a value") };
            assert_eq!((answered["met"].clone(), answered["balance"].clone(), fake.calls(), asks.texts().len()), (json!(true), json!(0.75), vec![format!("GET {}", balance::CREDITS)], 0));
            // Short, and the tool is not idle: nobody can be shown the console.
            state.mode.send_replace(Mode::Scroll);
            let refused = request(&state, 5000, HOUR).await.expect_err("not idle").to_string();
            assert!(refused.contains("the X App's balance is 0.75, and 5 is wanted, but this tool is not idle"), "{refused}");
            assert_eq!((asks.texts().len(), mode(&state)), (0, Mode::Scroll));
            // X not set up.
            let Some((unset, _x)) = faked("credits_unset").await else { return };
            assert!(request(&unset, 500, HOUR).await.expect_err("not set up").to_string().contains("X is not set up"));
        });
    }

    #[test]
    fn people_are_asked_and_the_balance_is_looked_at_when_they_say() {
        block_on(async {
            let Some((state, fake)) = idle("credits_asked", 100).await else { return };
            let asks = state.asks_fake();
            let waiting = requesting(&state, 500, HOUR);
            // Rules 2 and 4: in the mode, with the image's lock, and a request that says what is short.
            until(|| mode(&state) == Mode::Credits && asks.texts().len() == 1, "the request").await;
            assert!(asks.texts()[0].starts_with("The agent `alice` needs 0.4 US dollars of credits added to the X App") && asks.texts()[0].contains("its balance is 0.1, and 0.5 is wanted. [open the tool's frontend](diverge://tools/77aa/9f2c/0/frontend)"), "{}", asks.texts()[0]);
            assert_eq!((shown(&state), free(&state).await, fake.count()), (Some(json!({ "balance": 0.1, "minimum": 0.5, "add": 0.4 })), false, 0));
            // Rule 5: Check asks X at once, however young what is kept is. It is still short, by less.
            fake.answer(200, credits(0.3, 0.0));
            checked(&state);
            until(|| asks.texts().len() == 2, "the request, made again").await;
            // Rule 4: the request that said 0.4 is withdrawn, and one says 0.2.
            assert!(asks.withdrawn(0) && asks.texts()[1].contains("needs 0.2 US dollars") && asks.texts()[1].contains("its balance is 0.3"), "{}", asks.texts()[1]);
            assert_eq!((shown(&state), fake.count(), waiting.is_finished()), (Some(json!({ "balance": 0.3, "minimum": 0.5, "add": 0.2 })), 1, false));
            // Rule 5: Check again, and it is enough.
            fake.answer(200, credits(0.45, 0.05));
            checked(&state);
            let Ok(Answered::Value(answered)) = waiting.await.expect("the call") else { panic!("a value") };
            assert_eq!((answered["met"].clone(), answered.get("already"), answered["balance"].clone(), answered["minimum"].clone()), (json!(true), None, json!(0.5), json!(0.5)));
            // Rule 8: the mode is left, the request withdrawn, the lock let go, and what X said is kept.
            assert_eq!((mode(&state), shown(&state), free(&state).await, has(&state).await.mills, fake.count()), (Mode::Idle, None, true, 500, 2));
        });
    }

    #[test]
    fn a_reply_ends_the_wait_and_is_checked_against_the_balance() {
        block_on(async {
            let Some((state, fake)) = idle("credits_reply", 100).await else { return };
            let asks = state.asks_fake();
            let waiting = requesting(&state, 500, HOUR);
            until(|| asks.texts().len() == 1, "the request").await;
            assert!(asks.respondable(0));
            // Rule 6: a reply, and the balance X states then is short: an error that holds what they said.
            fake.answer(200, credits(0.15, 0.0));
            asks.end(0, Ended::Answered(vec![ContentBlock::text("No more this month."), ContentBlock::text("Ask Dana.")]));
            let failed = waiting.await.expect("the call").expect_err("short").to_string();
            assert!(failed.contains("the X App's balance is still short: it is 0.15") && failed.ends_with("and 0.5 was wanted. Their reply: No more this month.\nAsk Dana."), "{failed}");
            assert_eq!((mode(&state), free(&state).await, fake.count()), (Mode::Idle, true, 1));
            // A reply as the balance becomes enough: the call answers so, with the reply.
            let waiting = requesting(&state, 500, HOUR);
            until(|| asks.texts().len() == 2, "the request").await;
            fake.answer(200, credits(2.0, 0.0));
            asks.end(1, Ended::Answered(vec![ContentBlock::text("Added two dollars.")]));
            let Ok(Answered::Content(content)) = waiting.await.expect("the call") else { panic!("content") };
            let of: Value = serde_json::from_str(&content[0].as_text().expect("text").text).expect("JSON");
            assert_eq!((of["met"].clone(), of["replied"].clone(), content[1].as_text().expect("text").text.as_str()), (json!(true), json!(true), "Added two dollars."));
        });
    }

    #[test]
    fn the_wait_ends_when_its_time_runs_out_or_the_tool_leaves_the_mode() {
        block_on(async {
            let Some((state, fake)) = idle("credits_ends", 100).await else { return };
            let asks = state.asks_fake();
            // Rule 7.
            let ran_out = request(&state, 500, Duration::from_millis(300)).await.expect_err("ran out").to_string();
            assert!(ran_out.starts_with("nobody added enough credits in 0 seconds: the X App's balance is 0.1, as X stated it at ") && ran_out.ends_with("and 0.5 was wanted. `request_credits` asks again"), "{ran_out}");
            assert_eq!((asks.texts().len(), asks.withdrawn(0), mode(&state), free(&state).await, fake.count()), (1, true, Mode::Idle, true, 0));
            // The account's sign-in lapses meanwhile: the gate takes the mode, and it is left as the gate put it.
            let waiting = requesting(&state, 500, HOUR);
            until(|| mode(&state) == Mode::Credits && asks.texts().len() == 2, "the request").await;
            state.mode.send_replace(Mode::Account);
            let left = waiting.await.expect("the call").expect_err("left").to_string();
            assert!(left.contains("the tool left credits mode before the X App's balance was enough: it is 0.1, and 0.5 was wanted"), "{left}");
            assert_eq!((asks.withdrawn(1), mode(&state), free(&state).await), (true, Mode::Account, true));
            // Rule 5: with nobody saying anything, X is asked as the balance kept grows old.
            state.mode.send_replace(Mode::Idle);
            let waiting = requesting(&state, 500, HOUR);
            until(|| asks.texts().len() == 3, "the request").await;
            assert_eq!(fake.count(), 0);
            fake.answer(200, credits(0.9, 0.0));
            set(&state, 100, Utc::now() - chrono::TimeDelta::seconds(61)).await;
            let Ok(Answered::Value(answered)) = waiting.await.expect("the call") else { panic!("a value") };
            assert_eq!((answered["met"].clone(), answered["balance"].clone(), fake.count(), mode(&state)), (json!(true), json!(0.9), 1, Mode::Idle));
        });
    }

    #[test]
    fn one_tool_of_the_image_shows_the_console_and_another_waits_for_the_balance() {
        block_on(async {
            let Some((alice, fake)) = idle("credits_two", 100).await else { return };
            let bob = beside(&alice, "credits_two_bob").await;
            seed(&bob, false, Some(at(1_000_000_000))).await;
            bob.mode.send_replace(Mode::Idle);
            let (hers, his) = (alice.asks_fake(), bob.asks_fake());
            let first = requesting(&alice, 500, HOUR);
            until(|| mode(&alice) == Mode::Credits && hers.texts().len() == 1, "the first's request").await;
            // Rule 3: the second does not get the lock. It asks nobody, and is in no mode.
            let second = requesting(&bob, 300, HOUR);
            tokio::time::sleep(Duration::from_millis(200)).await;
            assert_eq!((mode(&bob), his.texts().len(), shown(&bob), second.is_finished()), (Mode::Idle, 0, None, false));
            // Credits are added, enough for the second and not for the first: the second answers, having asked nobody.
            fake.answer(200, credits(0.35, 0.0));
            checked(&alice);
            let Ok(Answered::Value(answered)) = second.await.expect("the call") else { panic!("a value") };
            assert_eq!((answered["met"].clone(), answered["balance"].clone(), his.texts().len(), first.is_finished()), (json!(true), json!(0.35), 0, false));
            // The first ends, and lets the lock go: one that asks then gets it.
            fake.answer(200, credits(0.35, 0.0));
            hers.end(1, Ended::Answered(vec![ContentBlock::text("That is all there is.")]));
            assert!(first.await.expect("the call").is_err());
            let third = requesting(&bob, 400, HOUR);
            until(|| mode(&bob) == Mode::Credits && his.texts().len() == 1, "the second tool's request").await;
            assert!(his.texts()[0].contains("needs 0.05 US dollars"), "{}", his.texts()[0]);
            // Rule 9: another call of the same tool waits for it, within its own time, and asks nobody.
            let ran_out = request(&bob, 5000, Duration::from_millis(200)).await.expect_err("in line").to_string();
            assert!(ran_out.contains("nobody added enough credits in 0 seconds") && his.texts().len() == 1, "{ran_out}");
            fake.answer(200, credits(0.4, 0.0));
            checked(&bob);
            assert!(matches!(third.await.expect("the call"), Ok(Answered::Value(_))));
            assert_eq!((mode(&bob), free(&bob).await), (Mode::Idle, true));
        });
    }

    #[test]
    fn a_refused_request_ends_the_wait_and_nobody_is_asked_again() {
        block_on(async {
            let Some((state, fake)) = idle("credits_refused", 100).await else { return };
            let asks = state.asks_fake();
            let waiting = requesting(&state, 500, HOUR);
            until(|| asks.texts().len() == 1, "the request").await;
            // Rule 10.
            asks.end(0, Ended::Refused(Some("no more this month".to_string())));
            let refused = waiting.await.expect("the call").expect_err("refused").to_string();
            assert!(refused.starts_with("nobody is asked for credits: this tool is not authorized to ask people for anything: no more this month. The X App's balance is 0.1") && refused.ends_with("and 0.5 was wanted"), "{refused}");
            // Rule 8, as for any other end.
            assert_eq!((mode(&state), shown(&state), free(&state).await), (Mode::Idle, None, true));
            // Asked for again, the call ends as soon, and nobody is asked.
            let again = request(&state, 500, HOUR).await.expect_err("refused").to_string();
            assert!(again.contains("no more this month"), "{again}");
            assert_eq!((asks.texts().len(), mode(&state), free(&state).await, fake.count()), (1, Mode::Idle, true, 0));
            // Rule 1: one the balance covers is answered still.
            assert!(matches!(request(&state, 50, HOUR).await, Ok(Answered::Value(_))));
        });
    }
}
