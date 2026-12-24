//! X's API, over HTTPS: a call made, and what X said of it.
//!
//! The rules:
//!
//! 1. **A call is the account's**, made with its access token. A
//!    token's renewal is the X App's, made with its client id and
//!    secret.
//! 2. **A success is its JSON**, or nothing where X answers nothing.
//! 3. **X saying to wait is its own failure**, with when X says the
//!    wait ends, where it says: see [`Failure::Wait`].
//! 4. **Any other answer that is no success is X's refusal**, with
//!    X's own words for it where it gives any.
//! 5. **A picture or a video is fetched from its address**, with no
//!    token: it is no call of the API.
//! 6. **A connection that does not open in 30 seconds, and one that
//!    says nothing for two minutes, is given up on.** Nothing else is
//!    timed.

use std::fmt;
use std::time::Duration;

use chrono::{DateTime, Utc};
use reqwest::{Method, Response, StatusCode};
use serde_json::Value;

/// X's API, where it is.
pub const BASE: &str = "https://api.x.com/2";

/// Why a call has no answer.
#[derive(Debug, Clone, PartialEq)]
pub enum Failure {
    /// X is not set up, or the account must be signed in again: what
    /// is missing.
    NotSetUp(String),
    /// What is left of the quota does not cover the call.
    Quota(String),
    /// The X App's credit balance does not cover the call.
    Balance(String),
    /// X says to wait: rule 3.
    Wait {
        /// When X says the wait ends, where it says.
        until: Option<DateTime<Utc>>,
    },
    /// X refused: rule 4.
    Refused {
        /// The status X answered.
        status: u16,
        /// X's words for it.
        why: String,
    },
    /// Something else failed: the connection, the database, an answer
    /// that is not what X's answers are.
    Broken(String),
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Failure::NotSetUp(what) | Failure::Quota(what) | Failure::Balance(what) | Failure::Broken(what) => f.write_str(what),
            Failure::Wait { until: Some(until) } => write!(f, "X says to wait: it takes no more of this call until {}", until.to_rfc3339_opts(chrono::SecondsFormat::Secs, true)),
            Failure::Wait { until: None } => f.write_str("X says to wait: it takes no more of this call for now, and does not say until when"),
            Failure::Refused { status, why } => write!(f, "X refused, with status {status}: {why}"),
        }
    }
}

impl From<String> for Failure {
    fn from(why: String) -> Failure {
        Failure::Broken(why)
    }
}

/// What X answers a renewal: rule 1.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Renewed {
    /// The new access token.
    pub access_token: String,
    /// The new refresh token, where X rotated it.
    pub refresh_token: Option<String>,
    /// How many seconds the access token lasts.
    pub expires_in: i64,
}

