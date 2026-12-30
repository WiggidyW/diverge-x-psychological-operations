//! The MCP server at `/mcp`: the tools an agent calls.
//!
//! To add a tool: a parameters type, an entry in [`all`], an arm in
//! [`answer`], and its place in [`group`].
//!
//! **An agent has the tools its template says it has.** Each tool is
//! of one group: those that use X's API itself, which the template's
//! `x_api` gives, and the psyops', which its `psyops` gives. Two are
//! of both, and every agent has them. A tool the agent does not have
//! is not listed, and a call of it is refused as a call of a tool
//! that is not there is.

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
use crate::page::Asked;
use crate::psyops::{self, Psyop};
use crate::read::{self, Listed, Posts};
use crate::state::Shared;
use crate::write::{self, Act, Posting};
use crate::{queue, run};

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
    /// Whether to ask X for the pictures and videos of what is read,
    /// which costs 0.005 each. Absent, `false`: a post then says only
    /// how many it has, as `media_count`.
    #[serde(default)]
    pub media: bool,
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
    /// Whether to ask X for the pictures and videos of what is read,
    /// which costs 0.005 each. Absent, `false`: a post then says only
    /// how many it has, as `media_count`.
    #[serde(default)]
    pub media: bool,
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
    /// Whether to ask X for the pictures and videos of what is read,
    /// which costs 0.005 each. Absent, `false`: a post then says only
    /// how many it has, as `media_count`.
    #[serde(default)]
    pub media: bool,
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
    /// Whether to ask X for the pictures and videos of what is read,
    /// which costs 0.005 each. Absent, `false`: a post then says only
    /// how many it has, as `media_count`.
    #[serde(default)]
    pub media: bool,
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

/// What `get_users` takes.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OfUsers {
    /// The users' ids, 1 to 100: each as a post states its
    /// `author_id`, or as `get_user` states an `id`.
    pub user_ids: Vec<String>,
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

/// What `list_delivery_queue`, `list_psyops` and `list_structured_decision_agents` take.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Listing {
    /// List only what is after this one: the last of one answer, to
    /// have the next page.
    #[serde(default)]
    pub after: Option<String>,
    /// List only what is before this one. Alone, it asks for the page
    /// that ends just before it.
    #[serde(default)]
    pub before: Option<String>,
    /// How many to answer at most. Absent, 50.
    #[serde(default)]
    pub count: Option<u64>,
}

/// What `remove_from_write_queue` takes.
#[derive(Debug, Deserialize, JsonSchema)]
pub struct Waiting {
    /// What names the one to withdraw, as `list_write_queue` answers
    /// it.
    pub id: u64,
}

/// What `mark_delivery_handled` takes.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Handled {
    /// The posts to remove from the queue, by id.
    pub post_ids: Vec<String>,
}

/// What `set_psyop` takes.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SetPsyop {
    /// The psyop's name: 1 to 100 characters.
    pub name: String,
    /// The psyop.
    pub psyop: Psyop,
}

/// What `run_psyop_gather` takes.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Gather {
    /// The psyop's name.
    pub name: String,
    /// How long, in seconds, to wait for a person to scroll and save,
    /// where the psyop has a `for_you` source: 1 to 86400. Absent,
    /// 3600.
    #[serde(default)]
    pub timeout_seconds: Option<u64>,
}

/// What `run_psyop_stage` takes.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Stage {
    /// The psyop's name.
    pub name: String,
    /// The stage to run, the first being 1: the next one of the run.
    pub stage: u64,
}

/// What `request_credits` takes.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Credits {
    /// The balance the X App is to have, in US dollars: what the call
    /// that was refused said it could cost, at least. From 0.001.
    pub minimum_usd: f64,
    /// How long, in seconds, to wait for a person to add credits: 1
    /// to 7200. Absent, 1800.
    #[serde(default)]
    pub timeout_seconds: Option<u64>,
}

/// What `get_psyop`, `remove_psyop` and `run_psyop_cancel` take.
#[derive(Debug, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Named {
    /// The psyop's name.
    pub name: String,
}

