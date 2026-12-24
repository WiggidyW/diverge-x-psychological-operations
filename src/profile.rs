//! The browser's profiles, kept: so that who is signed in stays signed
//! in from one run of a container to the next.
//!
//! There are two, and each is kept where what it is of is kept:
//!
//! - **The agent's**, signed in at x.com as the account the agent is,
//!   in the instance's database. It goes with the agent, and with
//!   nothing else.
//! - **The console's**, signed in at X's developer console as the
//!   account that registered the X App and pays for it, in the image's
//!   database, as the App is. Whichever tool of the image next shows
//!   the console, for a person to add credits there, shows it signed
//!   in.
//!
//! The rules:
//!
//! 1. **What is kept is the profile without its caches**, packed as
//!    one archive, in pieces of [`PIECE`] bytes.
//! 2. **The agent's is put back once**, before the browser first
//!    starts with it. **The console's is put back each time** the
//!    browser starts with it, since another tool may have kept a newer
//!    one since; where none is kept, what is there is left as it is.
//! 3. **A profile is kept when the browser has ended**, and only then:
//!    one read while the browser writes it may be half written. One
//!    that has not changed is not kept again.
//! 4. **An archive over [`MOST`] bytes is not kept**, and one that
//!    cannot be read back whole is not put back. Either leaves the
//!    person to sign in again, and breaks nothing else.
//! 5. **A release of the image begins without either**, as it begins
//!    without everything its databases held.
//! 6. **The console's is kept only once an X App is saved**, and is
//!    then removed from the container: it is the sign-in of whoever
//!    pays, and stays nowhere it is not needed. One tool of the image
//!    shows the console at a time, by the image's lock, so no two
//!    keep it at once: see [`gate`](crate::gate).

use std::io::Write as _;
use std::sync::PoisonError;

use sha2::{Digest as _, Sha256};
use sqlx::{AssertSqlSafe, PgPool, Row as _};
use tokio::process::Command;

use crate::desktop::{CONSOLE_PROFILE, PROFILE};
use crate::state::State;
use crate::store::failed;

/// How many bytes one piece of the archive is: rule 1.
pub const PIECE: usize = 4 * 1024 * 1024;

/// How many bytes an archive may be to be kept: rule 4.
pub const MOST: usize = 256 * 1024 * 1024;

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

/// Which profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Which {
    /// The agent's.
    Account,
    /// The console's.
    Console,
}

impl Which {
    /// Where it is in the container.
    pub fn directory(self) -> &'static str {
        match self {
            Which::Account => PROFILE,
            Which::Console => CONSOLE_PROFILE,
        }
    }

    /// Where its archive is, between the profile and the database.
    fn archive(self) -> &'static str {
        match self {
            Which::Account => "/tmp/x-profile.tar.gz",
            Which::Console => "/tmp/x-console.tar.gz",
        }
    }

    /// The table that says of its archive, and the table of its pieces.
    fn tables(self) -> (&'static str, &'static str) {
        match self {
            Which::Account => ("browser_profile", "browser_profile_pieces"),
            Which::Console => ("console_profile", "console_profile_pieces"),
        }
    }

    /// The database it is kept in.
    async fn database(self, state: &State) -> Result<&PgPool, String> {
        match self {
            Which::Account => state.store.instance(&state.client).await,
            Which::Console => state.store.image(&state.client).await,
        }
    }

    /// The sum of the archive last kept or put back.
    fn last(self, state: &State) -> &std::sync::Mutex<Option<String>> {
        match self {
            Which::Account => &state.profile,
            Which::Console => &state.console,
        }
    }

    /// What it is called, in what is said of it.
    fn name(self) -> &'static str {
        match self {
            Which::Account => "the agent's browser profile",
            Which::Console => "the console's browser profile",
        }
    }
}