/// A value, written into an address or a form.
pub fn encoded(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(char::from(byte)),
            byte => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// X's API: one client, and where the API is.
pub struct X {
    http: reqwest::Client,
    /// Where the API is: [`BASE`], or in a test, a server of the
    /// test's own.
    pub base: String,
}

impl Default for X {
    fn default() -> X {
        X::at(BASE.to_string())
    }
}

impl X {
    /// X's API for a program run by hand: at the address
    /// `X_TOOL_X_API` names, where it names one, and otherwise X's
    /// own. It is for trying the image against something that plays
    /// X's part. See [`BY_HAND`](crate::BY_HAND).
    pub fn by_hand() -> X {
        std::env::var("X_TOOL_X_API").map_or_else(|_| X::default(), X::at)
    }

    /// X's API at `base`.
    pub fn at(base: String) -> X {
        // Rule 6.
        let http = reqwest::Client::builder().connect_timeout(Duration::from_secs(30)).read_timeout(Duration::from_secs(120)).build().unwrap_or_default();
        X { http, base }
    }

    /// What X said: rules 2 to 4.
    async fn said(response: Result<Response, reqwest::Error>) -> Result<Value, Failure> {
        let response = response.map_err(|error| Failure::Broken(format!("X could not be reached: {error}")))?;
        let status = response.status();
        // Rule 3.
        if status == StatusCode::TOO_MANY_REQUESTS {
            let until = response.headers().get("x-rate-limit-reset").and_then(|value| value.to_str().ok()).and_then(|value| value.parse::<i64>().ok()).and_then(|seconds| DateTime::from_timestamp(seconds, 0));
            return Err(Failure::Wait { until });
        }
        let text = response.text().await.map_err(|error| Failure::Broken(format!("X's answer could not be read: {error}")))?;
        let body: Option<Value> = serde_json::from_str(&text).ok();
        // Rule 4.
        if !status.is_success() {
            let words = |name: &str| body.as_ref().and_then(|body| body.get(name)).and_then(Value::as_str).map(str::to_string);
            let why = match (words("detail").or_else(|| words("error_description")), words("title").or_else(|| words("error"))) {
                (Some(detail), Some(title)) => format!("{title}: {detail}"),
                (Some(only), None) | (None, Some(only)) => only,
                (None, None) => text.chars().take(500).collect(),
            };
            return Err(Failure::Refused { status: status.as_u16(), why });
        }
        // Rule 2.
        match body {
            Some(body) => Ok(body),
            None if text.trim().is_empty() => Ok(Value::Null),
            None => Err(Failure::Broken("X answered something that is not JSON".to_string())),
        }
    }

    /// Read `path`, which begins with `/` and holds its query, as the
    /// account whose `token` this is.
    pub async fn get(&self, token: &str, path: &str) -> Result<Value, Failure> {
        X::said(self.http.get(format!("{}{path}", self.base)).bearer_auth(token).send().await).await
    }

    /// Do `method` at `path` with `body`, as the account whose `token`
    /// this is.
    pub async fn send(&self, token: &str, method: Method, path: &str, body: Option<&Value>) -> Result<Value, Failure> {
        let request = self.http.request(method, format!("{}{path}", self.base)).bearer_auth(token);
        let request = match body {
            Some(body) => request.header("content-type", "application/json").body(body.to_string()),
            None => request,
        };
        X::said(request.send().await).await
    }

    /// Renew an account's tokens with its `refresh` token, as the X
    /// App: rule 1.
    pub async fn renew(&self, client_id: &str, client_secret: &str, refresh: &str) -> Result<Renewed, Failure> {
        let form = format!("grant_type=refresh_token&refresh_token={}&client_id={}", encoded(refresh), encoded(client_id));
        let request = self.http.post(format!("{}/oauth2/token", self.base)).basic_auth(client_id, Some(client_secret)).header("content-type", "application/x-www-form-urlencoded").body(form);
        X::tokens(X::said(request.send().await).await?)
    }

    /// Exchange X's approval of an account, `code`, for its tokens, as
    /// the X App: rule 1. `verifier` is what the approval was asked
    /// with, and `redirect` where X was told to send the browser back.
    pub async fn exchange(&self, client_id: &str, client_secret: &str, code: &str, verifier: &str, redirect: &str) -> Result<Renewed, Failure> {
        let form = format!("grant_type=authorization_code&code={}&redirect_uri={}&code_verifier={}", encoded(code), encoded(redirect), encoded(verifier));
        let request = self.http.post(format!("{}/oauth2/token", self.base)).basic_auth(client_id, Some(client_secret)).header("content-type", "application/x-www-form-urlencoded").body(form);
        X::tokens(X::said(request.send().await).await?)
    }

    /// The tokens in what X answered.
    fn tokens(body: Value) -> Result<Renewed, Failure> {
        let text = |name: &str| body.get(name).and_then(Value::as_str).map(str::to_string);
        match (text("access_token"), body.get("expires_in").and_then(Value::as_i64)) {
            (Some(access_token), Some(expires_in)) => Ok(Renewed { access_token, refresh_token: text("refresh_token"), expires_in }),
            _ => Err(Failure::Broken("X answered with no access token, or no time it lasts".to_string())),
        }
    }

    /// The bytes at `url`, and the type they are said to be: rule 5.
    pub async fn fetch(&self, url: &str) -> Result<(Vec<u8>, Option<String>), Failure> {
        let response = self.http.get(url).send().await.map_err(|error| Failure::Broken(format!("the attachment could not be reached: {error}")))?;
        let status = response.status();
        if !status.is_success() {
            return Err(Failure::Refused { status: status.as_u16(), why: "the attachment's address answered no attachment".to_string() });
        }
        let kind = response.headers().get("content-type").and_then(|value| value.to_str().ok()).map(|kind| kind.split(';').next().unwrap_or(kind).trim().to_string());
        let bytes = response.bytes().await.map_err(|error| Failure::Broken(format!("the attachment could not be read: {error}")))?;
        Ok((bytes.to_vec(), kind))
    }
}

/// X's part, played by a test: a server that keeps what it was asked
/// and answers what the test gave it, in order.
#[cfg(test)]
pub mod fake {
    use std::collections::VecDeque;
    use std::sync::{Arc, Mutex, PoisonError};

    use axum::body::Bytes;
    use axum::extract::State;
    use axum::http::{HeaderMap, HeaderValue, Method, Uri};
    use axum::response::IntoResponse;

    use super::*;

    /// One call the fake was asked.
    #[derive(Debug, Clone, PartialEq)]
    pub struct Asked {
        /// Its method.
        pub method: String,
        /// Its path and query, as they were sent.
        pub path: String,
        /// Its `authorization`.
        pub authorization: String,
        /// Its body, as text.
        pub body: String,
    }

    /// What the fake answers one call.
    pub struct Answer {
        status: u16,
        reset: Option<i64>,
        body: Vec<u8>,
        kind: &'static str,
    }

    /// X, faked.
    #[derive(Default)]
    pub struct Fake {
        /// Every call asked, in order.
        pub asked: Mutex<Vec<Asked>>,
        /// What the next calls are answered, in order. A call with
        /// nothing left to answer it is answered `500`.
        pub answers: Mutex<VecDeque<Answer>>,
    }

    impl Fake {
        /// Answer the next call `status`, with `body`.
        pub fn answer(&self, status: u16, body: Value) {
            self.answers.lock().unwrap_or_else(PoisonError::into_inner).push_back(Answer { status, reset: None, body: body.to_string().into_bytes(), kind: "application/json" });
        }

        /// Answer the next call that X says to wait, until `reset`.
        pub fn wait(&self, reset: i64) {
            self.answers.lock().unwrap_or_else(PoisonError::into_inner).push_back(Answer { status: 429, reset: Some(reset), body: Vec::new(), kind: "application/json" });
        }

        /// Answer the next call `bytes`, said to be `kind`.
        pub fn bytes(&self, bytes: &[u8], kind: &'static str) {
            self.answers.lock().unwrap_or_else(PoisonError::into_inner).push_back(Answer { status: 200, reset: None, body: bytes.to_vec(), kind });
        }

        /// Every call asked so far, as `METHOD path`.
        pub fn calls(&self) -> Vec<String> {
            self.asked.lock().unwrap_or_else(PoisonError::into_inner).iter().map(|asked| format!("{} {}", asked.method, asked.path)).collect()
        }

        /// How many calls were asked so far.
        pub fn count(&self) -> usize {
            self.asked.lock().unwrap_or_else(PoisonError::into_inner).len()
        }
    }

    async fn serve(State(fake): State<Arc<Fake>>, method: Method, uri: Uri, headers: HeaderMap, body: Bytes) -> impl IntoResponse {
        let authorization = headers.get("authorization").and_then(|value| value.to_str().ok()).unwrap_or_default().to_string();
        let path = uri.path_and_query().map_or_else(|| uri.path().to_string(), |path| path.as_str().to_string());
        fake.asked.lock().unwrap_or_else(PoisonError::into_inner).push(Asked { method: method.to_string(), path, authorization, body: String::from_utf8_lossy(&body).into_owned() });
        let answer = fake.answers.lock().unwrap_or_else(PoisonError::into_inner).pop_front();
        let Some(answer) = answer else {
            return (axum::http::StatusCode::INTERNAL_SERVER_ERROR, HeaderMap::new(), b"the test gave no answer for this call".to_vec());
        };
        let mut headers = HeaderMap::new();
        headers.insert("content-type", HeaderValue::from_static(answer.kind));
        if let Some(reset) = answer.reset {
            headers.insert("x-rate-limit-reset", HeaderValue::from_str(&reset.to_string()).expect("a number"));
        }
        (axum::http::StatusCode::from_u16(answer.status).expect("a status"), headers, answer.body)
    }

    /// A fake X, listening, and where: the base its client is made at.
    pub async fn started() -> (Arc<Fake>, String) {
        let fake = Arc::new(Fake::default());
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0)).await.expect("a port");
        let base = format!("http://{}", listener.local_addr().expect("an address"));
        let app = axum::Router::new().fallback(serve).with_state(fake.clone());
        tokio::spawn(async move { axum::serve(listener, app).await.expect("the fake served") });
        (fake, base)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_value_is_written_into_an_address() {
        assert_eq!(encoded("from:vitalik -is:retweet #eth & \"x\" é"), "from%3Avitalik%20-is%3Aretweet%20%23eth%20%26%20%22x%22%20%C3%A9");
        assert_eq!(encoded("AZaz09-_.~"), "AZaz09-_.~");
    }

    #[test]
    fn x_is_asked_and_what_it_says_is_read() {
        tokio::runtime::Builder::new_multi_thread().enable_all().build().expect("a runtime").block_on(async {
            let (fake, base) = fake::started().await;
            let x = X::at(base.clone());
            // Rule 2: a success is its JSON, or nothing.
            fake.answer(200, json!({ "data": { "id": "1" } }));
            assert_eq!(x.get("token-a", "/tweets/1?x=y").await, Ok(json!({ "data": { "id": "1" } })));
            fake.bytes(b"", "application/json");
            assert_eq!(x.send("token-a", Method::DELETE, "/users/1/following/2", None).await, Ok(Value::Null));
            fake.answer(201, json!({ "data": { "id": "9" } }));
            assert_eq!(x.send("token-a", Method::POST, "/tweets", Some(&json!({ "text": "hi" }))).await, Ok(json!({ "data": { "id": "9" } })));
            // Rule 3.
            fake.wait(1_800_000_000);
            assert_eq!(x.get("token-a", "/tweets/1").await, Err(Failure::Wait { until: DateTime::from_timestamp(1_800_000_000, 0) }));
            // Rule 4: X's words, where it gives any.
            fake.answer(403, json!({ "title": "Forbidden", "detail": "You are not allowed because of the conversation's rules.", "status": 403 }));
            let refused = x.send("token-a", Method::POST, "/tweets", Some(&json!({}))).await.expect_err("refused");
            assert_eq!(refused, Failure::Refused { status: 403, why: "Forbidden: You are not allowed because of the conversation's rules.".to_string() });
            assert_eq!(refused.to_string(), "X refused, with status 403: Forbidden: You are not allowed because of the conversation's rules.");
            // Rule 1: the account's token, and for a renewal the App's own.
            fake.answer(200, json!({ "access_token": "new-a", "refresh_token": "new-r", "expires_in": 7200, "token_type": "bearer" }));
            assert_eq!(x.renew("app id", "app secret", "old r/1").await, Ok(Renewed { access_token: "new-a".to_string(), refresh_token: Some("new-r".to_string()), expires_in: 7200 }));
            fake.answer(400, json!({ "error": "invalid_request", "error_description": "Value passed for the token was invalid." }));
            assert_eq!(x.renew("app id", "app secret", "old").await.expect_err("refused").to_string(), "X refused, with status 400: invalid_request: Value passed for the token was invalid.");
            // Rule 5.
            fake.bytes(&[0xff, 0xd8, 0xff], "image/jpeg");
            assert_eq!(x.fetch(&format!("{base}/media/a.jpg")).await, Ok((vec![0xff, 0xd8, 0xff], Some("image/jpeg".to_string()))));
            let asked = fake.asked.lock().expect("the fake").clone();
            assert_eq!(fake.calls(), ["GET /tweets/1?x=y", "DELETE /users/1/following/2", "POST /tweets", "GET /tweets/1", "POST /tweets", "POST /oauth2/token", "POST /oauth2/token", "GET /media/a.jpg"]);
            assert_eq!((asked[0].authorization.as_str(), asked[2].body.as_str()), ("Bearer token-a", r#"{"text":"hi"}"#));
            // `app id:app secret`, in base 64.
            assert_eq!((asked[5].authorization.as_str(), asked[5].body.as_str()), ("Basic YXBwIGlkOmFwcCBzZWNyZXQ=", "grant_type=refresh_token&refresh_token=old%20r%2F1&client_id=app%20id"));
            assert_eq!(asked[7].authorization, "");
            // An X that cannot be reached.
            assert!(X::at("http://127.0.0.1:1".to_string()).get("t", "/tweets/1").await.expect_err("nothing there").to_string().contains("X could not be reached"));
        });
    }
}
