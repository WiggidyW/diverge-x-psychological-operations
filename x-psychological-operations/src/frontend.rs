//! The frontend, beneath `/frontend`: the tool's browser, as a page,
//! with a panel over it that says what a person is to do.
//!
//! The page is a remote desktop. It shows the one display the
//! [`desktop`](crate::desktop) runs, with the browser on it, and
//! carries the person's keys and pointer to it. What the browser is
//! at, and what the panel says, is the tool's [`Mode`]: registering
//! the X App, signing the agent's account in, adding credits to the
//! App, or nothing, in which case the browser is X itself and there
//! is no panel.
//!
//! The rules:
//!
//! 1. **Whoever the civilization lets through is served.** The civilization judges
//!    its own `frontend` grant before a request ever comes here.
//!    Whoever may open the frontend may act as the agent's account.
//! 2. **Nothing a person does is detected.** The panel says what to
//!    do, offers what is pasted into X, takes what is brought back,
//!    and the person says when they are done.
//! 3. **The status never states a secret**: no client secret, and no
//!    token.
//! 4. **What a mode offers is refused in another**: the X App is taken
//!    only while this tool asks for it, and an approval only while it
//!    asks for the account. While credits are asked for, the browser
//!    is at X's console as it is when the App is registered, and the
//!    App is not taken: that mode offers a check of the balance, and
//!    nothing else.
//! 5. **Opening the page is what starts the desktop**: a person is
//!    counted for as long as their page's connection to the display is
//!    open.
//! 6. **X's return is not beneath `/frontend`.** It is the browser's
//!    own request, to the address X was told, which the program
//!    listens on beside its server: see [`returned`].

use axum::Json;
use axum::Router;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::response::{Html, Redirect, Response};
use axum::routing::{get, post};
use chrono::Utc;
use futures_util::{SinkExt as _, StreamExt as _};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tower_http::services::ServeDir;

use crate::desktop::{self, Viewer};
use crate::gate::Mode;
use crate::oauth;
use crate::state::Shared;

/// The page.
const PAGE: &str = include_str!("page.html");

/// Where the noVNC web client's files are, as Alpine's package
/// installed them.
const NOVNC: &str = "/usr/share/novnc";

/// What a person pastes into X's developer console as what the app is
/// for.
pub const DESCRIPTION: &str = "An app that lets agents on Diverge read and write on X through the X API, by the X-Psychological-Operations tool (https://github.com/WiggidyW/diverge-x-psychological-operations).";

/// What a person pastes into X's developer console as the app's
/// website.
pub const WEBSITE: &str = "https://github.com/WiggidyW/diverge-x-psychological-operations";

/// The frontend's routes.
pub fn routes() -> Router<Shared> {
    Router::new()
        .route("/frontend", get(|| async { Redirect::permanent("/frontend/") }))
        .route("/frontend/", get(|| async { Html(PAGE) }))
        .route("/frontend/status", get(status))
        .route("/frontend/vnc", get(socket))
        .route("/frontend/x-app", post(x_app))
        .route("/frontend/approve", post(approve))
        .route("/frontend/done", post(done))
        .route("/frontend/again", post(again))
        .route("/frontend/save", post(save))
        .route("/frontend/posted", post(posted))
        .route("/frontend/credited", post(credited))
        .nest_service("/frontend/novnc", ServeDir::new(NOVNC))
}

/// `GET /frontend/status`: what the page shows. Rule 3.
pub async fn status(State(state): State<Shared>) -> Json<Value> {
    let mode = *state.mode.borrow();
    let mut status = json!({ "mode": mode, "desktop": state.desktop.status(), "memory": desktop::memory().await });
    if let Ok(own) = state.own() {
        status["agent"] = json!(own.agent.name);
    }
    match mode {
        Mode::XApp => status["x_app"] = json!({ "description": DESCRIPTION, "website": WEBSITE, "callback": oauth::redirect() }),
        Mode::Account => {
            let (approved, failed) = state.signing.stands();
            status["account"] = json!({ "approved": approved, "failed": failed });
        }
        Mode::Scroll => status["scroll"] = json!(crate::scroll::shown(&state).await),
        Mode::Deliver => status["deliver"] = json!(crate::deliver::shown(&state).await),
        Mode::Credits => status["credits"] = json!(crate::credits::shown(&state)),
        Mode::Starting | Mode::Waiting | Mode::Idle => {}
    }
    Json(status)
}

/// What a panel's action answers: nothing, or why not.
type Acted = Result<Json<Value>, (StatusCode, Json<Value>)>;

/// Why an action was not done.
fn refused(status: StatusCode, why: String) -> (StatusCode, Json<Value>) {
    (status, Json(json!({ "error": why })))
}

