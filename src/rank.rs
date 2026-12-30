//! A stage: its structured decisions score the posts it is given,
//! together, and it keeps those that pass.
//!
//! The rules:
//!
//! 1. **A stage with no structured decision asks nobody**, scores
//!    every post 1, and keeps their order.
//! 2. **A `score` asks its agent, of each post, which of `levels` it
//!    is**: one `score` question a post, `batch` posts a decision. A
//!    post's score is where the answer falls among the levels: 0 at
//!    the first, 1 at the last.
//! 3. **A `rank` asks its agent, of each pool of posts, which one**:
//!    one `choice` question a pool, whose options are the pool's
//!    posts. With no more posts than `pool`, there is one pool, and a
//!    post's score is the probability it was given.
//! 4. **With more, a `rank` runs `rounds` rounds.** The first pools
//!    the posts in the order they came; each later one sorts them by
//!    their score so far, best first, and pools neighbours. A post's
//!    score in a round is the probability it was given, times how
//!    many posts its pool had, divided by `pool`, so that an even
//!    split is `1 / pool` in every pool. Its score is the mean of its
//!    rounds.
//! 5. **An answer is checked**, since the civilization checks none: one
//!    that leaves a question out, or gives a number of probabilities
//!    that is not the number of levels, fails its structured
//!    decision.
//! 6. **What passes:** `output_threshold` keeps posts at or above a
//!    score, then `output_top` keeps the best few. Where anybody was
//!    asked, the posts are in the order of their scores, best first,
//!    and as they came where two are the same.
//! 7. **Each structured decision's scores are made shares**: divided
//!    by their total, so that they add up to 1 over the posts,
//!    whatever the decision asked and however many pools it had.
//!    Where the total is nothing, every post has an equal share.
//! 8. **A post's score is the mean of its shares, weighed by each
//!    decision's `weight`, and then divided by the highest**, so that
//!    the stage's best post is 1 however many posts there are.
//! 9. **Agents that differ are asked at once. One agent is asked its
//!    structured decisions one after another, in the order they are
//!    written**: the first is answered whole, every batch or round of
//!    it, before the second begins.
//! 10. **A structured decision that fails is left out**, and the
//!     stage says which and why: the others' weights make up the
//!     whole. **Where every one fails, the stage fails**, and nothing
//!     has come of it.

use std::collections::HashMap;

use base64::Engine as _;
use diverge_sdk::shared::containers::structured_decisions::{ChoiceOption, Question};
use rmcp::model::ContentBlock;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::psyops::{BATCH, DecisionType, POOL, ROUNDS, Stage, StructuredDecision, Top};
use crate::state::State;
use crate::x::model::Post;

/// A post, and the score a stage gave it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Scored {
    /// The post.
    pub post: Post,
    /// Its score, from 0 to 1.
    pub score: f64,
}

/// A structured decision that failed: rule 10.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Failed {
    /// Which of the stage's structured decisions, the first being 1.
    pub structured_decision: usize,
    /// Why.
    pub why: String,
}

/// What a stage came to.
#[derive(Debug, Clone, PartialEq)]
pub struct Staged {
    /// The posts that passed, best first: rule 6.
    pub passed: Vec<Scored>,
    /// The structured decisions that failed, and were left out: rule
    /// 10.
    pub failed: Vec<Failed>,
}

/// A count, as a number to reckon with.
fn real(count: usize) -> f64 {
    // Exact: a psyop has a few thousand posts at most.
    #[expect(clippy::cast_precision_loss, reason = "counts are far below 2^52")]
    let real = count as f64;
    real
}