/// What every tool that lists the tool's own things says of its pages.
const LISTS: &str = "`count` is how many to answer at most, 50 where absent. `more_after` says there are more: ask again with `after` the last one answered. `before` asks for the page that ends just before one, and `more_before` says there are some before the page.";

/// What every tool that writes to X says of money.
const WRITES: &str = "It is charged when X takes it, and the answer states `cost` and `left`, of this agent's quota for 24 hours, in US dollars. One that the quota, or the X App's credit balance, would not cover is refused, and X is not asked; one X refuses is an error with X's reason, which costs nothing.";

/// What every tool that reads X says of money and of the cache.
const READS: &str = "Answered from the cache where it holds what X answered this same call no longer ago than `max_age_seconds`, 900 where absent, which costs nothing. \
                     Otherwise X is asked, and what it gives back is paid for, each time. The answer states `cost` and `left`, of this agent's quota for 24 hours, in US dollars, and `cached` and `fetched`. A call that the quota, or the X App's credit balance, would not cover at its most is refused, and X is not asked.";

/// What every tool that reads posts says of them.
const POSTS: &str = "A post states its author by `author_id` alone, since X charges for an author as for a user: `get_users` reads the users of ids. With `media`, X is asked for each post's pictures and videos too, at 0.005 each; without, a post says how many it has as `media_count`.";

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
            &format!("One post of X, by its `post_id`: its `id`, its `author_id`, its `text`, when it was made as `created_at`, its `likes`, `reposts`, `replies`, `quotes` and `views`, its `media_count`, and the post it is `in_reply_to`, `quoted` or `reposted`. With `media`, its `media` too, each a picture or a video with its `type` and `url`. Costs 0.005, and 0.005 for each picture or video asked for. {POSTS} What is kept of it in the cache is this agent's account's alone. {READS}"),
        ),
        tool::<Replies>(
            "list_replies",
            &format!("The direct replies to a post, made in the last seven days, newest first, as `posts`, each as `get_post` states one. X is asked for the post's conversation and charges for all of it, 0.005 a post; the replies to the post itself are answered. {POSTS} Every agent of this tool shares what the cache keeps of it. {PAGES} {READS}"),
        ),
        tool::<Search>("search_posts", &format!("X's recent search, the last seven days, for `query`, as X writes a query: newest first, as `posts`, each as `get_post` states one. Costs 0.005 for each post. {POSTS} Every agent of this tool shares what the cache keeps of it. {PAGES} {READS}")),
        tool::<Page>("list_mentions", &format!("The posts that mention this account, newest first, as `posts`, each as `get_post` states one. `count` is 5 at least. Costs 0.005 for each post. {POSTS} {PAGES} {READS}")),
        tool::<Page>("list_timeline", &format!("This account's home timeline, newest first, as `posts`, each as `get_post` states one. Costs 0.005 for each post. {POSTS} {PAGES} {READS}")),
        tool::<OfUser>("get_user", &format!("A user of X, by its `handle`: its `id`, its `handle`, its `name`, its `bio`, its `picture`'s address, how many it is `following` and has as `followers`, and whether it is `protected`. Costs 0.010. Every agent of this tool shares what the cache keeps of it. {READS}")),
        tool::<OfUsers>("get_users", &format!("Users of X, by their `user_ids`, 1 to 100, as `users`, in the order asked, each as `get_user` states one: who wrote a post, by the post's `author_id`. `missing` lists the ids X has no user of. Costs 0.010 for each user X gives back. Every agent of this tool shares what the cache keeps of it. {READS}")),
        tool::<Users>("list_following", &format!("The accounts a user follows, as `users`, each as `get_user` states one, and `of`, the user. Costs 0.010 for each user, and 0.010 for the user asked of. {PAGES} {READS}")),
        tool::<Users>("list_followers", &format!("The accounts that follow a user, as `users`, each as `get_user` states one, and `of`, the user. Costs 0.010 for each user, and 0.010 for the user asked of. {PAGES} {READS}")),
        tool::<Page>("list_bookmarks", &format!("This account's bookmarked posts, as `posts`, each as `get_post` states one. Costs 0.005 for each post. {POSTS} {PAGES} {READS}")),
        tool::<Attachment>(
            "open_attachment",
            "A picture or a video of a post, as content to look at. `url` is one `get_post` stated among that post's `media`, when asked with `media`: its `url`, or a video's `preview`. Answers content: first a text block of JSON with the `post_id`, the `url`, its `type`, its `bytes`, and what reading the post cost; then the picture or the video itself. \
             The post is read as `get_post` reads it with `media`, from the cache where it can be: 0.005, and 0.005 for each picture or video it has. The picture or video is fetched from its address, which X does not charge for, and is not kept. An address that is not one of the post's is refused.",
        ),
        tool::<Text>("create_post", &format!("Post `text` on X as this account, 1 to 280 characters, and answer the post's `id`. Costs 0.015, or 0.200 where `text` holds a link, which is anything X would make one of: an address, or a name with a dot in it, as `example.com`. {WRITES}")),
        tool::<TextOn>("reply_to_post", &format!("Reply to a post with `text`, 1 to 280 characters, and answer the reply's `id`. A post is replied to once: a second reply is refused, and costs nothing. Where X refuses it because this account is no part of that conversation, which X's API does and X's site does not, it is kept for a person to post by hand as this account: the answer states `queued`, its `write_queue_id` and X's reason as `why`, it costs nothing, and it counts as done. `list_write_queue` lists what waits. Costs 0.015, or 0.200 where `text` holds a link. {WRITES}")),
        tool::<TextOn>("quote_post", &format!("Quote a post with `text`, 1 to 280 characters, and answer the quote's `id`. A post is quoted or reposted once, and not both: another is refused, and costs nothing. Where X refuses it because this account is no part of that conversation, which X's API does and X's site does not, it is kept for a person to post by hand as this account: the answer states `queued`, its `write_queue_id` and X's reason as `why`, it costs nothing, and it counts as done. `list_write_queue` lists what waits. Costs 0.015, or 0.200 where `text` holds a link. {WRITES}")),
        tool::<On>("like_post", &format!("Like a post. A post is liked once: a second like is refused, and costs nothing. Costs 0.015. {WRITES}")),
        tool::<On>("repost_post", &format!("Repost a post. A post is quoted or reposted once, and not both: another is refused, and costs nothing. Costs 0.015. {WRITES}")),
        tool::<On>("bookmark_post", &format!("Bookmark a post. Costs 0.005. {WRITES}")),
        tool::<Handle>("follow_user", &format!("Follow a user, by its `handle`. A user is followed once, until it is unfollowed: a second follow is refused, and costs nothing. Costs 0.015, and 0.010 for reading the user where the cache does not have it. {WRITES}")),
        tool::<Handle>("unfollow_user", &format!("Unfollow a user, by its `handle`, which may then be followed again. Costs 0.010, and 0.010 for reading the user where the cache does not have it. {WRITES}")),
        tool::<Listing>("list_delivery_queue", &format!("The posts in this agent's delivery queue, which its psyops put there, in the order they came, as `posts`: each with its `post_id`, its `score`, the `psyop` that delivered it, that psyop's `message`, and when it was `queued`. Reading removes nothing: `mark_delivery_handled` does. `after` and `before` are a `post_id`. {LISTS} It costs nothing.")),
        tool::<Handled>("mark_delivery_handled", "Remove posts from the delivery queue, by `post_ids`: those this agent has dealt with. All of them or none: one that is not in the queue is an error that names it, and nothing is removed. Answers how many were `removed` and how many are still `queued`. It costs nothing."),
        tool::<Listing>("list_write_queue", &format!("The replies and quotes X would not take through its API, which wait for a person to post them by hand as this agent's account, the oldest first, as `writes`: each with its `id`, its `kind`, `reply` or `quote`, the `post_id` it replies to or quotes, its `text`, X's reason as `why`, and when it was `queued`. People are asked 5 minutes after the last one joined, and post them in this tool's frontend. One a person has posted is listed no longer, and nothing else says so. `after` and `before` are an `id`. {LISTS} It costs nothing.")),
        tool::<Waiting>("remove_from_write_queue", "Withdraw one reply or quote from the write queue, by its `id`: no person is asked to post it, and this agent may reply to, or quote, that post again. Answers what was `removed`, and `write_queue`, how many still wait. One that is not there is an error. It costs nothing."),
        tool::<SetPsyop>(
            "set_psyop",
            "Make a psyop, a pipeline that gathers posts from X, ranks them, and puts what passes in this agent's queue, or replace the one of that `name`, which keeps what it delivered. `psyop` has `sources`, 1 to 10, each `{\"type\": \"search\", \"query\": …}`, `{\"type\": \"timeline\"}`, `{\"type\": \"mentions\"}` or `{\"type\": \"for_you\"}`, which is the posts a person scrolled past in X's For You feed and nothing where nobody has, with `max_posts`, 100 where absent, a `priority`, lower first, and a `filter` of `min_likes`, `max_likes`, and the same of `reposts`, `replies` and `views`, and `min_age_seconds`, `max_age_seconds`; \
             `sort`, how posts of one priority are ordered: `newest`, `oldest`, `likes`, `reposts`, `replies`; `stages`, 255 at most, in order; and `message`, what this agent reads beside each post queued. \
             A stage is its `structured_decisions`, 255 at most, and what it keeps: `output_threshold` keeps posts at or above a score, and `output_top`, `{\"type\": \"fixed\", \"value\": 5}` or `{\"type\": \"fraction\", \"value\": 0.2}`, the best few. \
             A structured decision asks one agent one thing of the stage's posts: `{\"type\": \"score\", \"weight\": …, \"agent\": …, \"instructions\": …, \"levels\": […]}`, which asks which of `levels`, from least to most, each post is, `batch` posts at a time, 20 where absent; or `{\"type\": \"rank\", \"weight\": …, \"agent\": …, \"instructions\": …}`, which asks which one of a `pool` of posts, 10 where absent, over `rounds`, 3 where absent. \
             `weight`, more than 0, is how much it counts beside the stage's others; only the proportions between weights count. `agent` is one `list_structured_decision_agents` answers, named as it is there: `{\"template\": …, \"index\": …}`, with its `relay` where it has one. An agent is never named by its name. \
             `post_id`, `author`, `metrics` and `images`, each `true` or `false` and `false` where absent, have that agent shown a post's id and its address at X, who wrote it, its counts and its pictures. `author` and `images` cost at X: the gather then reads each post's author, and asks for each post's pictures and videos. \
             A stage's structured decisions are weighed together: each one's scores are made shares of their total, the shares are weighed, and the best post of the stage is 1, so a threshold of 0.5 keeps the posts at least half as good as the best. Agents that differ are asked at once, and one agent is asked its own one after another, in the order written. A stage with no structured decision asks nobody: every post is 1, in the order the gather gave, so its `output_top` keeps the first few. \
             Refused, with why, where it could not run. It runs only when `run_psyop_gather` begins a run of it. Setting one that has a run begun scraps the run, and `scrapped` says so. Answers the `name`, `replaced`, and `max_cost`, the most one run of it can cost at X, in US dollars: each source's `max_posts`, and X's smallest page past it, at 0.005 a post, 0.020 more a post where a stage has `images`, for its pictures and videos, and 0.010 more for each of `max_posts` where a stage has `author`. A run costs less by what the cache answers and what X has fewer of. Setting it costs nothing.",
        ),
        tool::<Named>("get_psyop", "A psyop, by its `name`: the `psyop` as it was set, `max_cost`, the most one run of it can cost at X, when it was `set_at`, whether a step of it is `running`, `progress` where a run is begun, with the `next` stage and how many `posts` wait for it, when it `last_ran`, and its `last_outcome`: how many posts were `gathered`, how many `passed` each stage, how many were `queued` and what it `cost`, or the step it failed at and `why`. It costs nothing."),
        tool::<Listing>("list_psyops", &format!("This agent's psyops, by name, as `psyops`: each with its `name`, how many `sources` and `stages` it has, its `max_cost` for one run, whether it is `running`, when it `last_ran` and its `last_outcome`. `after` and `before` are a name. {LISTS} It costs nothing.")),
        tool::<Named>("remove_psyop", "Remove a psyop, by its `name`, and what it remembers of what it delivered. The posts it put in the queue stay. Refused while it runs. It costs nothing."),
        tool::<Gather>(
            "run_psyop_gather",
            "Begin a run of a psyop, by its `name`: gather its posts from X, and keep them for its stages. Answers when the gathering has ended: how many posts were `gathered`, what it `cost` in US dollars, which counts against this agent's quota as any read does, and `next`, the stage to run with `run_psyop_stage`. \
             It holds the psyop's `max_cost` of this agent's quota from its beginning to its end, and is refused, before anything is read or anyone is asked, unless that much is left and held by no other call: so gathers that run at once cannot together spend past the quota. What it did not spend is free again when it ends. It takes as much from the X App's credit balance, and is refused where that does not cover it; the balance gets back what the gather did not spend. \
             A psyop with no stage has its gather deliver: the posts are queued, and the answer says how many. Refused where a run of the psyop is begun already: run its next stage, or `run_psyop_cancel` it. \
             Where the psyop has a `for_you` source, a person is asked to scroll X's For You feed in this tool's frontend and save posts, and the call waits for them: for `timeout_seconds`, 3600 where absent and 86400 at most. It waits before it reads any other source, so where the time runs out first, the call is an error, nothing is kept, and nothing was paid. A reply to the request ends the wait: where enough posts are saved by then, the gather goes on and its answer has the reply as `reply`; otherwise the call is an error, as when the time runs out, that ends with what the reply says. `timeout_seconds` is nothing to a psyop with no such source.",
        ),
        tool::<Stage>(
            "run_psyop_stage",
            "Run the next stage of a psyop's run, by the psyop's `name` and the `stage`'s number, the first being 1. Stages are run in order, each once, after `run_psyop_gather`: any other is refused, with which step is next. A stage waits for every agent it asks, however long that takes. \
             Answers the `stage`, `of` how many, how many posts it was `given` and how many `passed`, and `next`, the stage after. The last stage delivers: what passed is put in this agent's queue, the answer states `ended`, how many were `queued` and how many are `in_queue`, and nothing of the run is kept. \
             A structured decision that fails is left out, and the others decide: the answer then states `failed`, each with which `structured_decision` of the stage it was, the first being 1, and `why`. Where every one fails, the stage fails. \
             A stage that fails is an error that says why, and changes nothing: it is still the next step, and may be run again. No post is delivered twice by one psyop.",
        ),
        tool::<Named>("run_psyop_cancel", "Scrap a psyop's run, by the psyop's `name`: what it gathered, what a person saved for it from For You, and a step of it in progress, which is stopped. Nothing is queued. Answers `cancelled`, whether there was anything to scrap, and `was`, what it was. A new run then begins with `run_psyop_gather`. What gathering cost is not given back."),
        tool::<Listing>("list_structured_decision_agents", &format!("The agents a psyop's stage may ask, as `structured_decision_agents`: each with its `template` and its `index`, which together name it in a stage's `agent`; its `relay`, where it is on another civilization, which goes with them there; its `name`, where it has one, which is for reading and names it nowhere; and its `tags`. They are the agents of this civilization the tool's template lets it ask, and then those each other civilization of the template's lists to it. `unreached` lists the civilizations that could not be asked for theirs, each with why. Whether one of them answers structured decisions, which ranking needs, is not known until it is asked. `after` and `before` are a `template:index`, or `template:index@relay` for one on another civilization. {LISTS} It costs nothing.")),
        tool::<Credits>(
            "request_credits",
            "Have a person bring the X App's credit balance at X to `minimum_usd`, and wait for them. The balance is one, for every agent of this tool, and only a person buys it; a call the balance does not cover says so, and how much it wants. \
             Where the balance is that much already, it answers at once: `met`, `already`, the `balance` and the `minimum` in US dollars, and `fetched`, when X stated the balance. X is asked for it where what is kept is over 60 seconds old. \
             Otherwise people are asked, by a request that says how much to add and links to this tool's frontend, which then shows X's developer console for them to buy credits in. The call waits, asks X for the balance every 60 seconds, and at once when someone replies or says they are done, and answers `met` when it is enough. \
             A reply ends the wait, and the balance is asked for at once: where it is enough, the answer is content, first a text block of JSON with `met`, `replied`, the `balance`, the `minimum` and `fetched`, and then the reply as it was written; where it is still short, it is an error that says the balance and ends with what the reply says. \
             After `timeout_seconds`, 1800 where absent and 7200 at most, it is an error that says what the balance is; calling again asks again. One tool of this civilization shows the console at a time: another's call waits its turn, asking nobody, and still answers when the balance is enough. Refused where the balance is short and this tool is not idle. What X charges for stating the balance, if anything, is not counted.",
        ),
        tool::<Nothing>(
            "get_status",
            "This tool's status. It takes nothing. Answers `set_up`, whether X can be called, and where it cannot, `missing`: the X App, the account, or both. Then the `account`'s handle, the `quota`, what was `spent` in the last 24 hours, what is `left`, and what of that is `held` by calls that run now and left to no other, in US dollars, `frees`, when the oldest of that spending leaves the 24 hours, `balance`, what the X App has left at X, in US dollars, which every agent of this tool spends from and which may be below nothing, with `balance_fetched`, when X stated it, both absent until X has been asked, `queued`, how many posts are in the queue, `write_queue`, how many replies and quotes wait for a person to post them, and `for_you`, how many posts a person has saved from X's For You feed for the psyop whose gather waits for them. `nobody_asked` is there only where the tool may not ask people for anything, and says why. \
             It calls X for nothing and costs nothing. Where X is not set up, no tool here can set it up.",
        ),
    ]
}

