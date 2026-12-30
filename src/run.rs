//! A run of a psyop, in steps: it gathers, each of its stages is run
//! in turn, and what passes the last is put in the queue.
//!
//! The rules:
//!
//! 1. **A run is its agent's to step through.** `run_psyop_gather`
//!    begins one, `run_psyop_stage` runs its next stage, and
//!    `run_psyop_cancel` scraps it. Each is one call, which answers
//!    when its step has ended.
//! 2. **Steps go in order.** A gather is refused where a run is begun;
//!    a stage is refused before the gather, and unless it is the next
//!    one. What is refused says which step is next. Stages are
//!    numbered from 1.
//! 3. **What a step is to be given is kept**: after the gather, every
//!    post gathered; after a stage, what passed it. That is all a run
//!    is, between two steps.
//! 4. **A stage that fails changes nothing.** What it was given is
//!    kept still, and it is still the next step.
//! 5. **What passes the last stage is delivered**: put in the queue,
//!    each post with its score and the psyop's message, and kept as
//!    delivered by the psyop, which never delivers it again. A psyop
//!    with no stage delivers at its gather.
//! 6. **Once delivered, nothing of the run is kept.** Nor after a
//!    cancel, nor after a gather that fails.
//! 7. **One step of a psyop at a time.** A cancel stops a step in
//!    progress, and waits for it to have stopped before it scraps the
//!    run.
//! 8. **How a run last ended is kept**, for `get_psyop` to state.
//! 9. **A gather holds the most it could cost, from its beginning to
//!    its end**: see [`money`](crate::money). It is refused where what
//!    is left of the quota, and held by no other call, would not cover
//!    that. So gathers that run at once cannot together spend past the
//!    quota, and a gather that begins is paid for to its end.
//! 10. **A person comes before X.** A gather that waits for posts from
//!     For You waits before it reads anything, so that one nobody
//!     scrolls for has cost nothing. What it holds, it holds while it
//!     waits.
//! 11. **A step of a psyop that names an agent it may not ask is
//!     refused**, before anything is asked, spent or changed: see
//!     [`psyops::strangers`]. A run that is begun is kept.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::PgPool;
use sqlx::types::Json;
use tokio::sync::Notify;

use crate::arguments::Mills;
use crate::decisions::purpose;
use crate::money::{self, usd};
use crate::psyops::{self, Kept};
use crate::rank::{self, Scored};
use crate::state::State;
use crate::store::failed;
use crate::x::model::Post;
use crate::{credentials, gather, queue};

/// How long a gather waits for a person where it does not say, in
/// seconds.
pub const WAIT: u64 = 3600;

/// How long a gather waits for a person at most, in seconds.
pub const LONGEST: u64 = 86_400;

/// A run, between two steps: rule 3.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Progress {
    /// How many stages have run: the next is one more, as they are
    /// numbered.
    pub stage: usize,
    /// What the next step is to be given: the posts, each with the
    /// score it has so far.
    pub posts: Vec<Scored>,
    /// How many posts the gather gave.
    pub gathered: usize,
    /// How many posts passed each stage so far.
    pub passed: Vec<usize>,
    /// What the gather cost.
    pub cost: Mills,
    /// Why the gather ended early, where it did.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stopped: Option<String>,
    /// The structured decisions that failed in the stages so far, and
    /// were left out of them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub failed: Vec<FailedAt>,
}

/// A structured decision that failed, and the stage it was of.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FailedAt {
    /// The stage, the first being 1.
    pub stage: usize,
    /// Which of the stage's structured decisions, the first being 1.
    pub structured_decision: usize,
    /// Why.
    pub why: String,
}

/// What stops a step in progress: rule 7.
#[derive(Default)]
pub struct Stop {
    stopped: AtomicBool,
    told: Notify,
}

impl Stop {
    /// Resolves once the step is told to stop.
    async fn asked(&self) {
        while !self.stopped.load(Ordering::SeqCst) {
            self.told.notified().await;
        }
    }
}

/// What holds a psyop as having a step in progress, until it is let
/// go: rule 7.
struct Running<'a> {
    state: &'a State,
    name: String,
    stop: Arc<Stop>,
}

impl Drop for Running<'_> {
    fn drop(&mut self) {
        self.state.running.send_modify(|running| drop(running.remove(&self.name)));
    }
}

/// Begin a step of the psyop `name`: rule 7.
fn begun<'a>(state: &'a State, name: &str) -> Result<Running<'a>, String> {
    let stop = Arc::new(Stop::default());
    // Looked at and taken at once: two steps never both begin.
    let begins = state.running.send_if_modified(|running| {
        let free = !running.contains_key(name);
        if free {
            running.insert(name.to_string(), Arc::clone(&stop));
        }
        free
    });
    if !begins {
        return Err(format!("a step of the psyop `{name}` is in progress, and one is run at a time: wait for it, or `run_psyop_cancel` it"));
    }
    Ok(Running { state, name: name.to_string(), stop })
}

/// Rule 11: that every agent the psyop names may be asked now, before
/// `stage`, or before the gather, where there is none.
async fn allowed(state: &State, kept: &Kept, stop: &Stop, stage: Option<u64>) -> Result<(), String> {
    let name = &kept.name;
    let purpose = purpose(name, stage);
    let strangers = tokio::select! {
        strangers = psyops::strangers(state, &purpose, &kept.psyop) => strangers.map_err(|why| format!("the psyop `{name}` is not run: {why}"))?,
        () = stop.asked() => return Err("the run was cancelled".to_string()),
    };
    if strangers.is_empty() {
        return Ok(());
    }
    let run = if stage.is_some() { ". Its run is kept, and replacing the psyop scraps it: if the agent may be asked again, this same stage runs" } else { "" };
    Err(format!("the psyop `{name}` is not run: {}. Replace it with `set_psyop`, naming agents that `list_structured_decision_agents` answers{run}", psyops::stranger(&strangers)))
}