/// Rule 4: an action of `mode`, where the tool is in it.
fn during(state: &Shared, mode: Mode) -> Result<(), (StatusCode, Json<Value>)> {
    if *state.mode.borrow() == mode {
        return Ok(());
    }
    Err(refused(StatusCode::CONFLICT, "this tool is not asking for that now: the page shows what it is asking for".to_string()))
}

/// What `POST /frontend/x-app` takes.
#[derive(Debug, Deserialize)]
pub struct XApp {
    client_id: String,
    client_secret: String,
}

/// `POST /frontend/x-app`: the X App, pasted, and Done. Rule 2.
pub async fn x_app(State(state): State<Shared>, Json(given): Json<XApp>) -> Acted {
    during(&state, Mode::XApp)?;
    oauth::registered(&state, &given.client_id, &given.client_secret, Utc::now()).await.map_err(|why| refused(StatusCode::BAD_REQUEST, why))?;
    Ok(Json(json!({})))
}

/// `POST /frontend/approve`: the browser is sent to X's approval page.
pub async fn approve(State(state): State<Shared>) -> Acted {
    during(&state, Mode::Account)?;
    let address = oauth::begun(&state).await.map_err(|why| refused(StatusCode::BAD_REQUEST, why))?;
    desktop::go(&address).await.map_err(|why| refused(StatusCode::SERVICE_UNAVAILABLE, why))?;
    Ok(Json(json!({})))
}

/// `POST /frontend/done`: the account X approved is the agent's.
pub async fn done(State(state): State<Shared>) -> Acted {
    during(&state, Mode::Account)?;
    let handle = oauth::confirmed(&state, Utc::now()).await.map_err(|why| refused(StatusCode::BAD_REQUEST, why))?;
    Ok(Json(json!({ "handle": handle })))
}

/// `POST /frontend/again`: the account X approved is not the one, and
/// the sign-in begins again.
pub async fn again(State(state): State<Shared>) -> Acted {
    during(&state, Mode::Account)?;
    state.signing.forget();
    let _ = desktop::go(desktop::SIGN_IN).await;
    Ok(Json(json!({})))
}

/// `POST /frontend/save`: the posts on the page the browser is at are
/// saved for the psyop that waits for them. Rule 2: nothing is saved
/// but when a person asks.
pub async fn save(State(state): State<Shared>) -> Acted {
    during(&state, Mode::Scroll)?;
    crate::scroll::saved(&state, Utc::now()).await.map(Json).map_err(|why| refused(StatusCode::BAD_REQUEST, why))
}

/// What `POST /frontend/posted` takes.
#[derive(Debug, Deserialize)]
pub struct Posted {
    /// The post the panel showed, as the status named it.
    id: u64,
}

/// `POST /frontend/posted`: a person posted the front one of the
/// write queue, and says so. Rule 2.
pub async fn posted(State(state): State<Shared>, Json(given): Json<Posted>) -> Acted {
    during(&state, Mode::Deliver)?;
    crate::deliver::posted(&state, given.id).await.map(Json).map_err(|why| refused(StatusCode::BAD_REQUEST, why))
}

/// `POST /frontend/credited`: a person says credits were added, and
/// the call that waits for them asks X at once. Rule 2. It takes
/// nothing, and changes nothing of the X App: rule 4.
pub async fn credited(State(state): State<Shared>) -> Acted {
    during(&state, Mode::Credits)?;
    crate::credits::checked(&state);
    Ok(Json(json!({})))
}

/// `GET /frontend/vnc`: the display's VNC connection, as a WebSocket.
async fn socket(State(state): State<Shared>, upgrade: WebSocketUpgrade) -> Response {
    upgrade.protocols(["binary"]).on_upgrade(move |socket| bridge(state, socket))
}