/// Which of the template's two settings gives an agent a tool.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    /// `x_api`: the tools that use X's API itself, and the write
    /// queue's, which only a reply or a quote fills.
    XApi,
    /// `psyops`: the psyops' tools, and the delivery queue's, which
    /// only a psyop fills.
    Psyops,
    /// Neither: every agent has it. The status, and the X App's
    /// credits, which a read, a write and a gather all spend.
    Both,
}

/// The group the tool `name` is of, where there is such a tool.
pub fn group(name: &str) -> Option<Group> {
    Some(match name {
        "get_me" | "get_post" | "list_replies" | "search_posts" | "list_mentions" | "list_timeline" | "get_user" | "get_users" | "list_following" | "list_followers" | "list_bookmarks" | "open_attachment" => Group::XApi,
        "create_post" | "reply_to_post" | "quote_post" | "like_post" | "repost_post" | "bookmark_post" | "follow_user" | "unfollow_user" => Group::XApi,
        "list_write_queue" | "remove_from_write_queue" => Group::XApi,
        "set_psyop" | "get_psyop" | "list_psyops" | "remove_psyop" | "run_psyop_gather" | "run_psyop_stage" | "run_psyop_cancel" | "list_structured_decision_agents" => Group::Psyops,
        "list_delivery_queue" | "mark_delivery_handled" => Group::Psyops,
        "get_status" | "request_credits" => Group::Both,
        _ => return None,
    })
}

