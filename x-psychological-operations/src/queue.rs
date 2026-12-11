//! The queue: the posts a psyop delivered, for the agent to deal with.
//!
//! The rules:
//!
//! 1. **A post is in the queue once**, in the place it first came. One
//!    that is delivered again keeps its place, and what it came with.
//! 2. **Reading removes nothing.**
//! 3. **The agent removes what it has dealt with**, all of what it
//!    names or none: a post that is not in the queue is an error that
//!    names it.
//! 4. **Nothing leaves the queue by itself.**

use chrono::{DateTime, Utc};
use serde_json::{Value, json};
use sqlx::{PgPool, Row as _};

use crate::page::{self, Asked};
use crate::read::said;
use crate::state::State;
use crate::store::failed;

/// How many posts are in the queue.
pub async fn count(instance: &PgPool) -> Result<u64, String> {
    let count: i64 = sqlx::query("select count(*) as queued from queue").fetch_one(instance).await.map_err(failed)?.try_get("queued").map_err(failed)?;
    Ok(u64::try_from(count).unwrap_or_default())
}

/// Put a post in the queue, where it is not there: rule 1. Answers
/// whether it was put.
pub async fn put(instance: &PgPool, post_id: &str, score: f64, psyop: &str, message: Option<&str>, now: DateTime<Utc>) -> Result<bool, String> {
    let done = sqlx::query("insert into queue (post_id, score, psyop, message, queued) values ($1, $2, $3, $4, $5) on conflict (post_id) do nothing").bind(post_id).bind(score).bind(psyop).bind(message).bind(now).execute(instance).await.map_err(failed)?;
    Ok(done.rows_affected() == 1)
}

/// `list_delivery_queue`: the posts in the queue, in the order they came. Rule
/// 2.
pub async fn read(state: &State, asked: Asked<'_>) -> Result<Value, String> {
    let instance = state.store.instance(&state.client).await?;
    let rows = sqlx::query("select post_id, score, psyop, message, queued from queue order by place").fetch_all(instance).await.map_err(failed)?;
    let mut all = Vec::with_capacity(rows.len());
    for row in &rows {
        let (post_id, score, psyop): (String, f64, String) = (row.try_get("post_id").map_err(failed)?, row.try_get("score").map_err(failed)?, row.try_get("psyop").map_err(failed)?);
        let (message, queued): (Option<String>, DateTime<Utc>) = (row.try_get("message").map_err(failed)?, row.try_get("queued").map_err(failed)?);
        let mut item = json!({ "post_id": post_id, "score": score, "psyop": psyop, "queued": said(queued) });
        if let Some(message) = message {
            item["message"] = json!(message);
        }
        all.push((post_id, item));
    }
    // The queue is in the order posts came, so a cursor is a post in it.
    let (page, more_before, more_after) = page::cut(all, asked, |queue, cursor| match queue.iter().position(|(post_id, _)| post_id == cursor) {
        Some(place) => Ok((place, place + 1)),
        None => Err(format!("the post {cursor} is not in the queue, so nothing is before or after it")),
    })?;
    Ok(page::answered("posts", page.into_iter().map(|(_, item)| item).collect(), more_before, more_after))
}

/// `mark_delivery_handled`: rule 3.
pub async fn handled(state: &State, post_ids: &[String]) -> Result<Value, String> {
    if post_ids.is_empty() {
        return Err("`post_ids` names no post".to_string());
    }
    let instance = state.store.instance(&state.client).await?;
    let mut all = instance.begin().await.map_err(failed)?;
    let removed = sqlx::query("delete from queue where post_id = any($1) returning post_id").bind(post_ids).fetch_all(&mut *all).await.map_err(failed)?;
    let removed: Vec<String> = removed.iter().map(|row| row.try_get("post_id").map_err(failed)).collect::<Result<_, _>>()?;
    if let Some(stranger) = post_ids.iter().find(|post_id| !removed.contains(post_id)) {
        // Nothing is committed, so nothing was removed.
        return Err(format!("the post {stranger} is not in the queue, and nothing was removed: `list_delivery_queue` answers what is"));
    }
    all.commit().await.map_err(failed)?;
    Ok(json!({ "removed": removed.len(), "queued": count(instance).await? }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{at, block_on, faked};

    #[test]
    fn a_post_is_queued_once_read_and_removed() {
        block_on(async {
            let Some((state, _x)) = faked("queue").await else { return };
            let instance = state.store.instance(&state.client).await.expect("the database");
            for (post_id, score, message) in [("11", 0.9, Some("Worth a reply.")), ("12", 0.5, None), ("13", 0.25, Some("Worth a reply."))] {
                assert_eq!(put(instance, post_id, score, "eth", message, at(0)).await, Ok(true));
            }
            // Rule 1.
            assert_eq!(put(instance, "11", 0.1, "other", None, at(60)).await, Ok(false));
            // Rule 2.
            let all = read(&state, Asked::default()).await.expect("read");
            assert_eq!(
                all,
                json!({ "posts": [
                    { "post_id": "11", "score": 0.9, "psyop": "eth", "queued": "2027-01-15T08:00:00Z", "message": "Worth a reply." },
                    { "post_id": "12", "score": 0.5, "psyop": "eth", "queued": "2027-01-15T08:00:00Z" },
                    { "post_id": "13", "score": 0.25, "psyop": "eth", "queued": "2027-01-15T08:00:00Z", "message": "Worth a reply." }
                ], "more_before": false, "more_after": false })
            );
            let next = read(&state, Asked { after: Some("11"), before: None, count: Some(1) }).await.expect("read");
            assert_eq!((next["posts"][0]["post_id"].clone(), next["more_before"].clone(), next["more_after"].clone()), (json!("12"), json!(true), json!(true)));
            assert!(read(&state, Asked { after: Some("99"), before: None, count: None }).await.expect_err("no place").contains("is not in the queue"));
            // Rule 3: all or none.
            assert!(handled(&state, &["11".to_string(), "99".to_string()]).await.expect_err("a stranger").contains("the post 99 is not in the queue, and nothing was removed"));
            assert_eq!(count(instance).await, Ok(3));
            assert_eq!(handled(&state, &["11".to_string(), "13".to_string()]).await, Ok(json!({ "removed": 2, "queued": 1 })));
            assert!(handled(&state, &[]).await.is_err());
            assert_eq!(read(&state, Asked::default()).await.expect("read")["posts"][0]["post_id"], json!("12"));
        });
    }
}
