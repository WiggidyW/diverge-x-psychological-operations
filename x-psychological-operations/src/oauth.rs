//! Signing the agent's account in: X's approval of the X App for one
//! account, by OAuth 2.0 with PKCE, and what a person gives the tool
//! on the way.
//!
//! The rules:
//!
//! 1. **A person does everything X asks of a person**: the sign-in,
//!    and the approval. The tool makes the address of X's approval
//!    page, and reads what X sends back.
//! 2. **An approval is asked with a secret of its own**: a `state`,
//!    which X hands back, and a verifier, whose hash X is given and
//!    which only the tool can then show. One is asked at a time, and a
//!    new one forgets the last.
//! 3. **X sends the browser back to the tool itself.** The browser is
//!    in the tool's container, and the address X is told to return to,
//!    [`redirect`], is one the tool listens on there. Nothing is
//!    pasted.
//! 4. **What comes back is checked**: it answers an approval that was
//!    asked, and its `state` is that one's. Then the code is exchanged
//!    for tokens, with the verifier and the X App's own credentials,
//!    and X is asked whose they are.
//! 5. **An approved account is not the tool's until a person says
//!    so.** It is held, shown by its handle, and saved when the person
//!    confirms it, or forgotten when they say it is not the one.
//! 6. **The X App is what a person pastes**: its client id and its
//!    client secret, as X's developer console shows them. Nothing can
//!    check them before the first approval, so only what could not be
//!    one is refused.

use std::sync::{Mutex, PoisonError};

use base64::Engine as _;
use chrono::{DateTime, TimeDelta, Utc};
use sha2::{Digest as _, Sha256};

use crate::credentials;
use crate::money;
use crate::state::State;
use crate::store::failed;
use crate::x::calls;
use crate::x::client::encoded;
use crate::x::model;

/// The port the tool listens on for X's return: rule 3. It is part of
/// what is registered with the X App, and X matches it to the letter.
pub const PORT: u16 = 14978;

/// The path of X's return.
pub const PATH: &str = "/x-psychological-operations/callback";

/// X's approval page.
pub const AUTHORIZE: &str = "https://x.com/i/oauth2/authorize";

/// What the tool asks X to let it do as the account: what its calls
/// need, and to renew its token. No direct messages.
pub const SCOPES: &str = "tweet.read tweet.write users.read like.read like.write follows.read follows.write bookmark.read bookmark.write offline.access";

/// The address X is told to send the browser back to: rule 3.
pub fn redirect() -> String {
    format!("http://127.0.0.1:{PORT}{PATH}")
}

/// An approval that was asked: rule 2.
struct Attempt {
    state: String,
    verifier: String,
}

/// An account X approved the tool for, held until a person confirms
/// it: rule 5.
struct Approved {
    user_id: String,
    handle: String,
    access_token: String,
    refresh_token: Option<String>,
    expires_at: DateTime<Utc>,
}

/// Where a sign-in stands.
#[derive(Default)]
pub struct Signing {
    attempt: Mutex<Option<Attempt>>,
    approved: Mutex<Option<Approved>>,
    failed: Mutex<Option<String>>,
}

impl Signing {
    /// The handle of the account X approved and no person has
    /// confirmed, and why the last approval failed, where either is.
    pub fn stands(&self) -> (Option<String>, Option<String>) {
        (self.approved.lock().unwrap_or_else(PoisonError::into_inner).as_ref().map(|approved| approved.handle.clone()), self.failed.lock().unwrap_or_else(PoisonError::into_inner).clone())
    }

    /// Forget everything of a sign-in: rule 5.
    pub fn forget(&self) {
        *self.attempt.lock().unwrap_or_else(PoisonError::into_inner) = None;
        *self.approved.lock().unwrap_or_else(PoisonError::into_inner) = None;
        *self.failed.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }
}

/// A secret of `bytes` random bytes, as text an address may hold.
fn secret(bytes: usize) -> Result<String, String> {
    let mut random = vec![0u8; bytes];
    getrandom::fill(&mut random).map_err(|error| format!("the system gave no randomness: {error}"))?;
    Ok(base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(random))
}

