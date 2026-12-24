//! The tool's two databases, and every table in them.
//!
//! The proxy beside the program serves it Postgres on the loopback, in
//! three scopes. Two are used here:
//!
//! - **`Instance`** is this tool's alone, and goes with the agent it
//!   is of: the X account and its tokens, what was spent, what was
//!   done to which post, the psyops, and the queue.
//! - **`Image`** is every tool's of this image, by its digest, on the
//!   civilization: the X App, the cache of what X answered, the App's
//!   credit balance at X, which every one of them spends from, and
//!   the browser profile signed in at X's console.
//!
//! The rules:
//!
//! 1. **Every table is made on first use**, by whichever tool comes
//!    first. Two that come at once may collide in making one, so each
//!    is tried again.
//! 2. **Three tables are read here and filled elsewhere**: `x_app` and
//!    `x_account`, which are what X is called with, and `for_you`,
//!    which is what a person scrolled past. See
//!    [`credentials`](crate::credentials) and
//!    [`gather`](crate::gather).
//! 3. **A new release of the image begins with both databases
//!    empty.** The civilization keeps an image's database for its digest,
//!    and an agent's tool's for a template made of that digest.

use diverge_sdk::container_proxy::inside::{Client, Scope};
use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;
use tokio::sync::OnceCell;

/// How many times making a table is tried: rule 1.
const ENSURED: u32 = 3;

/// The instance's tables.
const INSTANCE: [&str; 13] = [
    // The account: one row at most.
    "create table if not exists x_account (one boolean primary key default true check (one), user_id text not null, handle text not null, access_token text not null, refresh_token text, expires_at timestamptz not null, scope text not null default '', lapsed boolean not null default false, saved_at timestamptz not null default now())",
    // What was spent, each with when and by which call.
    "create table if not exists x_spent (at timestamptz not null, call text not null, mills bigint not null)",
    "create index if not exists x_spent_at on x_spent (at)",
    // What was done to which post or user, once.
    "create table if not exists x_done (action text not null, target text not null, at timestamptz not null default now(), primary key (action, target))",
    // The psyops: each as it was set, how it last ran, and what a
    // failed stage was given.
    "create table if not exists psyops (name text primary key, psyop jsonb not null, set_at timestamptz not null, last_ran timestamptz, last_outcome jsonb, pending jsonb)",
    // What each psyop delivered.
    "create table if not exists delivered (psyop text not null, post_id text not null, primary key (psyop, post_id))",
    // The queue, in the order posts came.
    "create table if not exists queue (place bigserial primary key, post_id text not null unique, score double precision not null, psyop text not null, message text, queued timestamptz not null)",
    "create index if not exists delivered_psyop on delivered (psyop)",
    // The posts a person scrolled past in X's For You feed, by id,
    // which no psyop has taken yet, each with what X's page showed of
    // it, where that was noted. Filled elsewhere: rule 2.
    "create table if not exists for_you (post_id text primary key, seen timestamptz not null default now(), likes bigint, reposts bigint, replies bigint, views bigint, posted timestamptz)",
    // The write queue: what X would not take through its API, for a
    // person to post, in the order it joined; and when its timer
    // began.
    "create table if not exists write_queue (id bigserial primary key, kind text not null, post_id text not null, text text not null, why text not null, queued timestamptz not null, unique (kind, post_id))",
    "create table if not exists write_timer (one boolean primary key default true check (one), since timestamptz not null)",
    // The agent's browser profile, packed, in pieces.
    "create table if not exists browser_profile (one boolean primary key default true check (one), sha256 text not null, bytes bigint not null, pieces integer not null, kept timestamptz not null)",
    "create table if not exists browser_profile_pieces (seq integer primary key, data bytea not null)",
];

/// The image's tables.
const IMAGE: [&str; 6] = [
    // The X App: the newest row is the one read.
    "create table if not exists x_app (client_id text not null, client_secret text not null, saved_at timestamptz not null default now())",
    // What X answered, by a hash of what was asked.
    "create table if not exists x_cache (key bytea primary key, body bytea not null, fetched timestamptz not null)",
    "create index if not exists x_cache_fetched on x_cache (fetched)",
    // An App's credit balance at X, and when X was asked for it.
    "create table if not exists x_balance (app text primary key, mills bigint not null, fetched timestamptz not null)",
    // The console's browser profile, packed, in pieces: the sign-in of
    // the account that registered the App.
    "create table if not exists console_profile (one boolean primary key default true check (one), sha256 text not null, bytes bigint not null, pieces integer not null, kept timestamptz not null)",
    "create table if not exists console_profile_pieces (seq integer primary key, data bytea not null)",
];