/// The run of a psyop, where one is begun: rule 3.
pub fn progress(kept: &Kept) -> Option<Progress> {
    kept.pending.clone().and_then(|pending| serde_json::from_value(pending).ok())
}

/// What is said of the step that is next, of a psyop with `stages`.
fn next(progress: &Progress, stages: usize) -> Value {
    json!({ "stage": progress.stage + 1, "of": stages })
}

/// A run, as `get_psyop` states it.
pub fn stated(kept: &Kept) -> Option<Value> {
    progress(kept).map(|progress| json!({ "next": next(&progress, kept.psyop.stages.len()), "posts": progress.posts.len(), "gathered": progress.gathered, "passed": progress.passed, "cost": usd(progress.cost) }))
}

/// Keep a run, or with none, forget it: rules 3 and 6.
async fn keep(instance: &PgPool, name: &str, progress: Option<&Progress>) -> Result<(), String> {
    sqlx::query("update psyops set pending = $2 where name = $1").bind(name).bind(progress.map(Json)).execute(instance).await.map_err(failed)?;
    Ok(())
}

/// Keep how a run ended: rule 8.
async fn ended(instance: &PgPool, name: &str, outcome: &Value, now: DateTime<Utc>) -> Result<(), String> {
    sqlx::query("update psyops set last_ran = $2, last_outcome = $3 where name = $1").bind(name).bind(now).bind(Json(outcome)).execute(instance).await.map_err(failed)?;
    Ok(())
}

/// Deliver what passed the last step, and forget the run: rules 5 and
/// 6. Answers how the run ended.
async fn delivered(instance: &PgPool, kept: &Kept, progress: &Progress, now: DateTime<Utc>) -> Result<Value, String> {
    let mut queued = 0;
    for scored in &progress.posts {
        if queue::put(instance, &scored.post.id, scored.score, &kept.name, kept.psyop.message.as_deref(), now).await? {
            queued += 1;
        }
        sqlx::query("insert into delivered (psyop, post_id) values ($1, $2) on conflict do nothing").bind(&kept.name).bind(&scored.post.id).execute(instance).await.map_err(failed)?;
    }
    keep(instance, &kept.name, None).await?;
    let mut outcome = json!({ "ended": "delivered", "gathered": progress.gathered, "passed": progress.passed, "queued": queued, "cost": usd(progress.cost) });
    if let Some(stopped) = &progress.stopped {
        outcome["gathering_stopped"] = json!(stopped);
    }
    if !progress.failed.is_empty() {
        outcome["failed"] = json!(progress.failed);
    }
    ended(instance, &kept.name, &outcome, now).await?;
    outcome["in_queue"] = json!(queue::count(instance).await?);
    Ok(outcome)
}

/// How long a gather waits for a person, where it asks `seconds`.
pub fn wait(seconds: Option<u64>) -> Result<Duration, String> {
    match seconds.unwrap_or(WAIT) {
        0 => Err("`timeout_seconds` is how long to wait for a person, and is at least 1".to_string()),
        seconds if seconds > LONGEST => Err(format!("`timeout_seconds` is {LONGEST} at most, a day, and {seconds} was asked for")),
        seconds => Ok(Duration::from_secs(seconds)),
    }
}

/// `run_psyop_gather`: rules 1 to 3, 5 and 6. `timeout` is how long a
/// psyop with a For You source waits for a person.
pub async fn gather(state: &State, name: &str, timeout: Duration, now: DateTime<Utc>) -> Result<Value, String> {
    let instance = state.store.instance(&state.client).await?;
    let Some(kept) = psyops::kept(instance, name).await? else { return Err(psyops::none(name)) };
    let stages = kept.psyop.stages.len();
    // Rule 2.
    if let Some(progress) = progress(&kept) {
        return Err(format!("a run of the psyop `{name}` is begun, and has gathered: its next step is stage {} of {stages}. Run that with `run_psyop_stage`, or scrap the run with `run_psyop_cancel`", progress.stage + 1));
    }
    let running = begun(state, name)?;
    allowed(state, &kept, &running.stop, None).await?;
    let work = async {
        let ready = credentials::ready(state, now).await.map_err(|failure| failure.to_string())?;
        // Rule 9: covered before anyone is asked for anything.
        let hold = money::covered(state, &ready, psyops::max_cost(&kept.psyop), "run_psyop_gather", now).await.map_err(|failure| failure.to_string())?;
        let gathered = async {
            // Rule 10.
            let mut waited = crate::scroll::waited(state, &kept, timeout).await?;
            let now = now + waited.took;
            let reply = waited.reply.take();
            // The sign-in, as it is after the wait.
            let gathered = match credentials::ready(state, now).await {
                Ok(ready) => gather::gather(state, &ready, name, &kept.psyop, &hold, now).await.map_err(|failure| format!("gathering failed: {failure}")),
                Err(failure) => Err(failure.to_string()),
            };
            // What a person saved was this gather's, and is nobody's now.
            if waited.scrolled() {
                crate::scroll::forgotten(instance).await?;
            }
            Ok((gathered?, now, reply))
        }
        .await;
        // What it took of the App's balance and did not spend is put back.
        hold.settled().await;
        gathered
    };
    let gathered = tokio::select! {
        gathered = work => gathered,
        () = running.stop.asked() => Err("the run was cancelled".to_string()),
    };
    let (gathered, now, reply) = match gathered {
        Ok(gathered) => gathered,
        // Rule 6.
        Err(why) => {
            ended(instance, name, &json!({ "ended": "failed", "step": "gather", "why": why }), now).await?;
            return Err(format!("the psyop `{name}` gathered nothing: {why}"));
        }
    };
    let progress = Progress { stage: 0, gathered: gathered.posts.len(), posts: gathered.posts.into_iter().map(|post| Scored { post, score: 1.0 }).collect(), passed: Vec::new(), cost: gathered.cost, stopped: gathered.stopped, failed: Vec::new() };
    // Rule 5: with no stage, the gather is the last step.
    if stages == 0 {
        let mut outcome = delivered(instance, &kept, &progress, now).await?;
        outcome["name"] = json!(name);
        if let Some(reply) = &reply {
            outcome["reply"] = json!(crate::asks::written(reply));
        }
        return Ok(outcome);
    }
    // Rule 3.
    keep(instance, name, Some(&progress)).await?;
    let mut outcome = json!({ "name": name, "gathered": progress.gathered, "cost": usd(progress.cost), "next": next(&progress, stages) });
    if let Some(stopped) = &progress.stopped {
        outcome["gathering_stopped"] = json!(stopped);
    }
    if let Some(reply) = &reply {
        outcome["reply"] = json!(crate::asks::written(reply));
    }
    Ok(outcome)
}