/// Why the agent of `state` cannot call the tool `name`, where it
/// cannot: there is no such tool, or its template does not give it.
/// A tool that is not registered yet has every tool.
pub fn withheld(state: &Shared, name: &str) -> Option<String> {
    let Some(group) = group(name) else { return Some(format!("there is no tool named {name}")) };
    let Ok(own) = state.own() else { return None };
    match group {
        Group::XApi if !own.x_api => Some(format!("there is no tool named {name} for this agent: its template's `x_api` is `false`, so it has none of the tools that use X's API")),
        Group::Psyops if !own.psyops => Some(format!("there is no tool named {name} for this agent: its template's `psyops` is `false`, so it has none of the psyops' tools")),
        _ => None,
    }
}

/// The tools the agent of `state` has, as `tools/list` states them.
pub fn offered(state: &Shared) -> Vec<Tool> {
    all().into_iter().filter(|tool| withheld(state, &tool.name).is_none()).collect()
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
            let OfPost { post_id, media, max_age_seconds } = parameters(arguments)?;
            value(read::get_post(state, &post_id, media, age(max_age_seconds)?, now).await)
        }
        "list_replies" => {
            let Replies { post_id, count, after, media, max_age_seconds } = parameters(arguments)?;
            value(read::list_posts(state, name, Posts::Replies(&post_id), Listed { count, after: after.as_deref(), media }, age(max_age_seconds)?, now).await)
        }
        "search_posts" => {
            let Search { query, count, after, media, max_age_seconds } = parameters(arguments)?;
            if query.trim().is_empty() {
                return Err("`query` is what to search for, and is empty".to_string());
            }
            value(read::list_posts(state, name, Posts::Search(&query), Listed { count, after: after.as_deref(), media }, age(max_age_seconds)?, now).await)
        }
        "list_mentions" | "list_timeline" | "list_bookmarks" => {
            let Page { count, after, media, max_age_seconds } = parameters(arguments)?;
            let list = match name {
                "list_mentions" => Posts::Mentions,
                "list_timeline" => Posts::Timeline,
                _ => Posts::Bookmarks,
            };
            value(read::list_posts(state, name, list, Listed { count, after: after.as_deref(), media }, age(max_age_seconds)?, now).await)
        }
        "get_user" => {
            let OfUser { handle, max_age_seconds } = parameters(arguments)?;
            value(read::get_user(state, &handle, age(max_age_seconds)?, now).await)
        }
        "get_users" => {
            let OfUsers { user_ids, max_age_seconds } = parameters(arguments)?;
            value(read::get_users(state, &user_ids, age(max_age_seconds)?, now).await)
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
        "list_delivery_queue" | "list_psyops" | "list_structured_decision_agents" | "list_write_queue" => {
            let Listing { after, before, count } = parameters(arguments)?;
            let asked = Asked { after: after.as_deref(), before: before.as_deref(), count };
            match name {
                "list_delivery_queue" => queue::read(state, asked).await,
                "list_psyops" => psyops::list(state, asked).await,
                "list_write_queue" => crate::deliver::list(state, asked).await,
                _ => psyops::structured_decision_agents(state, asked).await,
            }
            .map(Answered::Value)
        }
        "remove_from_write_queue" => crate::deliver::remove(state, parameters::<Waiting>(arguments)?.id).await.map(Answered::Value),
        "mark_delivery_handled" => queue::handled(state, &parameters::<Handled>(arguments)?.post_ids).await.map(Answered::Value),
        "set_psyop" => {
            let SetPsyop { name, psyop } = parameters(arguments)?;
            psyops::set(state, &name, psyop, now).await.map(Answered::Value)
        }
        "get_psyop" => psyops::get(state, &parameters::<Named>(arguments)?.name).await.map(Answered::Value),
        "remove_psyop" => psyops::remove(state, &parameters::<Named>(arguments)?.name).await.map(Answered::Value),
        "run_psyop_gather" => {
            let Gather { name, timeout_seconds } = parameters(arguments)?;
            run::gather(state, &name, run::wait(timeout_seconds)?, now).await.map(Answered::Value)
        }
        "run_psyop_stage" => {
            let Stage { name, stage } = parameters(arguments)?;
            run::stage(state, &name, stage, now).await.map(Answered::Value)
        }
        "run_psyop_cancel" => run::cancel(state, &parameters::<Named>(arguments)?.name, now).await.map(Answered::Value),
        "request_credits" => {
            let Credits { minimum_usd, timeout_seconds } = parameters(arguments)?;
            match crate::credits::request(state, crate::credits::minimum(minimum_usd)?, crate::credits::wait(timeout_seconds)?).await {
                Ok(crate::credits::Answered::Value(value)) => Ok(Answered::Value(value)),
                Ok(crate::credits::Answered::Content(content)) => Ok(Answered::Content(content)),
                Err(failure) => Err(failure.to_string()),
            }
        }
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
        Ok(ListToolsResult::with_all_items(offered(&self.0)))
    }

    async fn call_tool(&self, request: CallToolRequestParams, _context: RequestContext<RoleServer>) -> Result<CallToolResponse, ErrorData> {
        if let Some(why) = withheld(&self.0, &request.name) {
            return Err(ErrorData::invalid_params(why, None));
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
        assert_eq!(names.len(), 34);
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), all.len());
        for tool in &all {
            let description = tool.description.as_deref().unwrap_or_default();
            assert!(!description.is_empty() && !description.contains('\n') && !description.contains("  "), "{}", tool.name);
        }
    }

    #[test]
    fn an_agent_has_the_tools_its_template_gives_it() {
        // Every tool is of a group: 22 use X's API, 10 are the psyops', and 2 are every agent's.
        let of = |wanted: Group| all().iter().filter(|tool| group(&tool.name) == Some(wanted)).map(|tool| tool.name.to_string()).collect::<Vec<_>>();
        assert_eq!((of(Group::XApi).len(), of(Group::Psyops).len(), of(Group::Both)), (22, 10, vec!["request_credits".to_string(), "get_status".to_string()]));
        assert_eq!(group("no_such_tool"), None);
        // Before it is registered, a tool has every tool.
        let unregistered: Shared = Arc::new(crate::state::State::default());
        assert_eq!((offered(&unregistered).len(), withheld(&unregistered, "get_post"), withheld(&unregistered, "tweet")), (34, None, Some("there is no tool named tweet".to_string())));
        let with = |x_api: bool, psyops: bool| -> Shared {
            let state: Shared = Arc::new(crate::state::State::default());
            let mut own = crate::state::own();
            (own.x_api, own.psyops) = (x_api, psyops);
            state.own.set(own).expect("set once");
            state
        };
        let names = |state: &Shared| offered(state).iter().map(|tool| tool.name.to_string()).collect::<Vec<_>>();
        assert_eq!((offered(&with(true, true)).len(), offered(&with(true, false)).len(), offered(&with(false, true)).len()), (34, 24, 12));
        // With neither, what every agent has.
        assert_eq!(names(&with(false, false)), ["request_credits", "get_status"]);
        // One it does not have is not listed, and is refused by name, with why.
        let reads = with(true, false);
        assert!(names(&reads).contains(&"search_posts".to_string()) && names(&reads).contains(&"list_write_queue".to_string()) && !names(&reads).iter().any(|name| name.contains("psyop") || name.contains("delivery")));
        assert_eq!((withheld(&reads, "get_post"), withheld(&reads, "request_credits")), (None, None));
        assert_eq!(withheld(&reads, "run_psyop_gather"), Some("there is no tool named run_psyop_gather for this agent: its template's `psyops` is `false`, so it has none of the psyops' tools".to_string()));
        let ranks = with(false, true);
        assert!(names(&ranks).contains(&"set_psyop".to_string()) && names(&ranks).contains(&"list_delivery_queue".to_string()) && !names(&ranks).iter().any(|name| name.contains("post") || name.contains("user") || name.contains("write_queue")));
        assert_eq!((withheld(&ranks, "set_psyop"), withheld(&ranks, "get_status")), (None, None));
        assert_eq!(withheld(&ranks, "create_post"), Some("there is no tool named create_post for this agent: its template's `x_api` is `false`, so it has none of the tools that use X's API".to_string()));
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