/// What X is given of a verifier: its SHA-256.
fn challenge(verifier: &str) -> String {
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

/// Ask an approval: the address of X's approval page for it. Rules 1
/// and 2.
pub async fn begun(state: &State) -> Result<String, String> {
    let image = state.store.image(&state.client).await?;
    let Some(app) = credentials::app(image).await? else { return Err("there is no X App to approve yet".to_string()) };
    let attempt = Attempt { state: secret(24)?, verifier: secret(48)? };
    let address = format!("{AUTHORIZE}?response_type=code&client_id={}&redirect_uri={}&scope={}&state={}&code_challenge={}&code_challenge_method=S256", encoded(&app.client_id), encoded(&redirect()), encoded(SCOPES), encoded(&attempt.state), encoded(&challenge(&attempt.verifier)));
    state.signing.forget();
    *state.signing.attempt.lock().unwrap_or_else(PoisonError::into_inner) = Some(attempt);
    Ok(address)
}

/// X's return, read: rule 4.
async fn read(state: &State, code: Option<&str>, said: Option<&str>, error: Option<&str>, now: DateTime<Utc>) -> Result<String, String> {
    let attempt = state.signing.attempt.lock().unwrap_or_else(PoisonError::into_inner).take();
    let Some(attempt) = attempt else { return Err("X sent the browser back, and this tool had asked no approval: click Approve the app in the panel, and approve it again".to_string()) };
    if let Some(error) = error {
        return Err(format!("X did not approve the app: {error}"));
    }
    if said != Some(attempt.state.as_str()) {
        return Err("what X sent back answers another approval than the one this tool asked: click Approve the app in the panel, and approve it again".to_string());
    }
    let Some(code) = code else { return Err("X sent the browser back with no code to exchange".to_string()) };
    let image = state.store.image(&state.client).await?;
    let Some(app) = credentials::app(image).await? else { return Err("there is no X App to approve".to_string()) };
    let tokens = state.x.exchange(&app.client_id, &app.client_secret, code, &attempt.verifier, &redirect()).await.map_err(|failure| format!("X would not exchange its approval for tokens, which is what a wrong client secret does: {failure}"))?;
    // Whose they are. A read as any other, and paid for as one.
    let body = state.x.get(&tokens.access_token, &calls::me()).await.map_err(|failure| format!("X approved the app, and would not say for which account: {failure}"))?;
    let Some(me) = model::users(&body).into_iter().next() else { return Err("X approved the app, and did not say for which account".to_string()) };
    let cost = money::charge(image, &app.client_id, &[], std::slice::from_ref(&me.id), now).await?;
    money::spend(state.store.instance(&state.client).await?, "sign_in", cost, now).await?;
    let handle = me.handle.clone();
    *state.signing.approved.lock().unwrap_or_else(PoisonError::into_inner) = Some(Approved { user_id: me.id, handle: me.handle, access_token: tokens.access_token, refresh_token: tokens.refresh_token, expires_at: now + TimeDelta::seconds(tokens.expires_in) });
    Ok(handle)
}

/// X's return: rule 4. Answers the handle of the account X approved
/// the tool for, which is then held: rule 5. A failure is kept, for a
/// person to be shown.
pub async fn returned(state: &State, code: Option<&str>, said: Option<&str>, error: Option<&str>, now: DateTime<Utc>) -> Result<String, String> {
    let outcome = read(state, code, said, error, now).await;
    *state.signing.failed.lock().unwrap_or_else(PoisonError::into_inner) = outcome.as_ref().err().cloned();
    outcome
}

/// A person confirms the account X approved: rule 5. It is saved as
/// the agent's, and the gate is told. Answers its handle.
pub async fn confirmed(state: &State, now: DateTime<Utc>) -> Result<String, String> {
    let approved = state.signing.approved.lock().unwrap_or_else(PoisonError::into_inner).take();
    let Some(approved) = approved else { return Err("X has approved no account yet: sign in, click Approve the app, and approve it".to_string()) };
    let instance = state.store.instance(&state.client).await?;
    sqlx::query(
        "insert into x_account (one, user_id, handle, access_token, refresh_token, expires_at, scope, lapsed, saved_at) values (true, $1, $2, $3, $4, $5, $6, false, $7) \
         on conflict (one) do update set user_id = excluded.user_id, handle = excluded.handle, access_token = excluded.access_token, refresh_token = excluded.refresh_token, expires_at = excluded.expires_at, scope = excluded.scope, lapsed = false, saved_at = excluded.saved_at",
    )
    .bind(&approved.user_id)
    .bind(&approved.handle)
    .bind(&approved.access_token)
    .bind(&approved.refresh_token)
    .bind(approved.expires_at)
    .bind(SCOPES)
    .bind(now)
    .execute(instance)
    .await
    .map_err(failed)?;
    state.signing.forget();
    state.kick.notify_one();
    Ok(approved.handle)
}

/// One of the two things a person pastes of the X App, checked: rule
/// 6.
fn pasted<'a>(what: &str, given: &'a str) -> Result<&'a str, String> {
    let given = given.trim();
    if given.is_empty() {
        return Err(format!("the {what} is empty: paste it from X's developer console"));
    }
    if given.len() > 512 || given.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(format!("that is no {what}: one is a single run of letters, digits and marks, with no space in it"));
    }
    Ok(given)
}

