//! The agent's browser profile, kept: so that the account stays signed
//! in at x.com from one run of the container to the next.
//!
//! The rules:
//!
//! 1. **What is kept is the profile without its caches**, packed as
//!    one archive, in the instance's database, in pieces of [`PIECE`]
//!    bytes. It goes with the agent, and with nothing else.
//! 2. **It is put back once**, before the browser first starts with
//!    the agent's profile.
//! 3. **It is kept when the browser has ended**, and only then: a
//!    profile read while the browser writes it may be half written.
//!    One that has not changed is not kept again.
//! 4. **An archive over [`MOST`] bytes is not kept**, and one that
//!    cannot be read back whole is not put back. Either leaves the
//!    person to sign in again, and breaks nothing else.
//! 5. **A release of the image begins without it**, as it begins
//!    without everything the instance's database held.

use std::io::Write as _;
use std::sync::PoisonError;

use sha2::{Digest as _, Sha256};
use sqlx::{PgPool, Row as _};
use tokio::process::Command;

use crate::desktop::PROFILE;
use crate::state::State;
use crate::store::failed;

/// How many bytes one piece of the archive is: rule 1.
pub const PIECE: usize = 4 * 1024 * 1024;

/// How many bytes an archive may be to be kept: rule 4.
pub const MOST: usize = 256 * 1024 * 1024;

/// Where the archive is, between the profile and the database.
const ARCHIVE: &str = "/tmp/x-profile.tar.gz";

/// What of a profile is cache, or is the running browser's alone, and
/// is left out: rule 1.
const LEFT: [&str; 18] = [
    "Cache",
    "Code Cache",
    "GPUCache",
    "GrShaderCache",
    "ShaderCache",
    "DawnCache",
    "DawnGraphiteCache",
    "DawnWebGPUCache",
    "GraphiteDawnCache",
    "component_crx_cache",
    "extensions_crx_cache",
    "CacheStorage",
    "ScriptCache",
    "Crashpad",
    "BrowserMetrics*",
    "Singleton*",
    "*.log",
    "*.pma",
];

