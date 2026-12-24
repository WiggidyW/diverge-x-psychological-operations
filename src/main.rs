//! X-Psychological-Operations: the tool an agent reads and writes on X
//! with, and ranks posts with.
//!
//! The program is an HTTP server on the container's loopback, at the
//! port [`diverge_sdk::container_proxy::inside::port()`] names, and
//! the proxy the provider puts beside it is its only caller:
//!
//! | path | what it is | where |
//! |---|---|---|
//! | `POST /register` | the registration, once | [`register`] |
//! | `/mcp` | the MCP server: the tools its agent calls | [`mcp`] |
//!
//! `--schema` prints the JSON Schema of the arguments it takes, which
//! is the `schema` of the image's `.diverge/DIVERGE.md`.
//!
//! # Listening first
//!
//! The proxy sends the registration once, the moment the container
//! starts, and a program that is not listening then has failed to
//! start. So the program listens before anything else.

mod arguments;
mod asks;
mod balance;
mod cache;
mod credentials;
mod credits;
mod civilization;
mod decisions;
mod deliver;
mod desktop;
mod feed;
mod frontend;
mod gate;
mod gather;
mod mcp;
mod money;
mod oauth;
mod page;
mod profile;
mod psyops;
mod queue;
mod rank;
mod read;
mod register;
mod run;
mod scroll;
mod state;
mod store;
mod write;
mod x;

use std::io::Write as _;
use std::sync::Arc;

use rmcp::transport::streamable_http_server::session::local::LocalSessionManager;
use rmcp::transport::{StreamableHttpServerConfig, StreamableHttpService};

use crate::arguments::Arguments;
use crate::state::State;

/// The image's name, as its MCP server states it. The same as `name`
/// in `.diverge/DIVERGE.md`.
const NAME: &str = "x-psychological-operations";

/// Set to `1`, the program is run by hand, under a bare container
/// engine with no Diverge beside it: it listens beyond the loopback,
/// takes its two databases from `X_TOOL_INSTANCE_DATABASE` and
/// `X_TOOL_IMAGE_DATABASE`, and calls X's API at `X_TOOL_X_API` where
/// that is set. It is for trying the image, and nothing else: none of
/// the three is read otherwise.
pub const BY_HAND: &str = "X_TOOL_BY_HAND";

/// The program: the server, or on `--schema`, the schema.
fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    match arguments.as_slice() {
        [] => {}
        ["--schema"] => return schema(),
        _ => {
            let _ = writeln!(std::io::stderr(), "usage: {NAME} [--schema]");
            std::process::exit(2);
        }
    }
    let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build().expect("the runtime could not be built");
    runtime.block_on(serve());
}

/// `--schema`: the JSON Schema of [`Arguments`] on stdout.
fn schema() {
    let text = serde_json::to_string_pretty(&schemars::schema_for!(Arguments)).expect("the schema is JSON");
    if let Err(error) = writeln!(std::io::stdout(), "{text}") {
        let _ = writeln!(std::io::stderr(), "{error}");
        std::process::exit(1);
    }
}

/// The server, for the container's life, bound on the loopback: the
/// proxy is the only thing that dials it, and it is beside it.
async fn serve() {
    let by_hand = std::env::var(BY_HAND).is_ok_and(|value| value == "1");
    let (store, x) = if by_hand { (store::Store::by_hand(), x::client::X::by_hand()) } else { (store::Store::default(), x::client::X::default()) };
    let state = Arc::new(State { store, x, ..State::default() });
    // The desktop waits for a person to look, and X's return for a
    // sign-in to come back.
    tokio::spawn(desktop::run(state.clone()));
    match tokio::net::TcpListener::bind(("127.0.0.1", oauth::PORT)).await {
        Ok(returning) => {
            let served = frontend::returning().with_state(state.clone());
            tokio::spawn(async move { axum::serve(returning, served).await });
        }
        Err(error) => {
            let _ = writeln!(std::io::stderr(), "X's return cannot be listened for on port {}, so no account can be signed in: {error}", oauth::PORT);
        }
    }
    // No MCP session ends for being idle, and none for being slow to
    // begin. rmcp's defaults end a session after five minutes in which
    // neither side sent anything, and one that is not initialized in
    // time. The only caller is the proxy, which keeps one session for
    // as long as it needs it: a session ends when the proxy ends it, or
    // the container does.
    let mut sessions = LocalSessionManager::default();
    sessions.session_config.keep_alive = None;
    sessions.session_config.init_timeout = None;
    let served = state.clone();
    let mcp = StreamableHttpService::new(move || Ok(mcp::Server(served.clone())), Arc::new(sessions), StreamableHttpServerConfig::default());
    let app = axum::Router::new().route("/register", axum::routing::post(register::register)).nest_service("/mcp", mcp).merge(frontend::routes()).with_state(state);
    // Run by hand, there is no proxy beside the program to reach it by.
    let address = if by_hand { "0.0.0.0" } else { "127.0.0.1" };
    let listener = tokio::net::TcpListener::bind((address, diverge_sdk::container_proxy::inside::port())).await.expect("the port could not be bound");
    axum::serve(listener, app).await.expect("the server stopped unexpectedly");
}

#[cfg(test)]
mod tests {
    use diverge_sdk::shared::containers::info::Document;

    use super::*;

    /// The image's `.diverge/DIVERGE.md` is one Diverge accepts, and
    /// says what the program says: its type, its name, and the schema
    /// of its arguments. A change to [`Arguments`] fails this until the
    /// document's `schema` is what `--schema` prints.
    #[test]
    fn the_document_agrees_with_the_program() {
        let document = Document::parse(include_str!("../.diverge/DIVERGE.md"), false).expect("the document is valid");
        let document = serde_json::to_value(&document).expect("the document is JSON");
        assert_eq!(document["type"], "tool");
        assert_eq!(document["name"], NAME);
        assert_eq!(document["schema"], serde_json::to_value(schemars::schema_for!(Arguments)).expect("the schema is JSON"));
        // Each agent has a tool of its own, and so an X account of its
        // own; and it runs only while something is asked of it.
        assert_eq!((document["scope"].clone(), document["mode"].clone()), (serde_json::json!("instance"), serde_json::json!("lazy")));
        // It has a frontend: the browser a person sets it up in.
        assert_eq!(document["frontend"], true);
        assert_eq!(document["memory"], 1_342_177_280u64);
    }
}
