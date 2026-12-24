//! What the tool calls X with: the X App, and the account.
//!
//! The rules:
//!
//! 1. **The X App is the image's**: its client id and secret are in
//!    the image's database, table `x_app`, and every tool of the image
//!    on the civilization uses the one App. The newest row is the App.
//! 2. **The account is the tool's**: its X id, its handle and its
//!    tokens are in the instance's database, table `x_account`, in one
//!    row.
//! 3. **The tool fills neither.** Whatever registers the App and signs
//!    the account in writes them. Until something has, X is not set
//!    up, and what is missing is said.
//! 4. **A token is renewed here**, and that is the one thing the tool
//!    writes: an access token within [`EARLY`] seconds of its end is
//!    renewed before it is used, with the App's credentials, and what
//!    X answers is kept. One renewal at a time.
//! 5. **A token X will not renew** marks the account as lapsed, and
//!    says it must be signed in again. Nothing else of it is changed,
//!    and the [`gate`](crate::gate) asks a person for it again.

use chrono::{DateTime, TimeDelta, Utc};
use sqlx::{PgPool, Row as _};

use crate::state::State;
use crate::store::failed;
use crate::x::client::Failure;

/// How many seconds before its end a token is renewed: rule 4.
pub const EARLY: i64 = 30;

/// The X App: rule 1.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct App {
    /// Its OAuth 2.0 client id, which X bills by.
    pub client_id: String,
    /// Its client secret.
    pub client_secret: String,
}

/// The account: rule 2.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Account {
    /// Its id at X.
    pub user_id: String,
    /// Its handle, without the `@`.
    pub handle: String,
    /// What a call is made with.
    pub access_token: String,
    /// What the access token is renewed with, where there is one.
    pub refresh_token: Option<String>,
    /// When the access token ends.
    pub expires_at: DateTime<Utc>,
    /// Whether X refused to renew its token, so that it must be signed
    /// in again.
    pub lapsed: bool,
}

/// The X App and the account, with a token that has not ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ready {
    /// The App.
    pub app: App,
    /// The account.
    pub account: Account,
}

/// The X App, where one is kept: rule 1.
pub async fn app(image: &PgPool) -> Result<Option<App>, String> {
    let row = sqlx::query("select client_id, client_secret from x_app order by saved_at desc limit 1").fetch_optional(image).await.map_err(failed)?;
    row.map(|row| Ok(App { client_id: row.try_get("client_id").map_err(failed)?, client_secret: row.try_get("client_secret").map_err(failed)? })).transpose()
}

/// The account, where one is kept: rule 2.
pub async fn account(instance: &PgPool) -> Result<Option<Account>, String> {
    let row = sqlx::query("select user_id, handle, access_token, refresh_token, expires_at, lapsed from x_account").fetch_optional(instance).await.map_err(failed)?;
    row.map(|row| {
        Ok(Account {
            user_id: row.try_get("user_id").map_err(failed)?,
            handle: row.try_get("handle").map_err(failed)?,
            access_token: row.try_get("access_token").map_err(failed)?,
            refresh_token: row.try_get("refresh_token").map_err(failed)?,
            expires_at: row.try_get("expires_at").map_err(failed)?,
            lapsed: row.try_get("lapsed").map_err(failed)?,
        })
    })
    .transpose()
}

/// What is missing of what X is called with: nothing, where X is set
/// up. Rule 3.
pub fn missing(app: Option<&App>, account: Option<&Account>) -> Vec<&'static str> {
    let mut missing = Vec::new();
    if app.is_none() {
        missing.push("the X App: no client id and secret are registered for this image");
    }
    match account {
        None => missing.push("the account: no X account is signed in for this agent"),
        Some(account) if account.lapsed => missing.push("the account: X would not renew its sign-in, and it must be signed in again"),
        Some(_) => {}
    }
    missing
}

/// The App and the account, with a token to call X with: rules 3 to 5.
pub async fn ready(state: &State, now: DateTime<Utc>) -> Result<Ready, Failure> {
    let image = state.store.image(&state.client).await?;
    let instance = state.store.instance(&state.client).await?;
    let (app, account) = (app(image).await?, account(instance).await?);
    // Rule 3.
    let unset = || Failure::NotSetUp(format!("X is not set up. Missing: {}. A person sets it up in this tool's frontend, and has been asked to; nothing an agent does will", missing(app.as_ref(), account.as_ref()).join("; ")));
    let (Some(app), Some(account)) = (app.clone(), account.clone()) else { return Err(unset()) };
    if account.lapsed {
        return Err(unset());
    }
    let stale = |account: &Account| account.expires_at <= now + TimeDelta::seconds(EARLY);
    if !stale(&account) {
        return Ok(Ready { app, account });
    }
    // Rule 4: one at a time, and whoever waited reads what the first kept.
    let _one = state.renewing.lock().await;
    let account = self::account(instance).await?.unwrap_or(account);
    if !stale(&account) {
        return Ok(Ready { app, account });
    }
    // Rule 5.
    let again = "X is not set up: the account must be signed in again";
    let Some(refresh) = account.refresh_token.as_deref() else {
        return Err(Failure::NotSetUp(format!("{again}. Its token has ended, and it has none to renew it with")));
    };
    let renewed = match state.x.renew(&app.client_id, &app.client_secret, refresh).await {
        Ok(renewed) => renewed,
        Err(Failure::Refused { why, .. }) => {
            // The account is asked for again: see the gate.
            sqlx::query("update x_account set lapsed = true").execute(instance).await.map_err(failed)?;
            state.kick.notify_one();
            return Err(Failure::NotSetUp(format!("{again}. X would not renew its token: {why}")));
        }
        Err(other) => return Err(other),
    };
    let account = Account { access_token: renewed.access_token, refresh_token: renewed.refresh_token.or(account.refresh_token), expires_at: now + TimeDelta::seconds(renewed.expires_in), ..account };
    sqlx::query("update x_account set access_token = $1, refresh_token = $2, expires_at = $3, saved_at = $4").bind(&account.access_token).bind(&account.refresh_token).bind(account.expires_at).bind(now).execute(instance).await.map_err(failed)?;
    Ok(Ready { app, account })
}

