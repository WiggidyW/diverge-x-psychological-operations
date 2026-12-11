//! The queue: the posts a psyop delivered, for the agent to deal with.

use sqlx::{PgPool, Row as _};

use crate::store::failed;

/// How many posts are in the queue.
pub async fn count(instance: &PgPool) -> Result<u64, String> {
    let count: i64 = sqlx::query("select count(*) as queued from queue").fetch_one(instance).await.map_err(failed)?.try_get("queued").map_err(failed)?;
    Ok(u64::try_from(count).unwrap_or_default())
}