/// The SHA-256 of an archive, as text.
fn sum(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Keep an archive of `which` in its database: rule 1. Whole, or not
/// at all.
pub async fn put(database: &PgPool, which: Which, archive: &[u8]) -> Result<(), String> {
    let (of, pieced) = which.tables();
    let mut all = database.begin().await.map_err(failed)?;
    sqlx::query(AssertSqlSafe(format!("delete from {pieced}"))).execute(&mut *all).await.map_err(failed)?;
    let mut pieces = 0i32;
    for piece in archive.chunks(PIECE) {
        sqlx::query(AssertSqlSafe(format!("insert into {pieced} (seq, data) values ($1, $2)"))).bind(pieces).bind(piece).execute(&mut *all).await.map_err(failed)?;
        pieces += 1;
    }
    sqlx::query(AssertSqlSafe(format!("insert into {of} (one, sha256, bytes, pieces, kept) values (true, $1, $2, $3, now()) on conflict (one) do update set sha256 = excluded.sha256, bytes = excluded.bytes, pieces = excluded.pieces, kept = excluded.kept")))
        .bind(sum(archive))
        .bind(i64::try_from(archive.len()).unwrap_or(i64::MAX))
        .bind(pieces)
        .execute(&mut *all)
        .await
        .map_err(failed)?;
    all.commit().await.map_err(failed)
}

/// The archive of `which` kept, where there is one and it reads back
/// whole: rule 4.
pub async fn get(database: &PgPool, which: Which) -> Result<Option<Vec<u8>>, String> {
    let (of, pieced) = which.tables();
    // Read at one moment, so that what another tool keeps meanwhile is all here or not at all.
    let mut all = database.begin().await.map_err(failed)?;
    sqlx::query("set transaction isolation level repeatable read").execute(&mut *all).await.map_err(failed)?;
    let Some(kept) = sqlx::query(AssertSqlSafe(format!("select sha256, bytes from {of}"))).fetch_optional(&mut *all).await.map_err(failed)? else { return Ok(None) };
    let (sha256, bytes): (String, i64) = (kept.try_get("sha256").map_err(failed)?, kept.try_get("bytes").map_err(failed)?);
    let mut archive = Vec::with_capacity(usize::try_from(bytes).unwrap_or(0));
    for row in sqlx::query(AssertSqlSafe(format!("select data from {pieced} order by seq"))).fetch_all(&mut *all).await.map_err(failed)? {
        archive.extend(row.try_get::<Vec<u8>, _>("data").map_err(failed)?);
    }
    all.commit().await.map_err(failed)?;
    if sum(&archive) != sha256 {
        return Err(format!("{} kept does not read back whole, and is not put back", which.name()));
    }
    Ok(Some(archive))
}

/// What cannot be said to anyone is written where a container's log is
/// read.
fn log(why: &str) {
    let _ = writeln!(std::io::stderr(), "{why}");
}

/// Unpack the archive of `which` kept, where one is, in place of what
/// is there: rules 2 and 4.
async fn put_back(state: &State, which: Which) -> Result<(), String> {
    let Some(archive) = get(which.database(state).await?, which).await? else { return Ok(()) };
    let directory = which.directory();
    // What is there is another run's, or another tool's older one.
    let _ = tokio::fs::remove_dir_all(directory).await;
    tokio::fs::create_dir_all(directory).await.map_err(|error| error.to_string())?;
    tokio::fs::write(which.archive(), &archive).await.map_err(|error| error.to_string())?;
    let unpacked = Command::new("tar").args(["-xzf", which.archive(), "-C", directory]).status().await.map_err(|error| error.to_string())?;
    let _ = tokio::fs::remove_file(which.archive()).await;
    if !unpacked.success() {
        return Err(format!("{} kept could not be unpacked: {unpacked}", which.name()));
    }
    *which.last(state).lock().unwrap_or_else(PoisonError::into_inner) = Some(sum(&archive));
    Ok(())
}

/// Put the profile `which` back, where one is kept: rule 2. The
/// agent's once for the container's life, whatever came of it; the
/// console's each time.
pub async fn restored(state: &State, which: Which) {
    let put_back = async {
        if let Err(why) = put_back(state, which).await {
            log(&why);
        }
    };
    match which {
        Which::Account => {
            state.profiled.get_or_init(|| put_back).await;
        }
        Which::Console => put_back.await,
    }
}

/// Keep the profile `which`, where it has changed: rules 3 and 4.
pub async fn kept(state: &State, which: Which) {
    let keep = async {
        let directory = which.directory();
        if tokio::fs::metadata(directory).await.is_err() {
            return Ok(());
        }
        let mut pack = Command::new("tar");
        pack.args(["-czf", which.archive(), "--ignore-failed-read", "--warning=no-file-changed", "--warning=no-file-removed", "--sort=name", "--mtime=@0"]);
        for left in LEFT {
            pack.arg(format!("--exclude={left}"));
        }
        // An exit of 1 says a file changed as it was read, which a profile's may.
        let packed = pack.args(["-C", directory, "."]).status().await.map_err(|error| error.to_string())?;
        if !packed.success() && packed.code() != Some(1) {
            return Err(format!("{} could not be packed: {packed}", which.name()));
        }
        let archive = tokio::fs::read(which.archive()).await.map_err(|error| error.to_string())?;
        let _ = tokio::fs::remove_file(which.archive()).await;
        if archive.len() > MOST {
            return Err(format!("{} is {} bytes packed, over the {MOST} that are kept: it is not kept, and whoever it is of will have to sign in again", which.name(), archive.len()));
        }
        let sha256 = sum(&archive);
        if which.last(state).lock().unwrap_or_else(PoisonError::into_inner).as_deref() == Some(sha256.as_str()) {
            return Ok(());
        }
        put(which.database(state).await?, which, &archive).await?;
        *which.last(state).lock().unwrap_or_else(PoisonError::into_inner) = Some(sha256);
        Ok(())
    };
    if let Err::<(), String>(why) = keep.await {
        log(&why);
    }
}

/// The console's browser has ended: rule 6. Its profile is kept where
/// an X App is saved, and removed from the container; where none is,
/// it is left for as long as one is being registered, and removed
/// otherwise.
pub async fn console_ended(state: &State, registering: bool) {
    let saved = match state.store.image(&state.client).await {
        Ok(image) => crate::credentials::app(image).await.is_ok_and(|app| app.is_some()),
        Err(_) => false,
    };
    if saved {
        kept(state, Which::Console).await;
    }
    if saved || !registering {
        let _ = tokio::fs::remove_dir_all(CONSOLE_PROFILE).await;
        // What is put back next is read anew.
        *state.console.lock().unwrap_or_else(PoisonError::into_inner) = None;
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
            for which in [Which::Account, Which::Console] {
                let database = which.database(&state).await.expect("the database");
                let (_, pieced) = which.tables();
                assert_eq!(get(database, which).await, Ok(None));
                // Nine and a bit of four: three pieces.
                let archive: Vec<u8> = (0..PIECE * 2 + 1234).map(|at| u8::try_from(at % 251).expect("a byte")).collect();
                put(database, which, &archive).await.expect("kept");
                let pieces: i64 = sqlx::query(AssertSqlSafe(format!("select count(*) as pieces from {pieced}"))).fetch_one(database).await.expect("counted").try_get("pieces").expect("a number");
                assert_eq!((pieces, get(database, which).await.expect("read").as_deref() == Some(archive.as_slice())), (3, true));
                // Kept again, it replaces what was there.
                put(database, which, b"small").await.expect("kept");
                assert_eq!(get(database, which).await, Ok(Some(b"small".to_vec())));
                // Rule 4: one that does not read back whole is not put back.
                sqlx::query(AssertSqlSafe(format!("update {pieced} set data = 'other'"))).execute(database).await.expect("spoiled");
                assert!(get(database, which).await.expect_err("spoiled").contains("does not read back whole"));
            }
            // Each is kept where what it is of is kept: the agent's in the instance's database, the console's in the image's.
            let (instance, image) = (state.store.instance(&state.client).await.expect("the database"), state.store.image(&state.client).await.expect("the database"));
            for (database, table) in [(instance, "browser_profile"), (image, "console_profile")] {
                let kept: i64 = sqlx::query(AssertSqlSafe(format!("select count(*) as kept from {table}"))).fetch_one(database).await.expect("counted").try_get("kept").expect("a number");
                assert_eq!(kept, 1, "{table}");
            }
            // Another tool of the image reads the console's, and has an agent's profile of its own.
            let other = crate::state::beside(&state, "profile_other").await;
            put(image, Which::Console, b"signed in").await.expect("kept");
            assert_eq!(get(Which::Console.database(&other).await.expect("the database"), Which::Console).await, Ok(Some(b"signed in".to_vec())));
            assert_eq!(get(Which::Account.database(&other).await.expect("the database"), Which::Account).await, Ok(None));
        });
    }
}