/// What an agent is shown of a post, as its structured decision says
/// to show it.
async fn shown(state: &State, decision: &StructuredDecision, post: &Post) -> Vec<ContentBlock> {
    let mut text = String::new();
    if decision.post_id {
        text.push_str(&format!("Post {}, at {}\n", post.id, crate::deliver::address(&post.id)));
    }
    if decision.author {
        match (&post.author, &post.author_name) {
            (Some(handle), Some(name)) => text.push_str(&format!("@{handle} ({name}):\n")),
            (Some(handle), None) => text.push_str(&format!("@{handle}:\n")),
            _ => {}
        }
    }
    text.push_str(&post.text);
    if decision.metrics {
        text.push_str(&format!("\n[{} likes, {} reposts, {} replies, {} quotes, {} views]", post.likes, post.reposts, post.replies, post.quotes, post.views));
    }
    let mut blocks = vec![ContentBlock::text(text)];
    if decision.images {
        // A picture, and of a video its still. One that cannot be
        // fetched is left out: it may be gone from X.
        for media in &post.media {
            let Some(url) = (if media.r#type == "photo" { Some(&media.url) } else { media.preview.as_ref() }) else { continue };
            if let Ok((bytes, kind)) = state.x.fetch(url).await {
                blocks.push(ContentBlock::image(base64::engine::general_purpose::STANDARD.encode(&bytes), kind.filter(|kind| kind.starts_with("image/")).unwrap_or_else(|| "image/jpeg".to_string())));
            }
        }
    }
    blocks
}

/// The sizes of the pools `count` posts are put in, of `pool` each:
/// rule 4. No pool has one post alone, since nothing is chosen among
/// one: where one would, it joins the pool before it.
pub fn pools(count: usize, pool: usize) -> Vec<usize> {
    let mut sizes = vec![pool; count / pool];
    match (count % pool, sizes.last_mut()) {
        (0, _) => {}
        (1, Some(last)) => *last += 1,
        (rest, _) => sizes.push(rest),
    }
    sizes
}

/// The numbers under `name` in an answer.
fn numbers(answer: &Value, name: &str) -> Option<Vec<f64>> {
    answer.get(name)?.as_array()?.iter().map(Value::as_f64).collect()
}

/// Rule 2: the posts, each scored by which level it was said to be.
async fn levelled(state: &State, purpose: &str, decision: &StructuredDecision, posts: &[Post]) -> Result<Vec<Scored>, String> {
    let levels = decision.levels.clone().unwrap_or_default();
    let batch = usize::try_from(decision.batch.unwrap_or(BATCH)).unwrap_or(1).max(1);
    let mut scored = Vec::with_capacity(posts.len());
    for chunk in posts.chunks(batch) {
        let mut questions = Vec::with_capacity(chunk.len());
        for post in chunk {
            questions.push(Question::Score { id: post.id.clone(), instructions: shown(state, decision, post).await, levels: levels.iter().map(|level| vec![ContentBlock::text(level.clone())]).collect() });
        }
        let answers = state.decisions.decide(&state.client, purpose, &decision.agent, vec![ContentBlock::text(decision.instructions.clone())], questions).await?;
        for post in chunk {
            // Rule 5.
            let answer = answers.get(&post.id).ok_or_else(|| format!("the agent answered the decision and left out the post {}", post.id))?;
            let probabilities = numbers(answer, "probabilities").ok_or_else(|| format!("the agent's answer of the post {} is no score", post.id))?;
            if probabilities.len() != levels.len() {
                return Err(format!("the agent's answer of the post {} has {} probabilities, and there are {} levels", post.id, probabilities.len(), levels.len()));
            }
            // The level's place, weighed by its probability, as the civilization reckons it.
            let place = answer.get("score").and_then(Value::as_f64).unwrap_or_else(|| probabilities.iter().enumerate().map(|(place, probability)| real(place) * probability).sum());
            scored.push(Scored { post: post.clone(), score: (place / real(levels.len() - 1)).clamp(0.0, 1.0) });
        }
    }
    Ok(scored)
}

/// Rules 3 and 4: the posts, each scored by how it was chosen among
/// its pools.
async fn rank(state: &State, purpose: &str, decision: &StructuredDecision, posts: &[Post]) -> Result<Vec<Scored>, String> {
    let pool = usize::try_from(decision.pool.unwrap_or(POOL)).unwrap_or(2).max(2);
    // A post alone is chosen, whoever is asked.
    if posts.len() < 2 {
        return Ok(posts.iter().map(|post| Scored { post: post.clone(), score: 1.0 }).collect());
    }
    let rounds = if posts.len() <= pool { 1 } else { usize::try_from(decision.rounds.unwrap_or(ROUNDS)).unwrap_or(1).max(1) };
    // Every post, with the sum of its rounds' scores.
    let mut all: Vec<(Post, f64)> = posts.iter().map(|post| (post.clone(), 0.0)).collect();
    for round in 0..rounds {
        // Rule 4: like meets like.
        if round > 0 {
            all.sort_by(|a, b| b.1.total_cmp(&a.1));
        }
        let sizes = pools(all.len(), pool);
        let mut questions = Vec::with_capacity(sizes.len());
        let mut start = 0;
        for (index, size) in sizes.iter().enumerate() {
            let mut options = Vec::with_capacity(*size);
            for (post, _) in &all[start..start + size] {
                options.push(ChoiceOption { value: post.id.clone(), description: Some(shown(state, decision, post).await) });
            }
            questions.push(Question::Choice { id: index.to_string(), instructions: vec![ContentBlock::text("Which one?")], options });
            start += size;
        }
        let answers = state.decisions.decide(&state.client, purpose, &decision.agent, vec![ContentBlock::text(decision.instructions.clone())], questions).await?;
        let mut start = 0;
        for (index, size) in sizes.iter().enumerate() {
            // Rule 5.
            let chosen = answers.get(&index.to_string()).and_then(|answer| answer.get("probabilities")).and_then(Value::as_object).ok_or_else(|| format!("the agent answered the decision and left out pool {index}, or answered it with no choice"))?;
            // A single pool is scored as it was chosen; several are scaled alike.
            let scale = if sizes.len() == 1 { 1.0 } else { real(*size) / real(pool) };
            for (post, sum) in &mut all[start..start + size] {
                *sum += chosen.get(&post.id).and_then(Value::as_f64).unwrap_or(0.0) * scale;
            }
            start += size;
        }
    }
    Ok(all.into_iter().map(|(post, sum)| Scored { post, score: (sum / real(rounds)).clamp(0.0, 1.0) }).collect())
}

/// What of `scored` passes: rule 6.
pub fn passing(mut scored: Vec<Scored>, threshold: Option<f64>, top: Option<Top>) -> Vec<Scored> {
    if let Some(threshold) = threshold {
        scored.retain(|scored| scored.score >= threshold);
    }
    let keep = match top {
        None => scored.len(),
        Some(Top::Fixed { value }) => usize::try_from(value).unwrap_or(usize::MAX),
        // Rounded up, and never past what there is.
        #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a share of a count, at most the count")]
        Some(Top::Fraction { value }) => (real(scored.len()) * value).ceil() as usize,
    };
    scored.truncate(keep);
    scored
}

/// What one structured decision scored each post, by the post's id.
type Scores = HashMap<String, f64>;

/// One structured decision's scores of `posts`, by post: rules 2 to 5.
async fn decided(state: &State, purpose: &str, decision: &StructuredDecision, posts: &[Post]) -> Result<Scores, String> {
    let scored = match decision.r#type {
        DecisionType::Score => levelled(state, purpose, decision, posts).await?,
        DecisionType::Rank => rank(state, purpose, decision, posts).await?,
    };
    Ok(scored.into_iter().map(|scored| (scored.post.id, scored.score)).collect())
}

