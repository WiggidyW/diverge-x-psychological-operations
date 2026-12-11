//! The MCP server at `/mcp`: the tools an agent calls.
//!
//! To add a tool: a parameters type, an entry in [`all`], and an arm
//! in [`answer`].

use std::sync::Arc;

use chrono::Utc;
use rmcp::model::{CallToolRequestParams, CallToolResponse, CallToolResult, ContentBlock, Implementation, JsonObject, ListToolsResult, PaginatedRequestParams, ServerCapabilities, ServerConfig, Tool};
use rmcp::service::RequestContext;
use rmcp::{ErrorData, RoleServer, ServerHandler};
use schemars::JsonSchema;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::NAME;
use crate::cache::age;
use crate::read::{self, Posts};
use crate::state::Shared;
use crate::write::{self, Act, Posting};

/// What a tool with no parameters takes.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Nothing {}

/// What `get_me` takes.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Me {
    /// How old, in seconds, an answer from the cache may be. Absent,
    /// 900. `0` always asks X. 86400 at most.
    #[serde(default)]
    pub max_age_seconds: Option<u64>,
}

/// What `get_post` takes.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OfPost {
    /// The post's id.
    pub post_id: String,
    /// How old, in seconds, an answer from the cache may be. Absent,
    /// 900. `0` always asks X. 86400 at most.
    #[serde(default)]
    pub max_age_seconds: Option<u64>,
}

/// What `search_posts` takes.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Search {
    /// What to search for, as X writes a query: `from:handle`,
    /// `-is:retweet`, `"a phrase"`, `#tag`, `lang:en`.
    pub query: String,
    /// How many posts to ask X for: from 10 to 100. Absent, 20.
    #[serde(default)]
    pub count: Option<u64>,
    /// The `next` of the page before, to have the page after it.
    #[serde(default)]
    pub after: Option<String>,
    /// How old, in seconds, an answer from the cache may be. Absent,
    /// 900. `0` always asks X. 86400 at most.
    #[serde(default)]
    pub max_age_seconds: Option<u64>,
}

/// What `list_replies` takes.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Replies {
    /// The post's id.
    pub post_id: String,
    /// How many posts of the conversation to ask X for: from 10 to
    /// 100. Absent, 20.
    #[serde(default)]
    pub count: Option<u64>,
    /// The `next` of the page before, to have the page after it.
    #[serde(default)]
    pub after: Option<String>,
    /// How old, in seconds, an answer from the cache may be. Absent,
    /// 900. `0` always asks X. 86400 at most.
    #[serde(default)]
    pub max_age_seconds: Option<u64>,
}

/// What `list_mentions`, `list_timeline` and `list_bookmarks` take.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Page {
    /// How many posts to ask X for: 100 at most. Absent, 20.
    #[serde(default)]
    pub count: Option<u64>,
    /// The `next` of the page before, to have the page after it.
    #[serde(default)]
    pub after: Option<String>,
    /// How old, in seconds, an answer from the cache may be. Absent,
    /// 900. `0` always asks X. 86400 at most.
    #[serde(default)]
    pub max_age_seconds: Option<u64>,
}

/// What `get_user` takes.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OfUser {
    /// The user's handle, with or without its `@`.
    pub handle: String,
    /// How old, in seconds, an answer from the cache may be. Absent,
    /// 900. `0` always asks X. 86400 at most.
    #[serde(default)]
    pub max_age_seconds: Option<u64>,
}

/// What `list_following` and `list_followers` take.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Users {
    /// The user's handle, with or without its `@`.
    pub handle: String,
    /// How many users to ask X for: 100 at most. Absent, 20.
    #[serde(default)]
    pub count: Option<u64>,
    /// The `next` of the page before, to have the page after it.
    #[serde(default)]
    pub after: Option<String>,
    /// How old, in seconds, an answer from the cache may be. Absent,
    /// 900. `0` always asks X. 86400 at most.
    #[serde(default)]
    pub max_age_seconds: Option<u64>,
}

/// What `open_attachment` takes.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Attachment {
    /// The post's id.
    pub post_id: String,
    /// The picture's or the video's address, as `get_post` stated it
    /// among that post's `media`.
    pub url: String,
    /// How old, in seconds, the post from the cache may be. Absent,
    /// 900. `0` always asks X. 86400 at most.
    #[serde(default)]
    pub max_age_seconds: Option<u64>,
}

/// What `create_post` takes.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Text {
    /// What to post: 1 to 280 characters.
    pub text: String,
}

/// What `reply_to_post` and `quote_post` take.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TextOn {
    /// The post's id.
    pub post_id: String,
    /// What to post: 1 to 280 characters.
    pub text: String,
}

/// What `like_post`, `repost_post` and `bookmark_post` take.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct On {
    /// The post's id.
    pub post_id: String,
}

