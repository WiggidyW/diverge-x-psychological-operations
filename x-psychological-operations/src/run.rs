//! A run of a psyop: it gathers, puts what it gathered through its
//! stages, and queues what passes the last.
//!
//! The rules:
//!
//! 1. **A psyop runs when its agent runs it, and the call is the
//!    run.** It answers when the run has ended, and a call that is let
//!    go ends its run.
//! 2. **One run of a psyop at a time.** A second is refused.
//! 3. **What a stage is given is kept before the stage is run.** A run
//!    that fails at a stage, or is let go, leaves it there, and the
//!    next run begins at that stage with it, so nothing is gathered,
//!    or paid for, twice.
//! 4. **What passes the last stage is put in the queue**, each post
//!    with its score and the psyop's message, and is kept as delivered
//!    by the psyop, which never delivers it again.
//! 5. **How a run ended is kept**, and answered: how many posts were
//!    gathered, how many passed each stage, how many were queued, and
//!    what gathering cost; or the stage it failed at, and why.

use std::sync::PoisonError;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::PgPool;
use sqlx::types::Json;

use crate::arguments::Mills;
use crate::money::usd;
use crate::psyops::{self, Kept};
use crate::rank::{self, Scored};
use crate::state::State;
use crate::store::failed;
use crate::x::model::Post;
use crate::{credentials, gather, queue};

/// What a stage was given, kept until the stage has run: rule 3.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Pending {
    /// Which stage it is for, the first being 0. One past the last is
    /// the delivery.
    stage: usize,
    /// What it was given: the posts, each with the score it has so
    /// far.
    posts: Vec<Scored>,
    /// How many posts the run gathered.
    gathered: usize,
    /// How many posts passed each stage before this one.
    passed: Vec<usize>,
    /// What gathering cost.
    cost: Mills,
    /// Why gathering ended early, where it did.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    stopped: Option<String>,
}

/// What holds a psyop as running, until it is let go: rule 2.
struct Running<'a> {
    state: &'a State,
    name: String,
}

impl Drop for Running<'_> {
    fn drop(&mut self) {
        self.state.running.lock().unwrap_or_else(PoisonError::into_inner).remove(&self.name);
    }
}

/// Keep what a stage is given: rule 3.
async fn keep(instance: &PgPool, name: &str, pending: &Pending) -> Result<(), String> {
    sqlx::query("update psyops set pending = $2 where name = $1").bind(name).bind(Json(pending)).execute(instance).await.map_err(failed)?;
    Ok(())
}

/// Keep how a run ended: rule 5. `done` says nothing is left to take
/// up.
async fn ended(instance: &PgPool, name: &str, outcome: &Value, done: bool, now: DateTime<Utc>) -> Result<(), String> {
    sqlx::query("update psyops set last_ran = $2, last_outcome = $3, pending = case when $4 then null else pending end where name = $1").bind(name).bind(now).bind(Json(outcome)).bind(done).execute(instance).await.map_err(failed)?;
    Ok(())
}

/// What a run begins with: what a failed stage was given, or what the
/// psyop gathers now. Rule 3.
async fn begun(state: &State, kept: &Kept, now: DateTime<Utc>) -> Result<Pending, String> {
    if let Some(pending) = kept.pending.clone().and_then(|pending| serde_json::from_value::<Pending>(pending).ok())
        && pending.stage <= kept.psyop.stages.len()
    {
        return Ok(pending);
    }
    let ready = credentials::ready(state, now).await.map_err(|failure| failure.to_string())?;
    let gathered = gather::gather(state, &ready, &kept.name, &kept.psyop, now).await.map_err(|failure| format!("gathering failed: {failure}"))?;
    Ok(Pending { stage: 0, gathered: gathered.posts.len(), posts: gathered.posts.into_iter().map(|post| Scored { post, score: 1.0 }).collect(), passed: Vec::new(), cost: gathered.cost, stopped: gathered.stopped })
}