/// The SHA-256 of an archive, as text.
fn sum(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Keep an archive: rule 1. Whole, or not at all.
pub async fn put(instance: &PgPool, archive: &[u8]) -> Result<(), String> {
    let mut all = instance.begin().await.map_err(failed)?;
    sqlx::query("delete from browser_profile_pieces").execute(&mut *all).await.map_err(failed)?;
    let mut pieces = 0i32;
    for piece in archive.chunks(PIECE) {
        sqlx::query("insert into browser_profile_pieces (seq, data) values ($1, $2)").bind(pieces).bind(piece).execute(&mut *all).await.map_err(failed)?;
        pieces += 1;
    }
    sqlx::query("insert into browser_profile (one, sha256, bytes, pieces, kept) values (true, $1, $2, $3, now()) on conflict (one) do update set sha256 = excluded.sha256, bytes = excluded.bytes, pieces = excluded.pieces, kept = excluded.kept")
        .bind(sum(archive))
        .bind(i64::try_from(archive.len()).unwrap_or(i64::MAX))
        .bind(pieces)
        .execute(&mut *all)
        .await
        .map_err(failed)?;
    all.commit().await.map_err(failed)
}

/// The archive kept, where there is one and it reads back whole: rule
/// 4.
pub async fn get(instance: &PgPool) -> Result<Option<Vec<u8>>, String> {
    let Some(kept) = sqlx::query("select sha256, bytes from browser_profile").fetch_optional(instance).await.map_err(failed)? else { return Ok(None) };
    let (sha256, bytes): (String, i64) = (kept.try_get("sha256").map_err(failed)?, kept.try_get("bytes").map_err(failed)?);
    let mut archive = Vec::with_capacity(usize::try_from(bytes).unwrap_or(0));
    for row in sqlx::query("select data from browser_profile_pieces order by seq").fetch_all(instance).await.map_err(failed)? {
        archive.extend(row.try_get::<Vec<u8>, _>("data").map_err(failed)?);
    }
    if sum(&archive) != sha256 {
        return Err("the browser profile kept does not read back whole, and is not put back".to_string());
    }
    Ok(Some(archive))
}

/// What cannot be said to anyone is written where a container's log is
/// read.
fn log(why: &str) {
    let _ = writeln!(std::io::stderr(), "{why}");
}

/// Put the agent's profile back, where one is kept: rule 2. Once for
/// the container's life, whatever came of it.
pub async fn restored(state: &State) {
    state
        .profiled
        .get_or_init(|| async {
            let put_back = async {
                let instance = state.store.instance(&state.client).await?;
                let Some(archive) = get(instance).await? else { return Ok(()) };
                *state.profile.lock().unwrap_or_else(PoisonError::into_inner) = Some(sum(&archive));
                tokio::fs::create_dir_all(PROFILE).await.map_err(|error| error.to_string())?;
                tokio::fs::write(ARCHIVE, &archive).await.map_err(|error| error.to_string())?;
                let unpacked = Command::new("tar").args(["-xzf", ARCHIVE, "-C", PROFILE]).status().await.map_err(|error| error.to_string())?;
                let _ = tokio::fs::remove_file(ARCHIVE).await;
                if unpacked.success() { Ok(()) } else { Err(format!("the browser profile kept could not be unpacked: {unpacked}")) }
            };
            if let Err::<(), String>(why) = put_back.await {
                log(&why);
            }
        })
        .await;
}

/// Keep the agent's profile, where it has changed: rules 3 and 4.
pub async fn kept(state: &State) {
    let keep = async {
        if tokio::fs::metadata(PROFILE).await.is_err() {
            return Ok(());
        }
        let mut pack = Command::new("tar");
        pack.args(["-czf", ARCHIVE, "--ignore-failed-read", "--warning=no-file-changed", "--warning=no-file-removed", "--sort=name", "--mtime=@0"]);
        for left in LEFT {
            pack.arg(format!("--exclude={left}"));
        }
        // An exit of 1 says a file changed as it was read, which a profile's may.
        let packed = pack.args(["-C", PROFILE, "."]).status().await.map_err(|error| error.to_string())?;
        if !packed.success() && packed.code() != Some(1) {
            return Err(format!("the browser profile could not be packed: {packed}"));
        }
        let archive = tokio::fs::read(ARCHIVE).await.map_err(|error| error.to_string())?;
        let _ = tokio::fs::remove_file(ARCHIVE).await;
        if archive.len() > MOST {
            return Err(format!("the browser profile is {} bytes packed, over the {MOST} that are kept: it is not kept, and the account will have to be signed in to x.com again", archive.len()));
        }
        let sha256 = sum(&archive);
        if state.profile.lock().unwrap_or_else(PoisonError::into_inner).as_deref() == Some(sha256.as_str()) {
            return Ok(());
        }
        put(state.store.instance(&state.client).await?, &archive).await?;
        *state.profile.lock().unwrap_or_else(PoisonError::into_inner) = Some(sha256);
        Ok(())
    };
    if let Err::<(), String>(why) = keep.await {
        log(&why);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{block_on, faked};

    #[test]
    fn an_archive_is_kept_in_pieces_and_read_back_whole() {
        block_on(async {
            let Some((state, _x)) = faked("profile").await else { return };
            let instance = state.store.instance(&state.client).await.expect("the database");
            assert_eq!(get(instance).await, Ok(None));
            // Nine and a bit of four: three pieces.
            let archive: Vec<u8> = (0..PIECE * 2 + 1234).map(|at| u8::try_from(at % 251).expect("a byte")).collect();
            put(instance, &archive).await.expect("kept");
            let pieces: i64 = sqlx::query("select count(*) as pieces from browser_profile_pieces").fetch_one(instance).await.expect("counted").try_get("pieces").expect("a number");
            assert_eq!((pieces, get(instance).await.expect("read").as_deref() == Some(archive.as_slice())), (3, true));
            // Kept again, it replaces what was there.
            put(instance, b"small").await.expect("kept");
            assert_eq!(get(instance).await, Ok(Some(b"small".to_vec())));
            // Rule 4: one that does not read back whole is not put back.
            sqlx::query("update browser_profile_pieces set data = 'other'").execute(instance).await.expect("spoiled");
            assert!(get(instance).await.expect_err("spoiled").contains("does not read back whole"));
        });
    }
}