/// A person gives the X App: rule 6. It is saved as the image's, and
/// the gate is told.
pub async fn registered(state: &State, client_id: &str, client_secret: &str, now: DateTime<Utc>) -> Result<(), String> {
    let (client_id, client_secret) = (pasted("Client ID", client_id)?, pasted("Client Secret", client_secret)?);
    if client_id == client_secret {
        return Err("the Client ID and the Client Secret are the same text: each has a field of its own in X's developer console".to_string());
    }
    let image = state.store.image(&state.client).await?;
    sqlx::query("insert into x_app (client_id, client_secret, saved_at) values ($1, $2, $3)").bind(client_id).bind(client_secret).bind(now).execute(image).await.map_err(failed)?;
    state.kick.notify_one();
    Ok(())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::credentials::seed;
    use crate::state::{at, block_on, faked};

    /// A member of an address's query.
    fn member(address: &str, name: &str) -> String {
        address.split(['?', '&']).find_map(|pair| pair.strip_prefix(&format!("{name}="))).expect("the member").to_string()
    }

    #[test]
    fn x_is_told_to_send_the_browser_back_to_the_tool() {
        assert_eq!(redirect(), "http://127.0.0.1:14978/x-psychological-operations/callback");
        // What X is given of a verifier is its hash, and no two secrets are one.
        assert_eq!(challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"), "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
        assert_ne!(secret(24).expect("a secret"), secret(24).expect("a secret"));
        assert_eq!(secret(48).expect("a secret").len(), 64);
    }

    #[test]
    fn the_x_app_is_what_a_person_pastes() {
        block_on(async {
            let Some((state, _x)) = faked("oauth_app").await else { return };
            // Rule 6: what could not be one is refused, and nothing is saved.
            for (id, secret, why) in [("", "s", "the Client ID is empty"), ("id", "  ", "the Client Secret is empty"), ("two words", "s", "that is no Client ID"), ("same", "same", "are the same text")] {
                assert!(registered(&state, id, secret, at(0)).await.expect_err("refused").contains(why), "{id}");
            }
            let image = state.store.image(&state.client).await.expect("the database");
            assert_eq!(credentials::app(image).await, Ok(None));
            // Pasted with what a copy brings along, it is saved without it.
            assert_eq!(registered(&state, " abc123 \n", "s3cr3t-_", at(0)).await, Ok(()));
            let app = credentials::app(image).await.expect("read").expect("there");
            assert_eq!((app.client_id.as_str(), app.client_secret.as_str()), ("abc123", "s3cr3t-_"));
        });
    }

    #[test]
    fn an_account_is_approved_checked_held_and_saved_when_confirmed() {
        block_on(async {
            let Some((state, fake)) = faked("oauth_account").await else { return };
            assert!(begun(&state).await.expect_err("no App").contains("there is no X App"));
            seed(&state, true, None).await;
            // Rule 2.
            let address = begun(&state).await.expect("an address");
            assert!(address.starts_with("https://x.com/i/oauth2/authorize?response_type=code&client_id=app-1&redirect_uri=http%3A%2F%2F127.0.0.1%3A14978%2Fx-psychological-operations%2Fcallback&scope=tweet.read%20tweet.write%20users.read%20like.read%20like.write%20follows.read%20follows.write%20bookmark.read%20bookmark.write%20offline.access&state="), "{address}");
            assert!(address.ends_with("&code_challenge_method=S256") && member(&address, "code_challenge").len() == 43);
            let said = member(&address, "state");
            // Rule 4: another state is refused, and the approval is spent with it.
            assert!(returned(&state, Some("code-1"), Some("not-it"), None, at(0)).await.expect_err("another state").contains("answers another approval"));
            assert!(returned(&state, Some("code-1"), Some(&said), None, at(0)).await.expect_err("spent").contains("had asked no approval"));
            assert_eq!(fake.count(), 0);
            // X saying no, and a return with no code.
            let said = member(&begun(&state).await.expect("an address"), "state");
            assert!(returned(&state, None, Some(&said), Some("access_denied"), at(0)).await.expect_err("denied").contains("X did not approve the app: access_denied"));
            assert_eq!(state.signing.stands(), (None, Some("X did not approve the app: access_denied".to_string())));
            // A good return: exchanged with the verifier, and X asked whose the tokens are.
            let address = begun(&state).await.expect("an address");
            assert_eq!(state.signing.stands(), (None, None));
            fake.answer(200, json!({ "token_type": "bearer", "access_token": "access-9", "refresh_token": "refresh-9", "expires_in": 7200, "scope": SCOPES }));
            fake.answer(200, json!({ "data": { "id": "100", "username": "alice", "name": "Alice" } }));
            assert_eq!(returned(&state, Some("code/2"), Some(&member(&address, "state")), None, at(0)).await, Ok("alice".to_string()));
            let asked = fake.asked.lock().expect("the fake").clone();
            assert_eq!((asked[0].path.as_str(), asked[0].authorization.as_str()), ("/oauth2/token", "Basic YXBwLTE6c2VjcmV0LTE="));
            assert!(asked[0].body.starts_with("grant_type=authorization_code&code=code%2F2&redirect_uri=http%3A%2F%2F127.0.0.1%3A14978%2Fx-psychological-operations%2Fcallback&code_verifier="), "{}", asked[0].body);
            // The verifier shown is the one whose hash X was given.
            assert_eq!(challenge(asked[0].body.rsplit('=').next().expect("the verifier")), member(&address, "code_challenge"));
            assert_eq!((asked[1].path.clone(), asked[1].authorization.as_str()), (calls::me(), "Bearer access-9"));
            // Rule 5: held, and not the agent's yet.
            assert_eq!(state.signing.stands(), (Some("alice".to_string()), None));
            let instance = state.store.instance(&state.client).await.expect("the database");
            assert_eq!(credentials::account(instance).await, Ok(None));
            // Not this one: forgotten.
            state.signing.forget();
            assert!(confirmed(&state, at(1)).await.expect_err("nothing held").contains("X has approved no account yet"));
            // Again, and confirmed: saved.
            let address = begun(&state).await.expect("an address");
            fake.answer(200, json!({ "access_token": "access-10", "expires_in": 7200 }));
            fake.answer(200, json!({ "data": { "id": "100", "username": "alice" } }));
            returned(&state, Some("code-3"), Some(&member(&address, "state")), None, at(10)).await.expect("approved");
            assert_eq!(confirmed(&state, at(20)).await, Ok("alice".to_string()));
            let account = credentials::account(instance).await.expect("read").expect("there");
            assert_eq!((account.user_id.as_str(), account.handle.as_str(), account.access_token.as_str(), account.refresh_token, account.expires_at, account.lapsed), ("100", "alice", "access-10", None, at(10 + 7200), false));
            assert_eq!(state.signing.stands(), (None, None));
            // An exchange X refuses is said, and kept for a person to be shown.
            let address = begun(&state).await.expect("an address");
            fake.answer(401, json!({ "error": "unauthorized_client", "error_description": "Missing valid authorization header" }));
            let why = returned(&state, Some("code-4"), Some(&member(&address, "state")), None, at(30)).await.expect_err("refused");
            assert!(why.contains("which is what a wrong client secret does") && why.contains("Missing valid authorization header"), "{why}");
            assert_eq!(state.signing.stands().1, Some(why));
        });
    }
}