/// What `follow_user` and `unfollow_user` take.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Handle {
    /// The user's handle, with or without its `@`.
    pub handle: String,
}

/// What every tool that writes to X says of money.
const WRITES: &str = "It is charged when X takes it, and the answer states `cost` and `left`, of this agent's quota for 24 hours, in US dollars. One the quota would not cover is refused, and one X refuses is an error with X's reason, which costs nothing.";

/// What every tool that reads X says of money and of the cache.
const READS: &str = "Answered from the cache where it holds what X answered this same call no longer ago than `max_age_seconds`, 900 where absent, which costs nothing; every agent of this tool shares the cache. \
                     Otherwise X is asked, and charges for each post and each user it gives back, once in a UTC day. The answer states `cost` and `left`, of this agent's quota for 24 hours, in US dollars, and `cached` and `fetched`. A call the quota would not cover at its most is refused.";

/// What every tool that lists says of its pages.
const PAGES: &str = "`count` is how many to ask X for. `next`, where there is one, is given as `after` to have the page after; X gives no way back.";

/// Every tool, as `tools/list` states them.
///
/// A description is what an agent reads to decide whether to call the
/// tool and how: say what it does, what it answers and what it keeps.
pub fn all() -> Vec<Tool> {
    vec![
        tool::<Me>("get_me", &format!("The X account this agent is: its `id`, its `handle`, its `name`. Costs 0.010. {READS}")),
        tool::<OfPost>(
            "get_post",
            &format!("One post of X, by its `post_id`: its `id`, its `author`'s handle and `author_name`, its `text`, when it was made as `created_at`, its `likes`, `reposts`, `replies`, `quotes` and `views`, its `media`, each a picture or a video with its `type` and `url`, and the post it is `in_reply_to`, `quoted` or `reposted`. Costs 0.005, and 0.010 for its author. {READS}"),
        ),
        tool::<Replies>(
            "list_replies",
            &format!("The direct replies to a post, made in the last seven days, newest first, as `posts`, each as `get_post` states one. X is asked for the post's conversation and charges for all of it, 0.005 a post and 0.010 an author; the replies to the post itself are answered. {PAGES} {READS}"),
        ),
        tool::<Search>("search_posts", &format!("X's recent search, the last seven days, for `query`, as X writes a query: newest first, as `posts`, each as `get_post` states one. Costs 0.005 for each post and 0.010 for each author. {PAGES} {READS}")),
        tool::<Page>("list_mentions", &format!("The posts that mention this account, newest first, as `posts`, each as `get_post` states one. `count` is 5 at least. Costs 0.005 for each post and 0.010 for each author. {PAGES} {READS}")),
        tool::<Page>("list_timeline", &format!("This account's home timeline, newest first, as `posts`, each as `get_post` states one. Costs 0.005 for each post and 0.010 for each author. {PAGES} {READS}")),
        tool::<OfUser>("get_user", &format!("A user of X, by its `handle`: its `id`, its `handle`, its `name`, its `bio`, its `picture`'s address, how many it is `following` and has as `followers`, and whether it is `protected`. Costs 0.010. {READS}")),
        tool::<Users>("list_following", &format!("The accounts a user follows, as `users`, each as `get_user` states one, and `of`, the user. Costs 0.010 for each user, and 0.010 for the user asked of. {PAGES} {READS}")),
        tool::<Users>("list_followers", &format!("The accounts that follow a user, as `users`, each as `get_user` states one, and `of`, the user. Costs 0.010 for each user, and 0.010 for the user asked of. {PAGES} {READS}")),
        tool::<Page>("list_bookmarks", &format!("This account's bookmarked posts, as `posts`, each as `get_post` states one. Costs 0.005 for each post and 0.010 for each author. {PAGES} {READS}")),
        tool::<Attachment>(
            "open_attachment",
            "A picture or a video of a post, as content to look at. `url` is one `get_post` stated among that post's `media`: its `url`, or a video's `preview`. Answers content: first a text block of JSON with the `post_id`, the `url`, its `type`, its `bytes`, and what reading the post cost; then the picture or the video itself. \
             The post is read as `get_post` reads it, from the cache where it can be. The picture or video is fetched from its address, which X does not charge for, and is not kept. An address that is not one of the post's is refused.",
        ),
        tool::<Text>("create_post", &format!("Post `text` on X as this account, 1 to 280 characters, and answer the post's `id`. Costs 0.015, or 0.200 where `text` holds a link, which is anything X would make one of: an address, or a name with a dot in it, as `example.com`. {WRITES}")),
        tool::<TextOn>("reply_to_post", &format!("Reply to a post with `text`, 1 to 280 characters, and answer the reply's `id`. A post is replied to once: a second reply is refused, and costs nothing. Costs 0.015, or 0.200 where `text` holds a link. {WRITES}")),
        tool::<TextOn>("quote_post", &format!("Quote a post with `text`, 1 to 280 characters, and answer the quote's `id`. A post is quoted or reposted once, and not both: another is refused, and costs nothing. Costs 0.015, or 0.200 where `text` holds a link. {WRITES}")),
        tool::<On>("like_post", &format!("Like a post. A post is liked once: a second like is refused, and costs nothing. Costs 0.015. {WRITES}")),
        tool::<On>("repost_post", &format!("Repost a post. A post is quoted or reposted once, and not both: another is refused, and costs nothing. Costs 0.015. {WRITES}")),
        tool::<On>("bookmark_post", &format!("Bookmark a post. Costs 0.005. {WRITES}")),
        tool::<Handle>("follow_user", &format!("Follow a user, by its `handle`. A user is followed once, until it is unfollowed: a second follow is refused, and costs nothing. Costs 0.015, and 0.010 for reading the user where the cache does not have it. {WRITES}")),
        tool::<Handle>("unfollow_user", &format!("Unfollow a user, by its `handle`, which may then be followed again. Costs 0.010, and 0.010 for reading the user where the cache does not have it. {WRITES}")),
        tool::<Nothing>(
            "get_status",
            "This tool's status. It takes nothing. Answers `set_up`, whether X can be called, and where it cannot, `missing`: the X App, the account, or both. Then the `account`'s handle, the `quota`, what was `spent` in the last 24 hours and what is `left`, in US dollars, `frees`, when the oldest of that spending leaves the 24 hours, and `queued`, how many posts are in the queue. \
             It calls X for nothing and costs nothing. Where X is not set up, no tool here can set it up.",
        ),
    ]
}