/// `run_psyop`: rules 1 to 5.
pub async fn run(state: &State, name: &str, now: DateTime<Utc>) -> Result<Value, String> {
    let instance = state.store.instance(&state.client).await?;
    let Some(kept) = psyops::kept(instance, name).await? else { return Err(psyops::none(name)) };
    // Rule 2.
    if !state.running.lock().unwrap_or_else(PoisonError::into_inner).insert(name.to_string()) {
        return Err(format!("the psyop `{name}` runs already, and one run of it is made at a time"));
    }
    let _running = Running { state, name: name.to_string() };
    let resumed = kept.pending.is_some();
    let mut pending = match begun(state, &kept, now).await {
        Ok(pending) => pending,
        Err(why) => {
            ended(instance, name, &json!({ "ended": "failed", "why": why }), true, now).await?;
            return Err(format!("the psyop `{name}` failed: {why}"));
        }
    };
    while pending.stage < kept.psyop.stages.len() {
        // Rule 3.
        keep(instance, name, &pending).await?;
        let posts: Vec<Post> = pending.posts.iter().map(|scored| scored.post.clone()).collect();
        match rank::stage(state, &kept.psyop.stages[pending.stage], posts).await {
            Ok(passed) => {
                pending.passed.push(passed.len());
                pending.posts = passed;
                pending.stage += 1;
            }
            Err(why) => {
                let outcome = json!({ "ended": "failed", "stage": pending.stage, "why": why, "gathered": pending.gathered, "passed": pending.passed, "cost": usd(pending.cost) });
                ended(instance, name, &outcome, false, now).await?;
                return Err(format!("the psyop `{name}` failed at stage {}, of {} posts: {why}. What that stage was given is kept, and the next run begins there", pending.stage, pending.posts.len()));
            }
        }
    }
    keep(instance, name, &pending).await?;
    // Rule 4.
    let mut queued = 0;
    for scored in &pending.posts {
        if queue::put(instance, &scored.post.id, scored.score, name, kept.psyop.message.as_deref(), now).await? {
            queued += 1;
        }
        sqlx::query("insert into delivered (psyop, post_id) values ($1, $2) on conflict do nothing").bind(name).bind(&scored.post.id).execute(instance).await.map_err(failed)?;
    }
    // Rule 5.
    let mut outcome = json!({ "ended": "delivered", "gathered": pending.gathered, "passed": pending.passed, "queued": queued, "cost": usd(pending.cost) });
    if let Some(stopped) = &pending.stopped {
        outcome["gathering_stopped"] = json!(stopped);
    }
    if resumed {
        outcome["resumed"] = json!(true);
    }
    ended(instance, name, &outcome, true, now).await?;
    outcome["name"] = json!(name);
    outcome["in_queue"] = json!(queue::count(instance).await?);
    Ok(outcome)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::credentials::seed;
    use crate::page::Asked;
    use crate::psyops::tests::{judge, psyop};
    use crate::rank::deciding;
    use crate::state::{at, block_on, faked};
    use crate::x::model::answered;

    /// The posts in the queue, by id, in order.
    async fn queued(state: &State) -> Vec<(String, f64)> {
        let read = queue::read(state, Asked::default()).await.expect("read");
        read["posts"].as_array().expect("posts").iter().map(|post| (post["post_id"].as_str().expect("an id").to_string(), (post["score"].as_f64().expect("a score") * 1000.0).round() / 1000.0)).collect()
    }

    #[test]
    fn a_run_gathers_ranks_and_queues_and_never_delivers_a_post_twice() {
        block_on(async {
            let Some((state, x)) = faked("run").await else { return };
            seed(&state, true, Some(at(172_800))).await;
            let fake = state.decisions_fake();
            fake.rankers.lock().expect("the fake").push(judge());
            let it = psyop(json!({
                "sources": [{ "type": "timeline", "max_posts": 10 }],
                "stages": [
                    { "type": "rate", "agent": { "name": "judge" }, "instructions": "How good?", "levels": ["bad", "fair", "good"], "output_threshold": 0.5 },
                    { "type": "rank", "agent": { "name": "judge" }, "instructions": "Which?", "output_top": { "type": "fixed", "value": 2 } }
                ],
                "message": "Worth a reply."
            }));
            psyops::set(&state, "eth", it, at(0)).await.expect("set");
            assert!(run(&state, "none", at(0)).await.expect_err("no psyop").contains("there is no psyop named `none`"));
            // `1` is bad; the rest are good or fair. Of those, `4` is chosen most, then `3`.
            *fake.decider.lock().expect("the fake") = Some(deciding(|id| if id == "1" { 0 } else if id == "2" { 1 } else { 2 }, |id| match id { "4" => 5.0, "3" => 3.0, _ => 2.0 }));
            x.answer(200, answered(&[("1", "7", "a", 0), ("2", "7", "b", 0), ("3", "8", "c", 0), ("4", "8", "d", 0)], None));
            let outcome = run(&state, "eth", at(0)).await.expect("ran");
            // Four posts and two authors.
            assert_eq!(outcome, json!({ "ended": "delivered", "gathered": 4, "passed": [3, 2], "queued": 2, "cost": 0.04, "name": "eth", "in_queue": 2 }));
            assert_eq!(queued(&state).await, [("4".to_string(), 0.5), ("3".to_string(), 0.3)]);
            let got = psyops::get(&state, "eth").await.expect("a psyop");
            assert_eq!((got["last_ran"].clone(), got["last_outcome"]["queued"].clone(), got.get("resumes"), got["running"].clone()), (json!("2027-01-15T08:00:00Z"), json!(2), None, json!(false)));
            // Rule 4: a second run, with one new post, delivers the new one and no other.
            x.answer(200, answered(&[("3", "8", "c", 0), ("4", "8", "d", 0), ("5", "9", "e", 0)], None));
            let again = run(&state, "eth", at(1000)).await.expect("ran");
            assert_eq!((again["gathered"].clone(), again["passed"].clone(), again["queued"].clone(), again["in_queue"].clone()), (json!(1), json!([1, 1]), json!(1), json!(3)));
            assert_eq!(queued(&state).await.last().expect("a post"), &("5".to_string(), 1.0));
        });
    }

    #[test]
    fn a_run_that_fails_at_a_stage_is_taken_up_there() {
        block_on(async {
            let Some((state, x)) = faked("run_resume").await else { return };
            seed(&state, true, Some(at(172_800))).await;
            let fake = state.decisions_fake();
            fake.rankers.lock().expect("the fake").push(judge());
            let it = psyop(json!({ "sources": [{ "type": "mentions", "max_posts": 5 }], "stages": [{ "type": "bare" }, { "type": "rank", "agent": { "name": "judge" }, "instructions": "Which?", "output_top": { "type": "fixed", "value": 1 } }] }));
            psyops::set(&state, "m", it, at(0)).await.expect("set");
            x.answer(200, answered(&[("1", "7", "a", 0), ("2", "7", "b", 0)], None));
            // The agent that ranks answers no decisions.
            let failed = run(&state, "m", at(0)).await.expect_err("failed");
            assert!(failed.contains("failed at stage 1, of 2 posts: that agent's image answers no structured decisions") && failed.contains("the next run begins there"), "{failed}");
            let got = psyops::get(&state, "m").await.expect("a psyop");
            assert_eq!((got["last_outcome"].clone(), got["resumes"].clone()), (json!({ "ended": "failed", "stage": 1, "why": "that agent's image answers no structured decisions, so it cannot rank", "gathered": 2, "passed": [2], "cost": 0.02 }), json!(true)));
            assert_eq!(queue::count(state.store.instance(&state.client).await.expect("the database")).await, Ok(0));
            // Rule 3: the next run asks X nothing, and begins at the stage that failed.
            *fake.decider.lock().expect("the fake") = Some(deciding(|_| 0, |id| if id == "2" { 3.0 } else { 1.0 }));
            let resumed = run(&state, "m", at(60)).await.expect("ran");
            assert_eq!(resumed, json!({ "ended": "delivered", "gathered": 2, "passed": [2, 1], "queued": 1, "cost": 0.02, "resumed": true, "name": "m", "in_queue": 1 }));
            assert_eq!((x.count(), queued(&state).await), (1, vec![("2".to_string(), 0.75)]));
            assert_eq!(psyops::get(&state, "m").await.expect("a psyop").get("resumes"), None);
        });
    }

    #[test]
    fn one_run_at_a_time_and_a_run_with_nothing_set_up_fails() {
        block_on(async {
            let Some((state, x)) = faked("run_once").await else { return };
            psyops::set(&state, "t", psyop(json!({ "sources": [{ "type": "timeline", "max_posts": 10 }] })), at(0)).await.expect("set");
            // X is not set up.
            assert!(run(&state, "t", at(0)).await.expect_err("not set up").contains("the psyop `t` failed: X is not set up"));
            assert_eq!(psyops::get(&state, "t").await.expect("a psyop")["last_outcome"]["ended"], json!("failed"));
            // Rule 2.
            state.running.lock().expect("running").insert("t".to_string());
            assert!(run(&state, "t", at(0)).await.expect_err("runs").contains("runs already"));
            state.running.lock().expect("running").clear();
            // A psyop with no stage queues all it gathers, and a run that gathers nothing queues nothing.
            seed(&state, true, Some(at(172_800))).await;
            x.answer(200, answered(&[("1", "7", "a", 0)], None));
            assert_eq!(run(&state, "t", at(0)).await.expect("ran")["queued"], json!(1));
            x.answer(200, json!({ "meta": { "result_count": 0 } }));
            let nothing = run(&state, "t", at(2000)).await.expect("ran");
            assert_eq!((nothing["gathered"].clone(), nothing["queued"].clone(), nothing["in_queue"].clone()), (json!(0), json!(0), json!(1)));
            // It is let go of when it ends, however it ends.
            assert!(state.running.lock().expect("running").is_empty());
        });
    }
}
