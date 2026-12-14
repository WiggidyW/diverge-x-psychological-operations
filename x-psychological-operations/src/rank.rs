//! A stage: it scores the posts it is given, from 0 to 1, and keeps
//! those that pass.
//!
//! The rules:
//!
//! 1. **`bare` asks nobody**, scores every post 1, and keeps their
//!    order.
//! 2. **`score` asks its agent, of each post, which of `levels` it
//!    is**: one `score` question a post, `batch` posts a decision. A
//!    post's score is where the answer falls among the levels: 0 at
//!    the first, 1 at the last.
//! 3. **`rank` asks its agent, of each pool of posts, which one**: one
//!    `choice` question a pool, whose options are the pool's posts.
//!    With no more posts than `pool`, there is one pool, and a post's
//!    score is the probability it was given.
//! 4. **With more, `rank` runs `rounds` rounds.** The first pools the
//!    posts in the order they came; each later one sorts them by
//!    their score so far, best first, and pools neighbours. A post's
//!    score in a round is the probability it was given, times how
//!    many posts its pool had, divided by `pool`, so that an even
//!    split is `1 / pool` in every pool. Its score is the mean of its
//!    rounds.
//! 5. **An answer is checked**, since the daemon checks none: one
//!    that leaves a question out, or gives a number of probabilities
//!    that is not the number of levels, fails the stage.
//! 6. **What passes:** `output_threshold` keeps posts at or above a
//!    score, then `output_top` keeps the best few. After `score` and
//!    `rank` the posts are in the order of their scores, best first.

use base64::Engine as _;
use crate::decisions::Whom;
use diverge_sdk::shared::containers::structured_decisions::{ChoiceOption, Question};
use rmcp::model::ContentBlock;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::psyops::{BATCH, POOL, ROUNDS, Stage, StageType, Top};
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

/// A count, as a number to reckon with.
fn real(count: usize) -> f64 {
    // Exact: a psyop has a few thousand posts at most.
    #[expect(clippy::cast_precision_loss, reason = "counts are far below 2^52")]
    let real = count as f64;
    real
}