/// What a tool answers: a value, or content as it is.
enum Answered {
    /// A value, answered as structure.
    Value(Value),
    /// Content, answered as it is.
    Content(Vec<ContentBlock>),
}

/// Do what the tool `name` does with `arguments`.
async fn answer(state: &Shared, name: &str, arguments: JsonObject) -> Result<Answered, String> {
    let now = Utc::now();
    let value = |answered: Result<Value, crate::x::client::Failure>| answered.map(Answered::Value).map_err(|failure| failure.to_string());
    match name {
        "get_me" => value(read::get_me(state, age(parameters::<Me>(arguments)?.max_age_seconds)?, now).await),
        "get_post" => {
            let OfPost { post_id, max_age_seconds } = parameters(arguments)?;
            value(read::get_post(state, &post_id, age(max_age_seconds)?, now).await)
        }
        "list_replies" => {
            let Replies { post_id, count, after, max_age_seconds } = parameters(arguments)?;
            value(read::list_posts(state, name, Posts::Replies(&post_id), count, after.as_deref(), age(max_age_seconds)?, now).await)
        }
        "search_posts" => {
            let Search { query, count, after, max_age_seconds } = parameters(arguments)?;
            if query.trim().is_empty() {
                return Err("`query` is what to search for, and is empty".to_string());
            }
            value(read::list_posts(state, name, Posts::Search(&query), count, after.as_deref(), age(max_age_seconds)?, now).await)
        }
        "list_mentions" | "list_timeline" | "list_bookmarks" => {
            let Page { count, after, max_age_seconds } = parameters(arguments)?;
            let list = match name {
                "list_mentions" => Posts::Mentions,
                "list_timeline" => Posts::Timeline,
                _ => Posts::Bookmarks,
            };
            value(read::list_posts(state, name, list, count, after.as_deref(), age(max_age_seconds)?, now).await)
        }
        "get_user" => {
            let OfUser { handle, max_age_seconds } = parameters(arguments)?;
            value(read::get_user(state, &handle, age(max_age_seconds)?, now).await)
        }
        "list_following" | "list_followers" => {
            let Users { handle, count, after, max_age_seconds } = parameters(arguments)?;
            value(read::list_users(state, name == "list_followers", &handle, count, after.as_deref(), age(max_age_seconds)?, now).await)
        }
        "open_attachment" => {
            let Attachment { post_id, url, max_age_seconds } = parameters(arguments)?;
            read::open_attachment(state, &post_id, &url, age(max_age_seconds)?, now).await.map(Answered::Content).map_err(|failure| failure.to_string())
        }
        "create_post" => value(write::post(state, Posting::New, &parameters::<Text>(arguments)?.text, now).await),
        "reply_to_post" | "quote_post" => {
            let TextOn { post_id, text } = parameters(arguments)?;
            let posting = if name == "reply_to_post" { Posting::Reply(&post_id) } else { Posting::Quote(&post_id) };
            value(write::post(state, posting, &text, now).await)
        }
        "like_post" | "repost_post" | "bookmark_post" => {
            let act = match name {
                "like_post" => Act::Like,
                "repost_post" => Act::Repost,
                _ => Act::Bookmark,
            };
            value(write::act(state, act, &parameters::<On>(arguments)?.post_id, now).await)
        }
        "follow_user" | "unfollow_user" => value(write::follow(state, &parameters::<Handle>(arguments)?.handle, name == "unfollow_user", now).await),
        "get_status" => {
            let Nothing {} = parameters(arguments)?;
            value(read::get_status(state, now).await)
        }
        _ => Err(format!("there is no tool named {name}")),
    }
}