/// `run_psyop_stage`: rules 1 to 6. `number` is the stage, the first
/// being 1.
pub async fn stage(state: &State, name: &str, number: u64, now: DateTime<Utc>) -> Result<Value, String> {
    let instance = state.store.instance(&state.client).await?;
    let Some(kept) = psyops::kept(instance, name).await? else { return Err(psyops::none(name)) };
    let stages = kept.psyop.stages.len();
    let wanted = usize::try_from(number).unwrap_or(usize::MAX);
    // Rule 2.
    if wanted == 0 || wanted > stages {
        return Err(match stages {
            0 => format!("the psyop `{name}` has no stage: its gather delivers"),
            stages => format!("the psyop `{name}` has {stages} stages, numbered from 1, and {number} is none of them"),
        });
    }
    let Some(mut progress) = progress(&kept) else {
        return Err(format!("no run of the psyop `{name}` is begun: `run_psyop_gather` comes first, and then stage 1"));
    };
    let next = progress.stage + 1;
    if wanted < next {
        return Err(format!("stage {number} of the psyop `{name}` has run already in this run: the next step is stage {next} of {stages}"));
    }
    if wanted > next {
        return Err(format!("stage {next} of the psyop `{name}` has not run yet, and comes before stage {number}"));
    }
    let running = begun(state, name)?;
    allowed(state, &kept, &running.stop, Some(number)).await?;
    let given = progress.posts.len();
    let posts: Vec<Post> = progress.posts.iter().map(|scored| scored.post.clone()).collect();
    let purpose = purpose(name, Some(number));
    let ran = tokio::select! {
        ran = rank::stage(state, &purpose, &kept.psyop.stages[progress.stage], posts) => ran,
        () = running.stop.asked() => Err("the run was cancelled".to_string()),
    };
    let rank::Staged { passed, failed } = match ran {
        Ok(staged) => staged,
        // Rule 4.
        Err(why) => {
            ended(instance, name, &json!({ "ended": "failed", "step": "stage", "stage": number, "why": why }), now).await?;
            return Err(format!("stage {number} of {stages} of the psyop `{name}` failed, of {given} posts: {why}. Nothing has changed: it is still the next step, and may be run again"));
        }
    };
    progress.passed.push(passed.len());
    progress.posts = passed;
    progress.stage = wanted;
    // What failed of this stage is said with it, and kept for the run's outcome.
    progress.failed.extend(failed.iter().map(|failed| FailedAt { stage: wanted, structured_decision: failed.structured_decision, why: failed.why.clone() }));
    let mut outcome = json!({ "name": name, "stage": number, "of": stages, "given": given, "passed": progress.posts.len() });
    if !failed.is_empty() {
        outcome["failed"] = json!(failed);
    }
    if wanted == stages {
        // Rule 5.
        let ending = delivered(instance, &kept, &progress, now).await?;
        for member in ["ended", "queued", "in_queue", "cost"] {
            outcome[member] = ending[member].clone();
        }
    } else {
        // Rule 3.
        keep(instance, name, Some(&progress)).await?;
        outcome["next"] = self::next(&progress, stages);
    }
    Ok(outcome)
}