/// What a test's App has at X, and how long after a test's first
/// second X is said to have stated it: far more than any test spends,
/// and young at every time a test is at.
#[cfg(test)]
pub const SEEDED: (crate::arguments::Mills, i64) = (1_000_000, 1_000_000_000);

/// What a test sets X up with, in place of what will: an App, with a
/// balance at X, and an account whose token ends at `expires_at`.
#[cfg(test)]
pub async fn seed(state: &State, app: bool, account: Option<DateTime<Utc>>) {
    if app {
        let image = state.store.image(&state.client).await.expect("the image's database");
        sqlx::query("insert into x_app (client_id, client_secret) values ('app-1', 'secret-1')").execute(image).await.expect("an App");
        sqlx::query("insert into x_balance (app, mills, fetched) values ('app-1', $1, $2)").bind(SEEDED.0).bind(crate::state::at(SEEDED.1)).execute(image).await.expect("a balance");
    }
    if let Some(expires_at) = account {
        let instance = state.store.instance(&state.client).await.expect("the instance's database");
        sqlx::query("insert into x_account (user_id, handle, access_token, refresh_token, expires_at) values ('100', 'alice', 'access-1', 'refresh-1', $1)").bind(expires_at).execute(instance).await.expect("an account");
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::state::{at, block_on, faked};

    #[test]
    fn x_is_not_set_up_until_both_are_there() {
        block_on(async {
            let Some((state, fake)) = faked("missing").await else { return };
            let why = ready(&state, at(0)).await.expect_err("nothing").to_string();
            assert!(why.contains("the X App") && why.contains("the account"), "{why}");
            seed(&state, true, None).await;
            let why = ready(&state, at(0)).await.expect_err("no account").to_string();
            assert!(!why.contains("the X App") && why.contains("the account: no X account is signed in"), "{why}");
            seed(&state, false, Some(at(7200))).await;
            let ready = ready(&state, at(0)).await.expect("set up");
            assert_eq!((ready.app.client_id.as_str(), ready.account.handle.as_str(), ready.account.access_token.as_str()), ("app-1", "alice", "access-1"));
            // The newest App is the App.
            let image = state.store.image(&state.client).await.expect("the image's database");
            sqlx::query("insert into x_app (client_id, client_secret, saved_at) values ('app-2', 'secret-2', now() + interval '1 second')").execute(image).await.expect("an App");
            assert_eq!(super::ready(&state, at(0)).await.expect("set up").app.client_id, "app-2");
            // Nothing was asked of X.
            assert_eq!(fake.count(), 0);
        });
    }

    #[test]
    fn a_token_near_its_end_is_renewed_and_kept() {
        block_on(async {
            let Some((state, fake)) = faked("renew").await else { return };
            seed(&state, true, Some(at(100))).await;
            // Not yet.
            assert_eq!(ready(&state, at(69)).await.expect("ready").account.access_token, "access-1");
            // Rule 4.
            fake.answer(200, json!({ "access_token": "access-2", "refresh_token": "refresh-2", "expires_in": 7200 }));
            let renewed = ready(&state, at(70)).await.expect("renewed").account;
            assert_eq!((renewed.access_token.as_str(), renewed.refresh_token.as_deref(), renewed.expires_at), ("access-2", Some("refresh-2"), at(70 + 7200)));
            let asked = fake.asked.lock().expect("the fake")[0].clone();
            assert_eq!((asked.path.as_str(), asked.body.as_str()), ("/oauth2/token", "grant_type=refresh_token&refresh_token=refresh-1&client_id=app-1"));
            // Kept: the next call renews nothing.
            assert_eq!(ready(&state, at(71)).await.expect("ready").account.access_token, "access-2");
            assert_eq!(fake.count(), 1);
            // A renewal that rotates no refresh token keeps the one there was.
            fake.answer(200, json!({ "access_token": "access-3", "expires_in": 60 }));
            assert_eq!(ready(&state, at(8000)).await.expect("renewed").account.refresh_token.as_deref(), Some("refresh-2"));
            // Rule 5: it is marked, and nothing of it is cleared.
            fake.answer(400, json!({ "error": "invalid_request", "error_description": "Value passed for the token was invalid." }));
            let why = ready(&state, at(9000)).await.expect_err("refused").to_string();
            assert!(why.contains("must be signed in again") && why.contains("Value passed for the token was invalid"), "{why}");
            let instance = state.store.instance(&state.client).await.expect("the database");
            let kept = account(instance).await.expect("read").expect("there");
            assert_eq!((kept.access_token.as_str(), kept.lapsed), ("access-3", true));
            // From then on X is not asked: the account is said to have lapsed.
            let asked = fake.count();
            assert!(ready(&state, at(9001)).await.expect_err("lapsed").to_string().contains("X would not renew its sign-in"));
            assert_eq!(fake.count(), asked);
        });
    }
}