/// The score of each of `posts`, in their order, from what each
/// structured decision that answered scored them and its weight:
/// rules 7 and 8. `answered` is never empty.
pub fn combined(posts: &[Post], answered: &[(f64, Scores)]) -> Vec<f64> {
    let mut scores = vec![0.0; posts.len()];
    let weights: f64 = answered.iter().map(|(weight, _)| weight).sum();
    for (weight, scored) in answered {
        let of = |post: &Post| scored.get(&post.id).copied().unwrap_or(0.0).max(0.0);
        // Rule 7.
        let total: f64 = posts.iter().map(of).sum();
        for (score, post) in scores.iter_mut().zip(posts) {
            let share = if total > 0.0 { of(post) / total } else { 1.0 / real(posts.len()) };
            *score += share * weight / weights;
        }
    }
    // Rule 8: every decision's shares add up to 1, so the highest is more than nothing.
    let highest = scores.iter().copied().fold(0.0, f64::max);
    if highest > 0.0 {
        for score in &mut scores {
            *score = (*score / highest).clamp(0.0, 1.0);
        }
    }
    scores
}

/// Run a stage on `posts`: rules 1 to 10. `purpose` is which it is, as
/// [`purpose`](crate::decisions::purpose) writes it.
pub async fn stage(state: &State, purpose: &str, stage: &Stage, posts: Vec<Post>) -> Result<Staged, String> {
    let decisions = &stage.structured_decisions;
    // Rule 1.
    if decisions.is_empty() || posts.is_empty() {
        return Ok(Staged { passed: passing(posts.into_iter().map(|post| Scored { post, score: 1.0 }).collect(), stage.output_threshold, stage.output_top), failed: Vec::new() });
    }
    // Rule 9: the decisions of each agent, in the order written.
    let mut agents: Vec<(String, Vec<usize>)> = Vec::new();
    for (place, decision) in decisions.iter().enumerate() {
        let agent = serde_json::to_string(&decision.agent).unwrap_or_default();
        match agents.iter_mut().find(|(known, _)| *known == agent) {
            Some((_, theirs)) => theirs.push(place),
            None => agents.push((agent, vec![place])),
        }
    }
    let posts_of = &posts;
    let asked = agents.iter().map(|(_, theirs)| async move {
        let mut answers = Vec::with_capacity(theirs.len());
        for place in theirs {
            answers.push((*place, decided(state, purpose, &decisions[*place], posts_of).await));
        }
        answers
    });
    let mut answers: Vec<(usize, Result<Scores, String>)> = futures_util::future::join_all(asked).await.into_iter().flatten().collect();
    answers.sort_by_key(|(place, _)| *place);
    // Rule 10.
    let (mut answered, mut failed) = (Vec::new(), Vec::new());
    for (place, answer) in answers {
        match answer {
            Ok(scored) => answered.push((decisions[place].weight, scored)),
            Err(why) => failed.push(Failed { structured_decision: place + 1, why }),
        }
    }
    if answered.is_empty() {
        let whys: Vec<String> = failed.iter().map(|failed| format!("structured decision {}: {}", failed.structured_decision, failed.why)).collect();
        return Err(match decisions.len() {
            1 => failed.into_iter().next().map(|failed| failed.why).unwrap_or_default(),
            all => format!("every one of its {all} structured decisions failed. {}", whys.join(". ")),
        });
    }
    let scores = combined(&posts, &answered);
    let mut scored: Vec<Scored> = posts.into_iter().zip(scores).map(|(post, score)| Scored { post, score }).collect();
    // Rule 6: best first, and as they came where scores are the same.
    scored.sort_by(|a, b| b.score.total_cmp(&a.score));
    Ok(Staged { passed: passing(scored, stage.output_threshold, stage.output_top), failed })
}