/// What an agent is shown of a post, as a stage says to show it.
async fn shown(state: &State, stage: &Stage, post: &Post) -> Vec<ContentBlock> {
    let mut text = String::new();
    if stage.post_id {
        text.push_str(&format!("Post {}, at {}\n", post.id, crate::deliver::address(&post.id)));
    }
    if stage.author {
        match (&post.author, &post.author_name) {
            (Some(handle), Some(name)) => text.push_str(&format!("@{handle} ({name}):\n")),
            (Some(handle), None) => text.push_str(&format!("@{handle}:\n")),
            _ => {}
        }
    }
    text.push_str(&post.text);
    if stage.metrics {
        text.push_str(&format!("\n[{} likes, {} reposts, {} replies, {} quotes, {} views]", post.likes, post.reposts, post.replies, post.quotes, post.views));
    }
    let mut blocks = vec![ContentBlock::text(text)];
    if stage.images {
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
async fn levelled(state: &State, stage: &Stage, agent: &Whom, posts: Vec<Post>) -> Result<Vec<Scored>, String> {
    let levels = stage.levels.clone().unwrap_or_default();
    let batch = usize::try_from(stage.batch.unwrap_or(BATCH)).unwrap_or(1).max(1);
    let prompt = stage.instructions.clone().unwrap_or_default();
    let mut scored = Vec::with_capacity(posts.len());
    for chunk in posts.chunks(batch) {
        let mut questions = Vec::with_capacity(chunk.len());
        for post in chunk {
            questions.push(Question::Score { id: post.id.clone(), instructions: shown(state, stage, post).await, levels: levels.iter().map(|level| vec![ContentBlock::text(level.clone())]).collect() });
        }
        let answers = state.decisions.decide(&state.client, agent, vec![ContentBlock::text(prompt.clone())], questions).await?;
        for post in chunk {
            // Rule 5.
            let answer = answers.get(&post.id).ok_or_else(|| format!("the agent answered the decision and left out the post {}", post.id))?;
            let probabilities = numbers(answer, "probabilities").ok_or_else(|| format!("the agent's answer of the post {} is no score", post.id))?;
            if probabilities.len() != levels.len() {
                return Err(format!("the agent's answer of the post {} has {} probabilities, and there are {} levels", post.id, probabilities.len(), levels.len()));
            }
            // The level's place, weighed by its probability, as the daemon reckons it.
            let place = answer.get("score").and_then(Value::as_f64).unwrap_or_else(|| probabilities.iter().enumerate().map(|(place, probability)| real(place) * probability).sum());
            scored.push(Scored { post: post.clone(), score: (place / real(levels.len() - 1)).clamp(0.0, 1.0) });
        }
    }
    Ok(scored)
}

/// Rules 3 and 4: the posts, each scored by how it was chosen among
/// its pools.
async fn rank(state: &State, stage: &Stage, agent: &Whom, posts: Vec<Post>) -> Result<Vec<Scored>, String> {
    let pool = usize::try_from(stage.pool.unwrap_or(POOL)).unwrap_or(2).max(2);
    let prompt = stage.instructions.clone().unwrap_or_default();
    // A post alone is chosen, whoever is asked.
    if posts.len() < 2 {
        return Ok(posts.into_iter().map(|post| Scored { post, score: 1.0 }).collect());
    }
    let rounds = if posts.len() <= pool { 1 } else { usize::try_from(stage.rounds.unwrap_or(ROUNDS)).unwrap_or(1).max(1) };
    // Every post, with the sum of its rounds' scores.
    let mut all: Vec<(Post, f64)> = posts.into_iter().map(|post| (post, 0.0)).collect();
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
                options.push(ChoiceOption { value: post.id.clone(), description: Some(shown(state, stage, post).await) });
            }
            questions.push(Question::Choice { id: index.to_string(), instructions: vec![ContentBlock::text("Which one?")], options });
            start += size;
        }
        let answers = state.decisions.decide(&state.client, agent, vec![ContentBlock::text(prompt.clone())], questions).await?;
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

/// Run a stage on `posts`: rules 1 to 6.
pub async fn stage(state: &State, stage: &Stage, posts: Vec<Post>) -> Result<Vec<Scored>, String> {
    let mut scored = match (stage.r#type, &stage.agent) {
        (StageType::Score, Some(agent)) => levelled(state, stage, agent, posts).await?,
        (StageType::Rank, Some(agent)) => rank(state, stage, agent, posts).await?,
        // Rule 1.
        _ => return Ok(passing(posts.into_iter().map(|post| Scored { post, score: 1.0 }).collect(), stage.output_threshold, stage.output_top)),
    };
    // Rule 6: best first, and as they came where scores are the same.
    scored.sort_by(|a, b| b.score.total_cmp(&a.score));
    Ok(passing(scored, stage.output_threshold, stage.output_top))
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

    fn ids(scored: &[Scored]) -> Vec<(&str, f64)> {
        scored.iter().map(|scored| (scored.post.id.as_str(), (scored.score * 1000.0).round() / 1000.0)).collect()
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
    fn a_stage_scores_its_posts_and_keeps_what_passes() {
        block_on(async {
            let Some((state, _x)) = faked("rank").await else { return };
            let fake = state.decisions_fake();
            // Rule 1.
            let bare = stage(&state, &a(json!({ "type": "bare", "output_top": { "type": "fixed", "value": 2 } })), posts(&["a", "b", "c"])).await.expect("staged");
            assert_eq!((ids(&bare), fake.count()), (vec![("a", 1.0), ("b", 1.0)], 0));
            // Rule 2: `a` is the first of four levels, `b` the last, `c` the third; two posts a decision.
            *fake.decider.lock().expect("the fake") = Some(deciding(|id| match id { "a" => 0, "b" => 3, _ => 2 }, |_| 1.0));
            let scoring = a(json!({ "type": "score", "agent": { "template": "aa11", "index": 0 }, "instructions": "How good?", "levels": ["bad", "fair", "good", "great"], "batch": 2, "author": true, "metrics": true, "output_threshold": 0.5 }));
            let given = stage(&state, &scoring, posts(&["a", "b", "c"])).await.expect("staged");
            assert_eq!(ids(&given), [("b", 1.0), ("c", 0.667)]);
            let put = fake.put.lock().expect("the fake").clone();
            assert_eq!((put.len(), put[0].2.len(), put[1].2.len()), (2, 2, 1));
            assert_eq!((serde_json::to_value(&put[0].0).expect("JSON"), put[0].1[0].as_text().expect("text").text.as_str()), (json!({ "template": "aa11", "index": 0 }), "How good?"));
            let Question::Score { id, instructions, levels } = &put[0].2[0] else { panic!("a score") };
            assert_eq!((id.as_str(), instructions[0].as_text().expect("text").text.as_str(), levels.len()), ("a", "@bob (Bob):\npost a\n[3 likes, 0 reposts, 0 replies, 0 quotes, 0 views]", 4));
            // With `post_id`, a post begins with its id and where it is at X; a post whose author was not read is shown without one.
            let mut unsigned = posts(&["77"]);
            unsigned[0].author = None;
            let located = a(json!({ "type": "score", "agent": { "template": "aa11", "index": 0 }, "instructions": "How good?", "levels": ["bad", "good"], "post_id": true, "author": true }));
            stage(&state, &located, unsigned).await.expect("staged");
            let last = fake.put.lock().expect("the fake").last().expect("a decision").2.clone();
            let Question::Score { instructions, .. } = &last[0] else { panic!("a score") };
            assert_eq!(instructions[0].as_text().expect("text").text.as_str(), "Post 77, at https://x.com/i/web/status/77\npost 77");
            // Rule 3: one pool, each post as it was chosen: 1, 2 and 3 parts of 6.
            *fake.decider.lock().expect("the fake") = Some(deciding(|_| 0, |id| match id { "a" => 1.0, "b" => 2.0, _ => 3.0 }));
            let rank = a(json!({ "type": "rank", "agent": { "template": "aa11", "index": 0 }, "instructions": "Which?", "output_top": { "type": "fixed", "value": 2 } }));
            let ranked = stage(&state, &rank, posts(&["a", "b", "c"])).await.expect("staged");
            assert_eq!(ids(&ranked), [("c", 0.5), ("b", 0.333)]);
            let last = fake.put.lock().expect("the fake").last().expect("a decision").2.clone();
            let Question::Choice { options, .. } = &last[0] else { panic!("a choice") };
            assert_eq!((last.len(), options.iter().map(|option| option.value.as_str()).collect::<Vec<_>>(), options[0].description.as_ref().expect("the post")[0].as_text().expect("text").text.as_str()), (1, vec!["a", "b", "c"], "post a"));
            // A post alone is chosen, and nobody is asked.
            let before = fake.count();
            assert_eq!((ids(&stage(&state, &rank, posts(&["a"])).await.expect("staged")), fake.count()), (vec![("a", 1.0)], before));
        });
    }

    #[test]
    fn more_posts_than_a_pool_are_ranked_over_rounds() {
        block_on(async {
            let Some((state, _x)) = faked("rank_rounds").await else { return };
            let fake = state.decisions_fake();
            // Five posts, pools of two, two rounds; `e` is worth the most and `a` the least.
            let worth = |id: &str| match id { "a" => 1.0, "b" => 2.0, "c" => 3.0, "d" => 4.0, _ => 6.0 };
            *fake.decider.lock().expect("the fake") = Some(deciding(|_| 0, worth));
            let rank = a(json!({ "type": "rank", "agent": { "template": "aa11", "index": 0 }, "instructions": "Which?", "pool": 2, "rounds": 2 }));
            let ranked = stage(&state, &rank, posts(&["a", "b", "c", "d", "e"])).await.expect("staged");
            let put = fake.put.lock().expect("the fake").clone();
            let pooled = |round: usize| put[round].2.iter().map(|question| match question { Question::Choice { options, .. } => options.iter().map(|option| option.value.as_str()).collect::<Vec<_>>().join(""), _ => String::new() }).collect::<Vec<_>>();
            // Rule 4: as they came, with none alone. `a` has 1/3 and `b` 2/3; of the
            // three, scaled by 3/2, `c` has 0.35, `d` 0.46 and `e` 0.69.
            assert_eq!((put.len(), pooled(0)), (2, vec!["ab".to_string(), "cde".to_string()]));
            // Then by score so far, so that like meets like.
            assert_eq!(pooled(1), ["eb", "dca"]);
            assert_eq!(ranked.iter().map(|scored| scored.post.id.as_str()).collect::<Vec<_>>(), ["e", "d", "b", "c", "a"]);
            assert!(ranked.iter().all(|scored| (0.0..=1.0).contains(&scored.score)));
        });
    }

    #[test]
    fn an_answer_that_is_not_whole_fails_the_stage() {
        block_on(async {
            let Some((state, _x)) = faked("rank_fail").await else { return };
            let fake = state.decisions_fake();
            let scoring = a(json!({ "type": "score", "agent": { "template": "aa11", "index": 0 }, "instructions": "How good?", "levels": ["bad", "good"] }));
            let rank = a(json!({ "type": "rank", "agent": { "template": "aa11", "index": 0 }, "instructions": "Which?" }));
            // Rule 5, and an agent that cannot be asked.
            assert!(stage(&state, &scoring, posts(&["a"])).await.expect_err("no decider").contains("answers no structured decisions"));
            let answering = |answers: Value| -> crate::decisions::fake::Decider { std::sync::Arc::new(move |_: &[Question]| Ok(serde_json::from_value(answers.clone()).expect("answers"))) };
            *fake.decider.lock().expect("the fake") = Some(answering(json!({ "a": { "score": 1.0, "probabilities": [0.0, 1.0] } })));
            assert!(stage(&state, &scoring, posts(&["a", "b"])).await.expect_err("left out").contains("left out the post b"));
            *fake.decider.lock().expect("the fake") = Some(answering(json!({ "a": { "score": 1.0, "probabilities": [0.0, 0.5, 0.5] } })));
            assert!(stage(&state, &scoring, posts(&["a"])).await.expect_err("too many").contains("3 probabilities, and there are 2 levels"));
            *fake.decider.lock().expect("the fake") = Some(answering(json!({ "a": { "noul": 0.5 } })));
            assert!(stage(&state, &scoring, posts(&["a"])).await.expect_err("no score").contains("is no score"));
            assert!(stage(&state, &rank, posts(&["a", "b"])).await.expect_err("no pool").contains("left out pool 0"));
            // A score the log did not reckon is reckoned here.
            *fake.decider.lock().expect("the fake") = Some(answering(json!({ "a": { "probabilities": [0.25, 0.75] } })));
            assert_eq!(ids(&stage(&state, &scoring, posts(&["a"])).await.expect("staged")), [("a", 0.75)]);
        });
    }
}