/// One page's connection to the display: rule 5. Where the tool has
/// no browser to show, there is no display to connect to, and the
/// connection is ended at once.
async fn bridge(state: Shared, socket: WebSocket) {
    if desktop::shown(*state.mode.borrow()).is_none() {
        return;
    }
    let _viewer = Viewer::came(&state.desktop);
    // The display is started by this person's coming, and takes a moment.
    let mut display = None;
    for _ in 0..200 {
        if let Ok(connected) = tokio::net::TcpStream::connect(("127.0.0.1", desktop::VNC_PORT)).await {
            display = Some(connected);
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    let Some(display) = display else { return };
    let (mut from_display, mut to_display) = display.into_split();
    let (mut to_page, mut from_page) = socket.split();
    let up = async {
        while let Some(Ok(message)) = from_page.next().await {
            match message {
                Message::Binary(bytes) => {
                    if to_display.write_all(&bytes).await.is_err() {
                        break;
                    }
                }
                Message::Close(_) => break,
                _ => {}
            }
        }
    };
    let down = async {
        let mut buffer = vec![0u8; 64 * 1024];
        loop {
            match from_display.read(&mut buffer).await {
                Ok(0) | Err(_) => break,
                Ok(read) => {
                    if to_page.send(Message::Binary(buffer[..read].to_vec().into())).await.is_err() {
                        break;
                    }
                }
            }
        }
    };
    tokio::select! {
        () = up => {}
        () = down => {}
    }
}

/// What X sends back with the browser.
#[derive(Debug, Deserialize)]
pub struct Returned {
    code: Option<String>,
    state: Option<String>,
    error: Option<String>,
}

/// Text, written into a page.
fn escaped(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// X's return: rule 6. What the browser is shown says what the panel
/// does, since the panel is where the person goes on.
pub async fn returned(State(state): State<Shared>, Query(said): Query<Returned>) -> Html<String> {
    let (title, body) = match oauth::returned(&state, said.code.as_deref(), said.state.as_deref(), said.error.as_deref(), Utc::now()).await {
        Ok(handle) => ("X approved the app".to_string(), format!("X approved this tool as @{}. In the panel, click Done if that is the account, or Not this account.", escaped(&handle))),
        Err(why) => ("The sign-in did not finish".to_string(), escaped(&why)),
    };
    Html(format!("<!doctype html><meta charset=\"utf-8\"><title>{title}</title><body style=\"font: 16px system-ui, sans-serif; margin: 3em; max-width: 40em\"><h1 style=\"font-size: 20px\">{title}</h1><p>{body}</p></body>"))
}

/// The routes X's return is served on, at the address X was told.
pub fn returning() -> Router<Shared> {
    Router::new().route(oauth::PATH, get(returned))
}

/// What an action of the panel says, for a test: its status, and its
/// body.
#[cfg(test)]
fn said(acted: Acted) -> (u16, Value) {
    match acted {
        Ok(Json(body)) => (200, body),
        Err((status, Json(body))) => (status.as_u16(), body),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::credentials::{self, seed};
    use crate::state::{block_on, faked};

    #[test]
    fn the_status_says_what_the_panel_needs_and_no_secret() {
        block_on(async {
            let Some((state, fake)) = faked("frontend_status").await else { return };
            seed(&state, true, None).await;
            // Rule 3: with an App there, nothing of it is stated in any mode.
            for mode in [Mode::Starting, Mode::Waiting, Mode::XApp, Mode::Account, Mode::Idle, Mode::Scroll, Mode::Deliver, Mode::Credits] {
                state.mode.send_replace(mode);
                let Json(status) = status(State(state.clone())).await;
                let text = status.to_string();
                assert!(!text.contains("secret-1") && !text.contains("app-1"), "{text}");
                assert_eq!((status["mode"].clone(), status["agent"].clone(), status["desktop"]["browser"].clone()), (json!(mode), json!("alice"), json!("stopped")));
            }
            state.mode.send_replace(Mode::XApp);
            let Json(status) = status(State(state.clone())).await;
            assert_eq!(status["x_app"], json!({ "description": DESCRIPTION, "website": WEBSITE, "callback": "http://127.0.0.1:14978/x-psychological-operations/callback" }));
            // While credits are asked for, it says how much, and nothing the X App is registered with.
            state.mode.send_replace(Mode::Credits);
            *state.credits.lock().expect("what is wanted") = Some(crate::credits::Wanted { balance: -30, minimum: 2500 });
            let Json(status) = super::status(State(state.clone())).await;
            assert_eq!((status["credits"].clone(), status.get("x_app")), (json!({ "balance": -0.03, "minimum": 2.5, "add": 2.53 }), None));
            *state.credits.lock().expect("what is wanted") = None;
            // An approved account is stated by its handle, and its tokens are not.
            state.mode.send_replace(Mode::Account);
            let address = oauth::begun(&state).await.expect("an address");
            let asked = address.split("state=").nth(1).expect("a state").split('&').next().expect("a state").to_string();
            fake.answer(200, json!({ "access_token": "access-9", "refresh_token": "refresh-9", "expires_in": 7200 }));
            fake.answer(200, json!({ "data": { "id": "100", "username": "alice" } }));
            let Html(shown) = returned(State(state.clone()), Query(Returned { code: Some("c".to_string()), state: Some(asked), error: None })).await;
            assert!(shown.contains("X approved this tool as @alice"), "{shown}");
            let Json(status) = super::status(State(state.clone())).await;
            assert_eq!(status["account"], json!({ "approved": "alice", "failed": null }));
            assert!(!status.to_string().contains("access-9") && !status.to_string().contains("refresh-9"));
            // What X sends back is written into the page as text.
            let Html(shown) = returned(State(state.clone()), Query(Returned { code: None, state: None, error: Some("<script>".to_string()) })).await;
            assert!(shown.contains("The sign-in did not finish") && !shown.contains("<script>"), "{shown}");
        });
    }

    #[test]
    fn what_a_mode_offers_is_refused_in_another() {
        block_on(async {
            let Some((state, fake)) = faked("frontend_modes").await else { return };
            let pasted = || Json(XApp { client_id: "abc".to_string(), client_secret: "s3cret".to_string() });
            // Rule 4.
            // The X App is not taken while credits are asked for, though the browser is at X's console then too.
            for mode in [Mode::Starting, Mode::Waiting, Mode::Account, Mode::Idle, Mode::Scroll, Mode::Deliver, Mode::Credits] {
                state.mode.send_replace(mode);
                assert_eq!(said(x_app(State(state.clone()), pasted()).await).0, 409, "{mode:?}");
            }
            // A check of the balance is taken only while credits are asked for, and is all that is.
            for mode in [Mode::Starting, Mode::Waiting, Mode::XApp, Mode::Account, Mode::Idle, Mode::Scroll, Mode::Deliver] {
                state.mode.send_replace(mode);
                assert_eq!(said(credited(State(state.clone())).await).0, 409, "{mode:?}");
            }
            assert!(!state.check.load(std::sync::atomic::Ordering::SeqCst));
            state.mode.send_replace(Mode::Credits);
            assert_eq!(said(credited(State(state.clone())).await), (200, json!({})));
            assert!(state.check.swap(false, std::sync::atomic::Ordering::SeqCst));
            assert_eq!((said(approve(State(state.clone())).await).0, said(save(State(state.clone())).await).0, said(posted(State(state.clone()), Json(Posted { id: 1 })).await).0), (409, 409, 409));
            for mode in [Mode::Starting, Mode::Waiting, Mode::XApp, Mode::Idle, Mode::Scroll, Mode::Deliver] {
                state.mode.send_replace(mode);
                assert_eq!((said(approve(State(state.clone())).await).0, said(done(State(state.clone())).await).0, said(again(State(state.clone())).await).0), (409, 409, 409), "{mode:?}");
            }
            // A Save is taken only while a psyop is scrolled for.
            for mode in [Mode::Starting, Mode::Waiting, Mode::XApp, Mode::Account, Mode::Idle, Mode::Deliver] {
                state.mode.send_replace(mode);
                assert_eq!(said(save(State(state.clone())).await).0, 409, "{mode:?}");
            }
            // And Posted only while the write queue is delivered.
            for mode in [Mode::Starting, Mode::Waiting, Mode::XApp, Mode::Account, Mode::Idle, Mode::Scroll] {
                state.mode.send_replace(mode);
                assert_eq!(said(posted(State(state.clone()), Json(Posted { id: 1 })).await).0, 409, "{mode:?}");
            }
            let image = state.store.image(&state.client).await.expect("the database");
            assert_eq!(credentials::app(image).await, Ok(None));
            // Rule 2: in its mode, an empty field is refused, and a filled one saved.
            state.mode.send_replace(Mode::XApp);
            let (code, why) = said(x_app(State(state.clone()), Json(XApp { client_id: "abc".to_string(), client_secret: " ".to_string() })).await);
            assert!(code == 400 && why["error"].as_str().expect("why").contains("the Client Secret is empty"));
            assert_eq!(said(x_app(State(state.clone()), pasted()).await), (200, json!({})));
            assert_eq!(credentials::app(image).await.expect("read").expect("there").client_id, "abc");
            // Done with no account approved is refused; with one, it is the agent's.
            state.mode.send_replace(Mode::Account);
            assert!(said(done(State(state.clone())).await).1["error"].as_str().expect("why").contains("X has approved no account yet"));
            let address = oauth::begun(&state).await.expect("an address");
            let asked = address.split("state=").nth(1).expect("a state").split('&').next().expect("a state").to_string();
            fake.answer(200, json!({ "access_token": "access-9", "expires_in": 7200 }));
            fake.answer(200, json!({ "data": { "id": "100", "username": "alice" } }));
            let _ = returned(State(state.clone()), Query(Returned { code: Some("c".to_string()), state: Some(asked), error: None })).await;
            assert_eq!(said(done(State(state.clone())).await), (200, json!({ "handle": "alice" })));
            let instance = state.store.instance(&state.client).await.expect("the database");
            assert_eq!(credentials::account(instance).await.expect("read").expect("there").handle, "alice");
        });
    }

    #[test]
    fn text_is_written_into_a_page_as_text() {
        assert_eq!(escaped("<b a=\"1\">&</b>"), "&lt;b a=&quot;1&quot;&gt;&amp;&lt;/b&gt;");
    }
}