/// How a test's agent answers: every `score` question with all its
/// weight on the level `level` gives the question's post, and every
/// `choice` question with `weight` of each option, shared out.
#[cfg(test)]
pub fn deciding(level: impl Fn(&str) -> usize + Send + Sync + 'static, weight: impl Fn(&str) -> f64 + Send + Sync + 'static) -> crate::decisions::fake::Decider {
    use serde_json::json;
    std::sync::Arc::new(move |questions: &[Question]| {
        let mut answers = crate::decisions::Answers::new();
        for question in questions {
            match question {
                Question::Score { id, levels, .. } => {
                    let at = level(id).min(levels.len() - 1);
                    let probabilities: Vec<f64> = (0..levels.len()).map(|place| if place == at { 1.0 } else { 0.0 }).collect();
                    answers.insert(id.clone(), json!({ "score": real(at), "probabilities": probabilities }));
                }
                Question::Choice { id, options, .. } => {
                    let total: f64 = options.iter().map(|option| weight(&option.value)).sum();
                    let probabilities: serde_json::Map<String, Value> = options.iter().map(|option| (option.value.clone(), json!(weight(&option.value) / total))).collect();
                    answers.insert(id.clone(), json!({ "choice": "", "probabilities": probabilities }));
                }
                Question::Noul { id, .. } => {
                    answers.insert(id.clone(), json!({ "noul": 0.5 }));
                }
            }
        }
        Ok(answers)
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::state::{block_on, faked};

    fn posts(ids: &[&str]) -> Vec<Post> {
        ids.iter().map(|id| serde_json::from_value(json!({ "id": id, "text": format!("post {id}"), "author": "bob", "author_name": "Bob", "likes": 3 })).expect("a post")).collect()
    }

    fn a(value: Value) -> Stage {
        serde_json::from_value(value).expect("a stage")
    }

    /// A structured decision of the weight 1 that asks the agent
    /// `aa11`, and differs from that by `with`.
    fn asking(with: Value) -> Value {
        let mut decision = json!({ "weight": 1, "agent": { "template": "aa11", "index": 0 }, "instructions": "How good?" });
        decision.as_object_mut().expect("an object").extend(with.as_object().expect("an object").clone());
        decision
    }

    /// A stage of one structured decision.
    fn one(with: Value) -> Stage {
        a(json!({ "structured_decisions": [asking(with)] }))
    }

    fn ids(scored: &[Scored]) -> Vec<(&str, f64)> {
        scored.iter().map(|scored| (scored.post.id.as_str(), (scored.score * 1000.0).round() / 1000.0)).collect()
    }

    /// The prompts of the decisions put so far, in order.
    fn prompts(fake: &crate::decisions::fake::Fake) -> Vec<String> {
        fake.put.borrow().iter().map(|put| put.1[0].as_text().expect("text").text.clone()).collect()
    }

    /// An agent that answers as `inner` does, and refuses a decision
    /// one of whose levels is `boom`.
    fn refusing(inner: crate::decisions::fake::Decider) -> crate::decisions::fake::Decider {
        std::sync::Arc::new(move |questions: &[Question]| {
            let boom = questions.iter().any(|question| matches!(question, Question::Score { levels, .. } if levels.iter().any(|level| level[0].as_text().is_some_and(|text| text.text == "boom"))));
            if boom { Err("the agent would not answer".to_string()) } else { inner(questions) }
        })
    }

    /// Run a stage of the psyop `t`.
    async fn stage(state: &State, stage: &Stage, posts: Vec<Post>) -> Result<Staged, String> {
        super::stage(state, "the psyop `t`, stage 1", stage, posts).await
    }

    #[test]
    fn posts_are_pooled_with_none_alone() {
        assert_eq!((pools(10, 10), pools(20, 10), pools(25, 10), pools(3, 10)), (vec![10], vec![10, 10], vec![10, 10, 5], vec![3]));
        // Rule 4: a post alone joins the pool before it.
        assert_eq!((pools(21, 10), pools(11, 10), pools(5, 2), pools(1, 10)), (vec![10, 11], vec![11], vec![2, 3], vec![1]));
    }

    #[test]
    fn what_passes_is_at_the_threshold_and_among_the_best() {
        let scored: Vec<Scored> = posts(&["a", "b", "c", "d", "e"]).into_iter().zip([0.9, 0.7, 0.5, 0.3, 0.1]).map(|(post, score)| Scored { post, score }).collect();
        let kept = |threshold, top| passing(scored.clone(), threshold, top).len();
        assert_eq!((kept(None, None), kept(Some(0.5), None), kept(Some(0.95), None)), (5, 3, 0));
        assert_eq!((kept(None, Some(Top::Fixed { value: 2 })), kept(None, Some(Top::Fixed { value: 9 }))), (2, 5));
        // A share is rounded up, and comes after the threshold.
        assert_eq!((kept(None, Some(Top::Fraction { value: 0.5 })), kept(None, Some(Top::Fraction { value: 1.0 })), kept(Some(0.5), Some(Top::Fraction { value: 0.5 }))), (3, 5, 2));
    }

    #[test]
    fn scores_are_made_shares_weighed_and_set_against_the_best() {
        let posts = posts(&["a", "b", "c"]);
        let of = |scores: [f64; 3]| -> HashMap<String, f64> { ["a", "b", "c"].iter().map(ToString::to_string).zip(scores).collect() };
        let rounded = |scores: Vec<f64>| scores.into_iter().map(|score| (score * 1000.0).round() / 1000.0).collect::<Vec<_>>();
        // Rule 7: shares of the total, whatever the total is: a rank of three pools adds up to 3.
        assert_eq!(rounded(combined(&posts, &[(1.0, of([0.3, 0.9, 1.8]))])), [0.167, 0.5, 1.0]);
        assert_eq!(rounded(combined(&posts, &[(1.0, of([0.1, 0.3, 0.6]))])), [0.167, 0.5, 1.0]);
        // Rule 8: of the weights 2 and 1. `a` has (2 x 0.2 + 1 x 1) / 3, `b` 0.4 / 3 and `c` 1.2 / 3; the best is 1.
        let two = [(2.0, of([0.2, 0.2, 0.6])), (1.0, of([1.0, 0.0, 0.0]))];
        assert_eq!(rounded(combined(&posts, &two)), [1.0, 0.286, 0.857]);
        // Only the proportions between weights count.
        assert_eq!(combined(&posts, &[(4.0, of([0.2, 0.2, 0.6])), (2.0, of([1.0, 0.0, 0.0]))]), combined(&posts, &two));
        // Rule 7: a decision that scored every post nothing, or every post alike, says nothing of their order.
        assert_eq!(rounded(combined(&posts, &[(1.0, of([0.0, 0.0, 0.0]))])), [1.0, 1.0, 1.0]);
        assert_eq!(rounded(combined(&posts, &[(1.0, of([0.4, 0.4, 0.4]))])), [1.0, 1.0, 1.0]);
        for nothing in [of([0.0, 0.0, 0.0]), of([0.7, 0.7, 0.7])] {
            let beside = rounded(combined(&posts, &[(1.0, of([0.1, 0.3, 0.6])), (5.0, nothing)]));
            assert!(beside[0] < beside[1] && beside[1] < beside[2] && beside[2] == 1.0, "{beside:?}");
        }
        // Scores that barely differ stay nearly alike: nothing is stretched.
        assert_eq!(rounded(combined(&posts, &[(1.0, of([0.50, 0.51, 0.52]))])), [0.962, 0.981, 1.0]);
        // The best is 1 however many posts there are.
        let many: Vec<Post> = (0..200).map(|id| serde_json::from_value(json!({ "id": id.to_string(), "text": "t" })).expect("a post")).collect();
        let scored: HashMap<String, f64> = (0..200).map(|id| (id.to_string(), f64::from(id + 1) / 200.0)).collect();
        let all = combined(&many, &[(1.0, scored)]);
        assert_eq!((all[199], all.iter().all(|score| (0.0..=1.0).contains(score))), (1.0, true));
    }

    #[test]
    fn a_stage_scores_its_posts_and_keeps_what_passes() {
        block_on(async {
            let Some((state, _x)) = faked("rank").await else { return };
            let fake = state.decisions_fake();
            // Rule 1: a stage with no structured decision.
            let bare = stage(&state, &a(json!({ "output_top": { "type": "fixed", "value": 2 } })), posts(&["a", "b", "c"])).await.expect("staged");
            assert_eq!((ids(&bare.passed), bare.failed.len(), fake.count()), (vec![("a", 1.0), ("b", 1.0)], 0, 0));
            // Rule 2: `a` is the first of four levels, `b` the last, `c` the third; two posts a decision.
            fake.decider.send_replace(Some(deciding(|id| match id { "a" => 0, "b" => 3, _ => 2 }, |_| 1.0)));
            let mut scoring = one(json!({ "type": "score", "levels": ["bad", "fair", "good", "great"], "batch": 2, "author": true, "metrics": true }));
            scoring.output_threshold = Some(0.5);
            let given = stage(&state, &scoring, posts(&["a", "b", "c"])).await.expect("staged");
            // Rule 8: the best is 1, and `c`, two thirds of the way up the levels, is two thirds of the best.
            assert_eq!(ids(&given.passed), [("b", 1.0), ("c", 0.667)]);
            let put = fake.put.borrow().clone();
            assert_eq!((put.len(), put[0].2.len(), put[1].2.len()), (2, 2, 1));
            assert_eq!((serde_json::to_value(&put[0].0).expect("JSON"), put[0].1[0].as_text().expect("text").text.as_str()), (json!({ "template": "aa11", "index": 0 }), "How good?"));
            let Question::Score { id, instructions, levels } = &put[0].2[0] else { panic!("a score") };
            assert_eq!((id.as_str(), instructions[0].as_text().expect("text").text.as_str(), levels.len()), ("a", "@bob (Bob):\npost a\n[3 likes, 0 reposts, 0 replies, 0 quotes, 0 views]", 4));
            // With `post_id`, a post begins with its id and where it is at X; a post whose author was not read is shown without one.
            let mut unsigned = posts(&["77"]);
            unsigned[0].author = None;
            stage(&state, &one(json!({ "type": "score", "levels": ["bad", "good"], "post_id": true, "author": true })), unsigned).await.expect("staged");
            let last = fake.put.borrow().last().expect("a decision").2.clone();
            let Question::Score { instructions, .. } = &last[0] else { panic!("a score") };
            assert_eq!(instructions[0].as_text().expect("text").text.as_str(), "Post 77, at https://x.com/i/web/status/77\npost 77");
            // Rule 3: one pool, each post as it was chosen, 1, 2 and 3 parts of 6: a third, two thirds and all of the best's.
            fake.decider.send_replace(Some(deciding(|_| 0, |id| match id { "a" => 1.0, "b" => 2.0, _ => 3.0 })));
            let mut rank = one(json!({ "type": "rank", "instructions": "Which?" }));
            rank.output_top = Some(Top::Fixed { value: 2 });
            let ranked = stage(&state, &rank, posts(&["a", "b", "c"])).await.expect("staged");
            assert_eq!(ids(&ranked.passed), [("c", 1.0), ("b", 0.667)]);
            let last = fake.put.borrow().last().expect("a decision").2.clone();
            let Question::Choice { options, .. } = &last[0] else { panic!("a choice") };
            assert_eq!((last.len(), options.iter().map(|option| option.value.as_str()).collect::<Vec<_>>(), options[0].description.as_ref().expect("the post")[0].as_text().expect("text").text.as_str()), (1, vec!["a", "b", "c"], "post a"));
            // A post alone is chosen, and nobody is asked; and of no posts, nobody is asked anything.
            let before = fake.count();
            assert_eq!((ids(&stage(&state, &rank, posts(&["a"])).await.expect("staged").passed), fake.count()), (vec![("a", 1.0)], before));
            assert_eq!((stage(&state, &scoring, Vec::new()).await.expect("staged").passed.len(), fake.count()), (0, before));
        });
    }

    #[test]
    fn the_structured_decisions_of_a_stage_are_weighed_together() {
        block_on(async {
            let Some((state, _x)) = faked("rank_wide").await else { return };
            let fake = state.decisions_fake();
            // The score puts `a` at the first of four levels, `b` at the last and `c` at the third: shares 0, 0.6 and 0.4.
            // The rank gives `a` three parts of five, and `b` and `c` one each: shares 0.6, 0.2 and 0.2.
            fake.decider.send_replace(Some(deciding(|id| match id { "a" => 0, "b" => 3, _ => 2 }, |id| if id == "a" { 3.0 } else { 1.0 })));
            let wide = a(json!({ "structured_decisions": [
                asking(json!({ "type": "score", "weight": 2, "instructions": "How good?", "levels": ["bad", "fair", "good", "great"] })),
                asking(json!({ "type": "rank", "weight": 1, "agent": { "template": "bb22", "index": 3 }, "instructions": "Which?" }))
            ] }));
            let staged = stage(&state, &wide, posts(&["a", "b", "c"])).await.expect("staged");
            // Rule 8: `a` has (2 x 0 + 0.6) / 3, `b` (2 x 0.6 + 0.2) / 3 and `c` (2 x 0.4 + 0.2) / 3; `b` is the best, and is 1.
            assert_eq!((ids(&staged.passed), staged.failed.len()), (vec![("b", 1.0), ("c", 0.714), ("a", 0.429)], 0));
            // Rule 9: agents that differ are both asked.
            let asked: Vec<Value> = fake.put.borrow().iter().map(|put| serde_json::to_value(&put.0).expect("JSON")).collect();
            assert!(asked.len() == 2 && asked.contains(&json!({ "template": "aa11", "index": 0 })) && asked.contains(&json!({ "template": "bb22", "index": 3 })), "{asked:?}");
            // With the weights the other way, the rank's choice is the best.
            let other = a(json!({ "structured_decisions": [
                asking(json!({ "type": "score", "weight": 1, "levels": ["bad", "fair", "good", "great"] })),
                asking(json!({ "type": "rank", "weight": 9, "agent": { "template": "bb22", "index": 3 }, "instructions": "Which?" }))
            ] }));
            assert_eq!(stage(&state, &other, posts(&["a", "b", "c"])).await.expect("staged").passed[0].post.id, "a");
        });
    }

    #[test]
    fn one_agent_is_asked_its_decisions_in_the_order_written() {
        block_on(async {
            let Some((state, _x)) = faked("rank_order").await else { return };
            let fake = state.decisions_fake();
            fake.decider.send_replace(Some(deciding(|_| 1, |_| 1.0)));
            let levels = json!(["bad", "good"]);
            // Rule 9: three of one agent, one post a decision, and one of another between them.
            let it = a(json!({ "structured_decisions": [
                asking(json!({ "type": "score", "instructions": "first", "levels": levels, "batch": 1 })),
                asking(json!({ "type": "score", "instructions": "elsewhere", "levels": levels, "agent": { "template": "bb22", "index": 0 } })),
                asking(json!({ "type": "rank", "instructions": "second" })),
                asking(json!({ "type": "score", "instructions": "third", "levels": levels, "batch": 1 }))
            ] }));
            for _ in 0..5 {
                fake.put.send_modify(Vec::clear);
                stage(&state, &it, posts(&["a", "b"])).await.expect("staged");
                let theirs: Vec<String> = prompts(&fake).into_iter().filter(|prompt| prompt != "elsewhere").collect();
                // The first is answered whole, both its batches, before the second begins.
                assert_eq!(theirs, ["first", "first", "second", "third", "third"]);
                assert_eq!(prompts(&fake).iter().filter(|prompt| *prompt == "elsewhere").count(), 1);
            }
        });
    }

    #[test]
    fn a_structured_decision_that_fails_is_left_out_and_all_failing_fails_the_stage() {
        block_on(async {
            let Some((state, _x)) = faked("rank_failed").await else { return };
            let fake = state.decisions_fake();
            fake.decider.send_replace(Some(refusing(deciding(|id| usize::from(id == "b"), |_| 1.0))));
            let good = || asking(json!({ "type": "score", "weight": 1, "levels": ["bad", "good"] }));
            let bad = |weight: u64| asking(json!({ "type": "score", "weight": weight, "instructions": "Explode?", "levels": ["boom", "calm"], "agent": { "template": "bb22", "index": 0 } }));
            // Rule 10: the second fails. The first decides alone, whatever the second's weight was.
            let staged = stage(&state, &a(json!({ "structured_decisions": [good(), bad(50)] })), posts(&["a", "b"])).await.expect("staged");
            assert_eq!(ids(&staged.passed), [("b", 1.0), ("a", 0.0)]);
            assert_eq!(staged.failed, [Failed { structured_decision: 2, why: "the agent would not answer".to_string() }]);
            // The place is the decision's own, whichever failed.
            let staged = stage(&state, &a(json!({ "structured_decisions": [bad(1), good(), bad(1)] })), posts(&["a", "b"])).await.expect("staged");
            assert_eq!((ids(&staged.passed), staged.failed.iter().map(|failed| failed.structured_decision).collect::<Vec<_>>()), (vec![("b", 1.0), ("a", 0.0)], vec![1, 3]));
            // Every one fails: the stage does, and says why each did.
            let why = stage(&state, &a(json!({ "structured_decisions": [bad(1), bad(2)] })), posts(&["a", "b"])).await.expect_err("all failed");
            assert_eq!(why, "every one of its 2 structured decisions failed. structured decision 1: the agent would not answer. structured decision 2: the agent would not answer");
            // One alone that fails says its own reason.
            assert_eq!(stage(&state, &a(json!({ "structured_decisions": [bad(1)] })), posts(&["a", "b"])).await.expect_err("failed"), "the agent would not answer");
        });
    }

    #[test]
    fn more_posts_than_a_pool_are_ranked_over_rounds() {
        block_on(async {
            let Some((state, _x)) = faked("rank_rounds").await else { return };
            let fake = state.decisions_fake();
            // Five posts, pools of two, two rounds; `e` is worth the most and `a` the least.
            let worth = |id: &str| match id { "a" => 1.0, "b" => 2.0, "c" => 3.0, "d" => 4.0, _ => 6.0 };
            fake.decider.send_replace(Some(deciding(|_| 0, worth)));
            let rank = one(json!({ "type": "rank", "instructions": "Which?", "pool": 2, "rounds": 2 }));
            let ranked = stage(&state, &rank, posts(&["a", "b", "c", "d", "e"])).await.expect("staged").passed;
            let put = fake.put.borrow().clone();
            let pooled = |round: usize| put[round].2.iter().map(|question| match question { Question::Choice { options, .. } => options.iter().map(|option| option.value.as_str()).collect::<Vec<_>>().join(""), _ => String::new() }).collect::<Vec<_>>();
            // Rule 4: as they came, with none alone. `a` has 1/3 and `b` 2/3; of the
            // three, scaled by 3/2, `c` has 0.35, `d` 0.46 and `e` 0.69.
            assert_eq!((put.len(), pooled(0)), (2, vec!["ab".to_string(), "cde".to_string()]));
            // Then by score so far, so that like meets like.
            assert_eq!(pooled(1), ["eb", "dca"]);
            assert_eq!(ranked.iter().map(|scored| scored.post.id.as_str()).collect::<Vec<_>>(), ["e", "d", "b", "c", "a"]);
            // Rule 8: the best is 1.
            assert!(ranked[0].score == 1.0 && ranked.iter().all(|scored| (0.0..=1.0).contains(&scored.score)));
        });
    }

    #[test]
    fn an_answer_that_is_not_whole_fails_its_structured_decision() {
        block_on(async {
            let Some((state, _x)) = faked("rank_fail").await else { return };
            let fake = state.decisions_fake();
            let scoring = one(json!({ "type": "score", "levels": ["bad", "good"] }));
            let rank = one(json!({ "type": "rank", "instructions": "Which?" }));
            // Rule 5, and an agent that cannot be asked.
            assert!(stage(&state, &scoring, posts(&["a"])).await.expect_err("no decider").contains("answers no structured decisions"));
            let answering = |answers: Value| -> crate::decisions::fake::Decider { std::sync::Arc::new(move |_: &[Question]| Ok(serde_json::from_value(answers.clone()).expect("answers"))) };
            fake.decider.send_replace(Some(answering(json!({ "a": { "score": 1.0, "probabilities": [0.0, 1.0] } }))));
            assert!(stage(&state, &scoring, posts(&["a", "b"])).await.expect_err("left out").contains("left out the post b"));
            fake.decider.send_replace(Some(answering(json!({ "a": { "score": 1.0, "probabilities": [0.0, 0.5, 0.5] } }))));
            assert!(stage(&state, &scoring, posts(&["a"])).await.expect_err("too many").contains("3 probabilities, and there are 2 levels"));
            fake.decider.send_replace(Some(answering(json!({ "a": { "noul": 0.5 } }))));
            assert!(stage(&state, &scoring, posts(&["a"])).await.expect_err("no score").contains("is no score"));
            assert!(stage(&state, &rank, posts(&["a", "b"])).await.expect_err("no pool").contains("left out pool 0"));
            // A score the log did not reckon is reckoned here: 0.75 and 0.5, so the second is two thirds of the best.
            fake.decider.send_replace(Some(answering(json!({ "a": { "probabilities": [0.25, 0.75] }, "b": { "probabilities": [0.5, 0.5] } }))));
            assert_eq!(ids(&stage(&state, &scoring, posts(&["a", "b"])).await.expect("staged").passed), [("a", 1.0), ("b", 0.667)]);
        });
    }
}