/// `run_psyop_cancel`: rules 6 and 7. Answers what was scrapped.
pub async fn cancel(state: &State, name: &str, now: DateTime<Utc>) -> Result<Value, String> {
    let instance = state.store.instance(&state.client).await?;
    if psyops::kept(instance, name).await?.is_none() {
        return Err(psyops::none(name));
    }
    // Rule 7: a step in progress is told to stop, and waited for.
    let mut running = state.running.subscribe();
    let mut stopped = false;
    loop {
        let Some(stop) = running.borrow_and_update().get(name).cloned() else { break };
        stopped = true;
        stop.stopped.store(true, Ordering::SeqCst);
        stop.told.notify_one();
        // Until that step has: another may have begun by then.
        let ended = |running: &HashMap<String, Arc<Stop>>| !running.get(name).is_some_and(|now| Arc::ptr_eq(now, &stop));
        let _ = running.wait_for(ended).await;
    }
    // What a person saved for it from For You goes with it, unless
    // what is saved now is another psyop's.
    if let Ok(_one) = state.scrolling.try_lock() {
        crate::scroll::forgotten(instance).await?;
    }
    // What is there now, the step having ended however it ended.
    let Some(kept) = psyops::kept(instance, name).await? else { return Err(psyops::none(name)) };
    let begun = progress(&kept);
    keep(instance, name, None).await?;
    let was = match (&begun, stopped) {
        (Some(progress), _) => format!("a run that had gathered {} posts, and whose next step was stage {} of {}", progress.gathered, progress.stage + 1, kept.psyop.stages.len()),
        (None, true) => "a gather in progress".to_string(),
        (None, false) => "nothing: no run of it was begun".to_string(),
    };
    let cancelled = begun.is_some() || stopped;
    if cancelled {
        ended(instance, name, &json!({ "ended": "cancelled" }), now).await?;
    }
    Ok(json!({ "name": name, "cancelled": cancelled, "was": was }))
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

    const HOUR: Duration = Duration::from_secs(3600);

    /// The posts in the queue, by id, in order.
    async fn queued(state: &State) -> Vec<(String, f64)> {
        let read = queue::read(state, Asked::default()).await.expect("read");
        read["posts"].as_array().expect("posts").iter().map(|post| (post["post_id"].as_str().expect("an id").to_string(), (post["score"].as_f64().expect("a score") * 1000.0).round() / 1000.0)).collect()
    }

    /// A psyop of two stages: a scoring that keeps half and more, and a
    /// ranking that keeps the best two.
    fn staged() -> psyops::Psyop {
        psyop(json!({
            "sources": [{ "type": "timeline", "max_posts": 10 }],
            "stages": [
                { "structured_decisions": [{ "type": "score", "weight": 1, "agent": { "template": "aa11", "index": 0 }, "instructions": "How good?", "levels": ["bad", "fair", "good"] }], "output_threshold": 0.5 },
                { "structured_decisions": [{ "type": "rank", "weight": 1, "agent": { "template": "aa11", "index": 0 }, "instructions": "Which?" }], "output_top": { "type": "fixed", "value": 2 } }
            ],
            "message": "Worth a reply."
        }))
    }

    #[test]
    fn a_wait_is_an_hour_unless_said_and_a_day_at_most() {
        assert_eq!((wait(None), wait(Some(1)), wait(Some(86_400))), (Ok(HOUR), Ok(Duration::from_secs(1)), Ok(Duration::from_secs(86_400))));
        assert!(wait(Some(0)).expect_err("nothing").contains("at least 1") && wait(Some(86_401)).expect_err("too long").contains("86400 at most"));
    }

    #[test]
    fn a_run_is_stepped_through_in_order_and_leaves_nothing() {
        block_on(async {
            let Some((state, x)) = faked("run").await else { return };
            seed(&state, true, Some(at(172_800))).await;
            let fake = state.decisions_fake();
            fake.structured_decision_agents.send_modify(|agents| agents.push(judge()));
            psyops::set(&state, "eth", staged(), at(0)).await.expect("set");
            assert!(gather(&state, "none", HOUR, at(0)).await.expect_err("no psyop").contains("there is no psyop named `none`"));
            // Rule 2: no stage before the gather, and none that the psyop has not.
            assert!(stage(&state, "eth", 1, at(0)).await.expect_err("no run").contains("`run_psyop_gather` comes first"));
            assert!(stage(&state, "eth", 3, at(0)).await.expect_err("no such stage").contains("has 2 stages, numbered from 1"));
            assert!(stage(&state, "eth", 0, at(0)).await.is_err());
            // `1` is bad; the rest are good or fair. Of those, `4` is chosen most, then `3`.
            fake.decider.send_replace(Some(deciding(|id| if id == "1" { 0 } else if id == "2" { 1 } else { 2 }, |id| match id { "4" => 5.0, "3" => 3.0, _ => 2.0 })));
            x.answer(200, answered(&[("1", "7", "a", 0), ("2", "7", "b", 0), ("3", "8", "c", 0), ("4", "8", "d", 0)], None));
            // Rule 3: four posts, kept for stage 1.
            assert_eq!(gather(&state, "eth", HOUR, at(0)).await, Ok(json!({ "name": "eth", "gathered": 4, "cost": 0.02, "next": { "stage": 1, "of": 2 } })));
            assert_eq!(psyops::get(&state, "eth").await.expect("a psyop")["progress"], json!({ "next": { "stage": 1, "of": 2 }, "posts": 4, "gathered": 4, "passed": [], "cost": 0.02 }));
            // Rule 2: no second gather, and no stage but the next.
            assert!(gather(&state, "eth", HOUR, at(1)).await.expect_err("begun").contains("its next step is stage 1 of 2"));
            assert!(stage(&state, "eth", 2, at(1)).await.expect_err("out of turn").contains("stage 1 of the psyop `eth` has not run yet"));
            assert_eq!((x.count(), fake.count(), queued(&state).await.len()), (1, 0, 0));
            assert_eq!(stage(&state, "eth", 1, at(2)).await, Ok(json!({ "name": "eth", "stage": 1, "of": 2, "given": 4, "passed": 3, "next": { "stage": 2, "of": 2 } })));
            assert!(stage(&state, "eth", 1, at(3)).await.expect_err("ran").contains("stage 1 of the psyop `eth` has run already in this run: the next step is stage 2 of 2"));
            // Rule 5: the last stage delivers.
            assert_eq!(stage(&state, "eth", 2, at(4)).await, Ok(json!({ "name": "eth", "stage": 2, "of": 2, "given": 3, "passed": 2, "ended": "delivered", "queued": 2, "in_queue": 2, "cost": 0.02 })));
            // Chosen 5, 3 and 2 parts of 10: the best is 1, and the next three fifths of it.
            assert_eq!(queued(&state).await, [("4".to_string(), 1.0), ("3".to_string(), 0.6)]);
            // Whoever authorizes what was asked is told the psyop, and the stage where one ran.
            assert_eq!(*fake.listed_for.borrow(), ["the psyop `eth`", "the psyop `eth`", "the psyop `eth`, stage 1", "the psyop `eth`, stage 2"]);
            let put = fake.put_for.borrow().clone();
            assert_eq!((put.first().map(String::as_str), put.last().map(String::as_str)), (Some("the psyop `eth`, stage 1"), Some("the psyop `eth`, stage 2")));
            // Rule 6: nothing of the run is kept, and the next begins with a gather.
            let got = psyops::get(&state, "eth").await.expect("a psyop");
            assert_eq!((got.get("progress"), got["last_outcome"]["ended"].clone(), got["last_outcome"]["passed"].clone(), got["last_ran"].clone()), (None, json!("delivered"), json!([3, 2]), json!("2027-01-15T08:00:04Z")));
            assert!(stage(&state, "eth", 1, at(5)).await.expect_err("no run").contains("`run_psyop_gather` comes first"));
            // A second run, with one new post, delivers the new one and no other.
            x.answer(200, answered(&[("3", "8", "c", 0), ("4", "8", "d", 0), ("5", "9", "e", 0)], None));
            assert_eq!(gather(&state, "eth", HOUR, at(1000)).await.expect("gathered")["gathered"], json!(1));
            stage(&state, "eth", 1, at(1001)).await.expect("staged");
            let last = stage(&state, "eth", 2, at(1002)).await.expect("staged");
            assert_eq!((last["queued"].clone(), last["in_queue"].clone()), (json!(1), json!(3)));
        });
    }

    #[test]
    fn a_stage_says_which_of_its_structured_decisions_failed_and_fails_where_all_did() {
        use diverge_sdk::shared::containers::structured_decisions::Question;
        block_on(async {
            let Some((state, x)) = faked("run_wide").await else { return };
            seed(&state, true, Some(at(172_800))).await;
            let fake = state.decisions_fake();
            fake.structured_decision_agents.send_modify(|agents| agents.push(judge()));
            let asking = |levels: [&str; 2], weight: u64| json!({ "type": "score", "weight": weight, "agent": { "template": "aa11", "index": 0 }, "instructions": "How good?", "levels": levels });
            // The first stage has one that answers and one that will not; the second has two that will not.
            psyops::set(&state, "wide", psyop(json!({ "sources": [{ "type": "timeline", "max_posts": 10 }], "stages": [
                { "structured_decisions": [asking(["bad", "good"], 1), asking(["boom", "calm"], 3)], "output_threshold": 0.5 },
                { "structured_decisions": [asking(["boom", "calm"], 1), asking(["boom", "quiet"], 1)] }
            ] })), at(0)).await.expect("set");
            // An agent that puts `2` at the higher level, and refuses a decision one of whose levels is `boom`.
            let answering = deciding(|id| usize::from(id == "2"), |_| 1.0);
            let refusing: crate::decisions::fake::Decider = Arc::new(move |questions: &[Question]| {
                let boom = questions.iter().any(|question| matches!(question, Question::Score { levels, .. } if levels.iter().any(|level| level[0].as_text().is_some_and(|text| text.text == "boom"))));
                if boom { Err("the agent would not answer".to_string()) } else { answering(questions) }
            });
            fake.decider.send_replace(Some(refusing));
            x.answer(200, answered(&[("1", "7", "a", 0), ("2", "7", "b", 0)], None));
            gather(&state, "wide", HOUR, at(0)).await.expect("gathered");
            // One failed and one answered: the stage ran on the one, and says of the other.
            let failed = json!([{ "structured_decision": 2, "why": "the agent would not answer" }]);
            assert_eq!(stage(&state, "wide", 1, at(1)).await, Ok(json!({ "name": "wide", "stage": 1, "of": 2, "given": 2, "passed": 1, "failed": failed, "next": { "stage": 2, "of": 2 } })));
            // Both failed: the stage did, with each one's reason, and is still the next step.
            let why = stage(&state, "wide", 2, at(2)).await.expect_err("all failed");
            assert!(why.contains("stage 2 of 2 of the psyop `wide` failed, of 1 posts: every one of its 2 structured decisions failed. structured decision 1: the agent would not answer. structured decision 2: the agent would not answer") && why.contains("it is still the next step"), "{why}");
            let got = psyops::get(&state, "wide").await.expect("a psyop");
            assert_eq!((got["progress"]["next"].clone(), got["progress"]["posts"].clone(), queued(&state).await.len()), (json!({ "stage": 2, "of": 2 }), json!(1), 0));
            // Run again with an agent that answers, it passes, and the run's outcome keeps what failed on the way.
            fake.decider.send_replace(Some(deciding(|_| 1, |_| 1.0)));
            let last = stage(&state, "wide", 2, at(3)).await.expect("staged");
            assert_eq!((last["passed"].clone(), last["queued"].clone(), last.get("failed")), (json!(1), json!(1), None));
            assert_eq!(psyops::get(&state, "wide").await.expect("a psyop")["last_outcome"]["failed"], json!([{ "stage": 1, "structured_decision": 2, "why": "the agent would not answer" }]));
        });
    }

    #[test]
    fn a_stage_that_fails_is_still_the_next_and_a_cancel_scraps_the_run() {
        block_on(async {
            let Some((state, x)) = faked("run_fail").await else { return };
            seed(&state, true, Some(at(172_800))).await;
            let fake = state.decisions_fake();
            fake.structured_decision_agents.send_modify(|agents| agents.push(judge()));
            psyops::set(&state, "eth", staged(), at(0)).await.expect("set");
            // Nothing to cancel is said, and is no error.
            assert_eq!(cancel(&state, "eth", at(0)).await, Ok(json!({ "name": "eth", "cancelled": false, "was": "nothing: no run of it was begun" })));
            assert!(cancel(&state, "none", at(0)).await.is_err());
            x.answer(200, answered(&[("1", "7", "a", 0), ("2", "7", "b", 0)], None));
            gather(&state, "eth", HOUR, at(0)).await.expect("gathered");
            // Rule 4: the agent that ranks answers no decisions.
            let failed = stage(&state, "eth", 1, at(1)).await.expect_err("failed");
            assert!(failed.contains("stage 1 of 2 of the psyop `eth` failed, of 2 posts: that agent's image answers no structured decisions") && failed.contains("it is still the next step"), "{failed}");
            let got = psyops::get(&state, "eth").await.expect("a psyop");
            assert_eq!((got["progress"]["next"].clone(), got["progress"]["posts"].clone(), got["last_outcome"]["stage"].clone()), (json!({ "stage": 1, "of": 2 }), json!(2), json!(1)));
            fake.decider.send_replace(Some(deciding(|_| 2, |id| if id == "2" { 3.0 } else { 1.0 })));
            assert_eq!(stage(&state, "eth", 1, at(2)).await.expect("staged")["passed"], json!(2));
            // Rule 6: cancelled between stages, nothing is kept, and nothing was queued.
            assert_eq!(cancel(&state, "eth", at(3)).await, Ok(json!({ "name": "eth", "cancelled": true, "was": "a run that had gathered 2 posts, and whose next step was stage 2 of 2" })));
            let got = psyops::get(&state, "eth").await.expect("a psyop");
            assert_eq!((got.get("progress"), got["last_outcome"].clone(), queued(&state).await.len()), (None, json!({ "ended": "cancelled" }), 0));
            assert!(stage(&state, "eth", 2, at(4)).await.expect_err("no run").contains("`run_psyop_gather` comes first"));
            // A gather may begin again, and what was not delivered is gathered again.
            x.answer(200, answered(&[("1", "7", "a", 0), ("2", "7", "b", 0)], None));
            assert_eq!(gather(&state, "eth", HOUR, at(1000)).await.expect("gathered")["gathered"], json!(2));
            // Replacing the psyop scraps its run, and says so.
            assert_eq!(psyops::set(&state, "eth", staged(), at(1001)).await.expect("set")["scrapped"], json!(true));
            assert_eq!(psyops::get(&state, "eth").await.expect("a psyop").get("progress"), None);
        });
    }

    #[test]
    fn a_psyop_with_no_stage_delivers_at_its_gather_and_one_step_runs_at_a_time() {
        block_on(async {
            let Some((state, x)) = faked("run_bare").await else { return };
            psyops::set(&state, "t", psyop(json!({ "sources": [{ "type": "timeline", "max_posts": 10 }] })), at(0)).await.expect("set");
            // X is not set up: nothing is gathered, and no run is begun.
            assert!(gather(&state, "t", HOUR, at(0)).await.expect_err("not set up").contains("the psyop `t` gathered nothing: X is not set up"));
            let got = psyops::get(&state, "t").await.expect("a psyop");
            assert_eq!((got.get("progress"), got["last_outcome"]["ended"].clone(), got["last_outcome"]["step"].clone()), (None, json!("failed"), json!("gather")));
            assert!(stage(&state, "t", 1, at(0)).await.expect_err("no stage").contains("has no stage: its gather delivers"));
            // Rule 7.
            state.running.send_modify(|running| drop(running.insert("t".to_string(), Arc::new(Stop::default()))));
            assert!(gather(&state, "t", HOUR, at(0)).await.expect_err("in progress").contains("a step of the psyop `t` is in progress"));
            state.running.send_modify(HashMap::clear);
            // Rule 5: the gather is the last step.
            seed(&state, true, Some(at(172_800))).await;
            x.answer(200, answered(&[("1", "7", "a", 0)], None));
            assert_eq!(gather(&state, "t", HOUR, at(0)).await, Ok(json!({ "ended": "delivered", "gathered": 1, "passed": [], "queued": 1, "cost": 0.005, "in_queue": 1, "name": "t" })));
            assert_eq!(psyops::get(&state, "t").await.expect("a psyop").get("progress"), None);
            // It is let go of when it ends, however it ends.
            assert!(state.running.borrow().is_empty());
        });
    }

    #[test]
    fn a_gather_takes_the_most_it_could_cost_from_the_apps_balance_and_leaves_it_what_it_did_not_spend() {
        use crate::balance::tests::{has, set};
        block_on(async {
            let Some((state, x)) = faked("run_balance").await else { return };
            seed(&state, true, Some(at(172_800))).await;
            state.mode.send_replace(crate::gate::Mode::Idle);
            let _asks = state.asks_fake();
            psyops::set(&state, "t", psyop(json!({ "sources": [{ "type": "timeline", "max_posts": 60 }] })), at(0)).await.expect("set");
            psyops::set(&state, "fy", psyop(json!({ "sources": [{ "type": "for_you", "max_posts": 40 }] })), at(0)).await.expect("set");
            // It could cost 0.30, and the balance is 0.29: nothing is gathered, X is asked nothing, and nothing is held.
            set(&state, 290, at(0)).await;
            let why = gather(&state, "t", HOUR, at(1)).await.expect_err("short");
            assert!(why.contains("the psyop `t` gathered nothing: the X App's credit balance does not cover this: `run_psyop_gather` could cost 0.3 US dollars, and the balance is 0.29") && why.contains("`request_credits`"), "{why}");
            assert_eq!((x.count(), state.holds.held(), has(&state).await.mills), (0, 0, 290));
            // With 0.30 it is covered. It gives two posts, which cost 0.01, and the balance is left the rest.
            set(&state, 300, at(1)).await;
            x.answer(200, answered(&[("1", "7", "a", 0), ("2", "8", "b", 0)], None));
            assert_eq!(gather(&state, "t", HOUR, at(2)).await.expect("gathered")["cost"], json!(0.01));
            assert_eq!((has(&state).await.mills, state.holds.held()), (290, 0));
            // One that waits for a person has taken what it could cost, 0.20, while it waits.
            let waiting = {
                let state = Arc::clone(&state);
                tokio::spawn(async move { gather(&state, "fy", HOUR, at(3)).await })
            };
            while *state.mode.borrow() != crate::gate::Mode::Scroll {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            assert_eq!((has(&state).await.mills, state.holds.held()), (90, 200));
            // Cancelled, it is put back, though the gather never came to its end.
            cancel(&state, "fy", at(4)).await.expect("cancelled");
            assert!(waiting.await.expect("the gather").expect_err("cancelled").contains("the run was cancelled"));
            while has(&state).await.mills != 290 {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            assert_eq!(state.holds.held(), 0);
        });
    }

    #[test]
    fn a_gather_holds_the_most_it_could_cost_and_none_goes_past_the_quota() {
        block_on(async {
            let Some((state, x)) = faked("run_held").await else { return };
            seed(&state, true, Some(at(172_800))).await;
            state.mode.send_replace(crate::gate::Mode::Idle);
            let _asks = state.asks_fake();
            let timeline = |posts: u64| psyop(json!({ "sources": [{ "type": "timeline", "max_posts": posts }] }));
            for (name, it) in [("big", timeline(210)), ("mid", timeline(90)), ("small", timeline(60)), ("fy", psyop(json!({ "sources": [{ "type": "for_you", "max_posts": 120 }] })))] {
                psyops::set(&state, name, it, at(0)).await.expect("set");
            }
            // Rule 9: the quota is a dollar. One that could cost more is refused, and X is asked nothing.
            let why = gather(&state, "big", HOUR, at(0)).await.expect_err("past the quota");
            assert!(why.contains("the psyop `big` gathered nothing: the quota does not cover this: `run_psyop_gather` could cost 1.05 US dollars, and 1 is left of the 1"), "{why}");
            assert_eq!((x.count(), state.holds.held()), (0, 0));
            // Rules 9 and 10: one that waits for a person holds what it could cost, 0.60, while it waits.
            let waiting = {
                let state = Arc::clone(&state);
                tokio::spawn(async move { gather(&state, "fy", HOUR, at(1)).await })
            };
            while *state.mode.borrow() != crate::gate::Mode::Scroll {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            assert_eq!(state.holds.held(), 600);
            let status = crate::read::get_status(&state, at(2)).await.expect("the status");
            assert_eq!((status["left"].clone(), status["held"].clone()), (json!(1.0), json!(0.6)));
            // So another that could cost 0.45 is refused, though nothing is spent yet.
            let why = gather(&state, "mid", HOUR, at(2)).await.expect_err("held by another");
            assert!(why.contains("could cost 0.45 US dollars, and 0.4 is left of the 1") && why.contains("0.6 more is held for calls that run now"), "{why}");
            // And so is any other call that spends.
            let ready = credentials::ready(&state, at(2)).await.expect("ready");
            let paging = crate::read::Paging { count: 90, after: None, media: false, age: 900, hold: None };
            let why = crate::read::page(&state, &ready, "search_posts", crate::read::Posts::Search("a"), paging, at(2)).await.expect_err("held by another").to_string();
            assert!(why.contains("`search_posts` could cost 0.45 US dollars, and 0.4 is left of the 1") && why.contains("0.6 more is held"), "{why}");
            assert_eq!(x.count(), 0);
            // One that could cost 0.30 is covered, holds beside it, and lets go of what it did not spend.
            x.answer(200, answered(&[("1", "7", "a", 5)], None));
            let small = gather(&state, "small", HOUR, at(3)).await.expect("gathered");
            assert_eq!((small["cost"].clone(), small["queued"].clone(), state.holds.held()), (json!(0.005), json!(1), 600));
            // A cancel lets go of what the wait held.
            cancel(&state, "fy", at(4)).await.expect("cancelled");
            assert!(waiting.await.expect("the gather").expect_err("cancelled").contains("the run was cancelled"));
            assert_eq!(state.holds.held(), 0);
            x.answer(200, answered(&[("2", "7", "b", 5)], None));
            assert_eq!(gather(&state, "mid", HOUR, at(5)).await.expect("gathered")["queued"], json!(1));
            assert_eq!(state.holds.held(), 0);
        });
    }

    #[test]
    fn a_psyop_with_an_agent_it_may_not_ask_is_refused_until_it_is_edited() {
        block_on(async {
            let Some((state, x)) = faked("run_stranger").await else { return };
            seed(&state, true, Some(at(172_800))).await;
            let fake = state.decisions_fake();
            fake.structured_decision_agents.send_modify(|agents| agents.push(judge()));
            fake.decider.send_replace(Some(deciding(|_| 2, |_| 1.0)));
            psyops::set(&state, "eth", staged(), at(0)).await.expect("set");
            // Rule 11: it lost its tag. Nothing is read, held or kept of the gather.
            fake.structured_decision_agents.send_replace(Vec::new());
            let why = gather(&state, "eth", HOUR, at(0)).await.expect_err("a stranger");
            assert_eq!(why, r#"the psyop `eth` is not run: it names the agent {"template":"aa11","index":0}, which is not one of this tool's structured decision agents. Replace it with `set_psyop`, naming agents that `list_structured_decision_agents` answers"#);
            let got = psyops::get(&state, "eth").await.expect("a psyop");
            assert_eq!((x.count(), state.holds.held(), got.get("progress"), got.get("last_outcome"), got["running"].clone()), (0, 0, None, None, json!(false)));
            // It has it again: the psyop runs, and was not edited.
            fake.structured_decision_agents.send_replace(vec![judge()]);
            x.answer(200, answered(&[("1", "7", "a", 0), ("2", "7", "b", 0)], None));
            gather(&state, "eth", HOUR, at(1)).await.expect("gathered");
            // Lost between two steps: the stage asks nobody, and the run is kept.
            fake.structured_decision_agents.send_replace(Vec::new());
            let why = stage(&state, "eth", 1, at(2)).await.expect_err("a stranger");
            assert!(why.contains("Replace it with `set_psyop`") && why.contains("Its run is kept, and replacing the psyop scraps it"), "{why}");
            let got = psyops::get(&state, "eth").await.expect("a psyop");
            assert_eq!((fake.count(), got["progress"]["posts"].clone(), got.get("last_outcome")), (0, json!(2), None));
            // It could not be found out: that is said, and nothing of an edit.
            fake.unlisted.send_replace(Some("this tool is not authorized to list the agents that may be asked: ask Dana".to_string()));
            let why = stage(&state, "eth", 1, at(3)).await.expect_err("unlisted");
            assert_eq!(why, "the psyop `eth` is not run: whether the agents its stages name may be asked could not be checked: this tool is not authorized to list the agents that may be asked: ask Dana");
            fake.unlisted.send_replace(None);
            // Asked again, the same stage runs.
            fake.structured_decision_agents.send_replace(vec![judge()]);
            assert_eq!(stage(&state, "eth", 1, at(4)).await.expect("staged")["passed"], json!(2));
            // Or the psyop is edited, to name another: it runs, from its gather.
            let other = crate::decisions::StructuredDecisionAgent { template: "bb22".to_string(), ..judge() };
            fake.structured_decision_agents.send_replace(vec![other]);
            assert!(stage(&state, "eth", 2, at(5)).await.is_err());
            let edited: psyops::Psyop = serde_json::from_str(&serde_json::to_string(&staged()).expect("JSON").replace("aa11", "bb22")).expect("a psyop");
            assert_eq!(psyops::set(&state, "eth", edited, at(6)).await.expect("set")["scrapped"], json!(true));
            x.answer(200, answered(&[("1", "7", "a", 0), ("2", "7", "b", 0)], None));
            gather(&state, "eth", HOUR, at(1000)).await.expect("gathered");
            stage(&state, "eth", 1, at(1001)).await.expect("staged");
        });
    }

    #[test]
    fn an_agent_of_a_civilization_that_is_not_reached_is_not_called_a_stranger() {
        block_on(async {
            use crate::decisions::Unreached;
            let Some((state, _x)) = faked("run_unreached").await else { return };
            let fake = state.decisions_fake();
            let there = |route: &str| psyop(json!({ "sources": [{ "type": "timeline" }], "stages": [{ "structured_decisions": [{ "type": "rank", "weight": 1, "agent": { "template": "aa11", "index": 0, "relay": [route] }, "instructions": "Which?" }] }] }));
            let refused = async |route: &str| psyops::set(&state, "far", there(route), at(0)).await.expect_err("refused");
            fake.unreached.send_replace(vec![Unreached { route: Some("3xK9".to_string()), why: "the civilization 3xK9: it is away".to_string() }]);
            let why = refused("3xK9").await;
            assert!(why.contains("could not be checked: the civilization 3xK9: it is away") && !why.contains("not one of"), "{why}");
            // One of another civilization, which was asked, or is none of the template's, is one.
            assert!(refused("4yL8").await.contains("is not one of this tool's structured decision agents"));
            // Which civilizations there are is not known: it may be of any.
            fake.unreached.send_replace(vec![Unreached { route: None, why: "refused".to_string() }]);
            assert!(refused("4yL8").await.contains("could not be checked: refused"));
        });
    }

    #[test]
    fn two_steps_never_both_begin_and_one_let_go_leaves_no_mark() {
        block_on(async {
            let Some((state, _x)) = faked("run_marks").await else { return };
            for _ in 0..200 {
                let start = Arc::new(tokio::sync::Barrier::new(4));
                let steps: Vec<_> = (0..4)
                    .map(|_| {
                        let (state, start) = (Arc::clone(&state), Arc::clone(&start));
                        tokio::spawn(async move {
                            start.wait().await;
                            let running = begun(&state, "t");
                            // Held until all four have tried.
                            start.wait().await;
                            running.is_ok()
                        })
                    })
                    .collect();
                let mut began = 0;
                for step in steps {
                    began += usize::from(step.await.expect("a step"));
                }
                assert_eq!((began, state.running.borrow().len()), (1, 0));
            }
        });
    }
}