/// Call the tool `name` with `arguments`. A tool's own failure is its
/// error result, for the agent to read.
async fn call(state: &Shared, name: &str, arguments: JsonObject) -> CallToolResult {
    match answer(state, name, arguments).await {
        Ok(Answered::Value(value)) => CallToolResult::structured(value),
        Ok(Answered::Content(content)) => CallToolResult::success(content),
        Err(why) => CallToolResult::error(vec![ContentBlock::text(why)]),
    }
}

/// A tool, its input schema the JSON Schema of its parameters.
fn tool<P: JsonSchema>(name: &'static str, description: &str) -> Tool {
    let schema = serde_json::to_value(schemars::schema_for!(P)).ok().and_then(|value| value.as_object().cloned()).unwrap_or_default();
    Tool::new(name, description.to_string(), Arc::new(schema))
}

/// The call's arguments, read as the tool's parameters.
fn parameters<P: DeserializeOwned>(arguments: JsonObject) -> Result<P, String> {
    serde_json::from_value(Value::Object(arguments)).map_err(|error| format!("the parameters are not what this tool takes: {error}"))
}

/// The MCP server: one for each session the proxy opens, all sharing
/// the container's state.
#[derive(Clone)]
pub struct Server(pub Shared);

impl ServerHandler for Server {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build()).with_server_info(Implementation::new(NAME, env!("CARGO_PKG_VERSION")))
    }

    async fn list_tools(&self, _request: Option<PaginatedRequestParams>, _context: RequestContext<RoleServer>) -> Result<ListToolsResult, ErrorData> {
        Ok(ListToolsResult::with_all_items(all()))
    }

    async fn call_tool(&self, request: CallToolRequestParams, _context: RequestContext<RoleServer>) -> Result<CallToolResponse, ErrorData> {
        if !all().iter().any(|tool| tool.name == request.name) {
            return Err(ErrorData::invalid_params(format!("there is no tool named {}", request.name), None));
        }
        Ok(CallToolResponse::from(call(&self.0, &request.name, request.arguments.clone().unwrap_or_default()).await))
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::state::{block_on, faked};

    #[test]
    fn every_tool_is_named_once_and_no_description_breaks_a_line() {
        let all = all();
        let mut names: Vec<&str> = all.iter().map(|tool| tool.name.as_ref()).collect();
        assert_eq!(names.len(), 20);
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), all.len());
        for tool in &all {
            let description = tool.description.as_deref().unwrap_or_default();
            assert!(!description.is_empty() && !description.contains('\n') && !description.contains("  "), "{}", tool.name);
        }
    }

    /// The arguments of a call, from JSON.
    fn with(value: Value) -> JsonObject {
        value.as_object().expect("an object").clone()
    }

    #[test]
    fn a_tool_answers_structure_and_its_failure_is_its_error() {
        block_on(async {
            let Some((state, fake)) = faked("mcp").await else { return };
            let sent = |result: CallToolResult| serde_json::to_value(&result).expect("a result is JSON");
            let status = sent(call(&state, "get_status", JsonObject::new()).await);
            assert_eq!((status.get("isError"), status["structuredContent"]["set_up"].clone(), status["structuredContent"]["quota"].clone()), (Some(&json!(false)), json!(false), json!(1.0)));
            // X not set up, parameters that are not the tool's, and an age past a day.
            for (name, arguments, why) in [
                ("get_me", json!({}), "X is not set up"),
                ("get_post", json!({ "id": "1" }), "the parameters are not what this tool takes"),
                ("get_post", json!({ "post_id": "1", "max_age_seconds": 86_401 }), "86400 at most"),
                ("search_posts", json!({ "query": "  " }), "is empty"),
                ("list_timeline", json!({ "count": 101 }), "100 at most"),
                ("get_user", json!({ "handle": "not a handle" }), "is no handle"),
            ] {
                let refused = sent(call(&state, name, with(arguments)).await);
                assert_eq!(refused["isError"], json!(true), "{name}");
                assert!(refused["content"][0]["text"].as_str().expect("why").contains(why), "{name}: {refused}");
            }
            assert_eq!(fake.count(), 0);
        });
    }
}