/// What a database's failure says.
pub fn failed(error: sqlx::Error) -> String {
    format!("the database could not be used: {error}")
}

/// A pool on the database at `url`, with `tables` made: rule 1.
async fn made(url: &str, tables: &[&'static str]) -> Result<PgPool, sqlx::Error> {
    let pool = PgPoolOptions::new().max_connections(4).connect(url).await?;
    for table in tables {
        let mut attempt = 1;
        loop {
            match sqlx::query(*table).execute(&pool).await {
                Ok(_) => break,
                Err(error) if attempt == ENSURED => return Err(error),
                Err(_) => attempt += 1,
            }
        }
    }
    Ok(pool)
}

/// The pools, each made and its tables ensured on first use. A failure
/// leaves nothing behind, so the next use tries again.
#[derive(Default)]
pub struct Store {
    /// Where the two databases are, where they are not the proxy's:
    /// the instance's, then the image's.
    at: Option<(String, String)>,
    instance: OnceCell<PgPool>,
    image: OnceCell<PgPool>,
}

impl Store {
    /// A store on the databases at `instance` and `image`, and not on
    /// the proxy's.
    pub fn at(instance: String, image: String) -> Store {
        Store { at: Some((instance, image)), ..Store::default() }
    }

    /// The store of a program run by hand: on the two databases its
    /// environment names, where it names both, and otherwise on the
    /// proxy's. See [`BY_HAND`](crate::BY_HAND).
    pub fn by_hand() -> Store {
        match (std::env::var("X_TOOL_INSTANCE_DATABASE"), std::env::var("X_TOOL_IMAGE_DATABASE")) {
            (Ok(instance), Ok(image)) => Store::at(instance, image),
            _ => Store::default(),
        }
    }

    /// Another tool's store of the same image: its own database at
    /// `instance`, and the image's database this one has.
    #[cfg(test)]
    pub fn beside(&self, instance: String) -> Store {
        Store::at(instance, self.at.as_ref().expect("a test's store").1.clone())
    }

    /// Where the image's database is: what a connection of its own
    /// to it is made with.
    pub fn image_url(&self, client: &Client) -> String {
        self.at.as_ref().map_or_else(|| client.postgres_url(Scope::Image), |(_, image)| image.clone())
    }

    /// This tool's own database.
    pub async fn instance(&self, client: &Client) -> Result<&PgPool, String> {
        self.instance
            .get_or_try_init(|| async {
                let url = self.at.as_ref().map_or_else(|| client.postgres_url(Scope::Instance), |(instance, _)| instance.clone());
                made(&url, &INSTANCE).await
            })
            .await
            .map_err(failed)
    }

    /// The database every tool of the image shares.
    pub async fn image(&self, client: &Client) -> Result<&PgPool, String> {
        self.image
            .get_or_try_init(|| async {
                let url = self.at.as_ref().map_or_else(|| client.postgres_url(Scope::Image), |(_, image)| image.clone());
                made(&url, &IMAGE).await
            })
            .await
            .map_err(failed)
    }
}

/// A database of its own for a test, on the server
/// `X_TEST_POSTGRES` names: the URL of one whose `postgres` database
/// may be used to make others, as `postgres://user@127.0.0.1:5432`.
/// Without it, nothing: the test that asks tests nothing.
#[cfg(test)]
pub async fn fresh(what: &str) -> Option<String> {
    let url = std::env::var("X_TEST_POSTGRES").ok()?;
    let admin = PgPool::connect(&format!("{url}/postgres")).await.expect("the server");
    let name = format!("x_{what}_{}", std::process::id());
    // An earlier run's, where the system gave this run that one's id.
    sqlx::query(sqlx::AssertSqlSafe(format!("drop database if exists {name} with (force)"))).execute(&admin).await.expect("no database");
    sqlx::query(sqlx::AssertSqlSafe(format!("create database {name}"))).execute(&admin).await.expect("a database");
    Some(format!("{url}/{name}"))
}
