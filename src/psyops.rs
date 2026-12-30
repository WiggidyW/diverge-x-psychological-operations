//! A psyop: a pipeline the agent makes, which gathers posts from X,
//! ranks them in stages, and puts what passes in the agent's queue.
//!
//! The rules:
//!
//! 1. **A psyop is its sources, how they are sorted, its stages, and a
//!    message.** It is the agent's own, kept by its name.
//! 2. **A psyop that could not run is refused when it is set**, with
//!    why: no source, a number out of range, a stage that lacks what
//!    its kind needs, or a stage whose agent is not one the template's
//!    `structured_decision_agents` names. And it is refused at every
//!    step of a run while one of its agents is not, as the civilizations
//!    have them then: an agent that lost its tag is asked nothing, and
//!    the psyop runs again once it is set with another, or that one may
//!    be asked again.
//! 3. **Setting a psyop of a name there is replaces it.** What it
//!    delivered is still remembered, and a run of it that is begun is
//!    scrapped, since its stages may not be the same.
//! 4. **Removing a psyop forgets what it delivered.** The posts it put
//!    in the queue stay.
//! 5. **A psyop is neither replaced nor removed while a step of it
//!    runs.**

use chrono::{DateTime, Utc};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use sqlx::types::Json;
use sqlx::{PgPool, Row as _};

use crate::decisions::{Reached, StructuredDecisionAgent, Whom, purpose, routed};
use crate::arguments::Mills;
use crate::money::{self, usd};
use crate::page::{self, Asked};
use crate::read::{Posts, said};
use crate::state::State;
use crate::store::failed;

/// How many posts a source reads where it does not say.
pub const POSTS: u64 = 100;
/// How many posts a source reads at most.
pub const MOST_POSTS: u64 = 500;
/// How many sources a psyop has at most.
pub const SOURCES: usize = 10;
/// How many stages a psyop has at most.
pub const STAGES: usize = 255;
/// How many structured decisions a stage has at most.
pub const DECISIONS: usize = 255;
/// How many posts a `score` stage asks of in one decision, where it
/// does not say.
pub const BATCH: u64 = 20;
/// How many posts a `rank` stage puts in one pool, where it does not
/// say.
pub const POOL: u64 = 10;
/// How many rounds a `rank` stage runs, where it does not say.
pub const ROUNDS: u64 = 3;

/// What a source reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SourceType {
    /// X's recent search, the last seven days, for `query`.
    Search,
    /// The account's home timeline.
    Timeline,
    /// The posts that mention the account.
    Mentions,
    /// The posts a person scrolled past in X's For You feed, which X's
    /// API does not give: those collected since a psyop last took
    /// them.
    ForYou,
}

/// Which posts of a source are kept. Each member is optional, and a
/// post passes where it passes every one given.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Filter {
    /// The fewest likes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_likes: Option<u64>,
    /// The most likes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_likes: Option<u64>,
    /// The fewest reposts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_reposts: Option<u64>,
    /// The most reposts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_reposts: Option<u64>,
    /// The fewest replies.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_replies: Option<u64>,
    /// The most replies.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_replies: Option<u64>,
    /// The fewest views.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_views: Option<u64>,
    /// The most views.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_views: Option<u64>,
    /// The least age, in seconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_age_seconds: Option<u64>,
    /// The most age, in seconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_age_seconds: Option<u64>,
}

/// Where a psyop's posts come from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Source {
    /// What it reads: `search`, `timeline`, `mentions` or `for_you`.
    pub r#type: SourceType,
    /// What a `search` searches for, as X writes a query. Only a
    /// search has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub query: Option<String>,
    /// How many posts it reads at most: 1 to 500. Absent, 100.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_posts: Option<u64>,
    /// Its place among the sources: posts of a lower number come
    /// first, and a source with none comes last.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub priority: Option<i64>,
    /// Which of its posts are kept.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filter: Option<Filter>,
}

/// How the posts of sources of one priority are ordered.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Sort {
    /// The newest first.
    #[default]
    Newest,
    /// The oldest first.
    Oldest,
    /// The most liked first.
    Likes,
    /// The most reposted first.
    Reposts,
    /// The most replied to first.
    Replies,
}

/// What a structured decision asks its agent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DecisionType {
    /// Of each post, which of `levels` it is.
    Score,
    /// Of each pool of posts, which one.
    Rank,
}

/// How many of the best posts a stage keeps.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Top {
    /// This many.
    Fixed {
        /// How many: 1 at least.
        value: u64,
    },
    /// This share of them, rounded up.
    Fraction {
        /// The share: more than 0, and 1 at most.
        value: f64,
    },
}

/// One structured decision of a stage: one agent, asked one thing of
/// the stage's posts, and how much its answer counts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StructuredDecision {
    /// What it asks: `score` or `rank`.
    pub r#type: DecisionType,
    /// How much it counts beside the stage's other structured
    /// decisions: more than 0. Only the proportions between weights
    /// count: 2 and 1 are as 4 and 2.
    pub weight: f64,
    /// The agent it asks, as `{"template": …, "index": …}`, with its
    /// `relay` where it is on another civilization: one that
    /// `list_structured_decision_agents` answers, named as it is
    /// there.
    pub agent: Whom,
    /// What the agent is asked.
    pub instructions: String,
    /// What a `score` scores a post as, from the least to the most:
    /// 2 to 20.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub levels: Option<Vec<String>>,
    /// How many posts a `score` asks of in one decision: 1 to 50.
    /// Absent, 20.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub batch: Option<u64>,
    /// How many posts a `rank` puts in one pool: 2 to 50. Absent, 10.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pool: Option<u64>,
    /// How many rounds a `rank` runs where it has more posts than one
    /// pool holds: 1 to 10. Absent, 3.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rounds: Option<u64>,
    /// Whether the agent is told each post's id and its address at
    /// X: for an agent that can read a post from those. It costs
    /// nothing.
    #[serde(default)]
    pub post_id: bool,
    /// Whether the agent is told who wrote each post. X charges for
    /// an author as for a user, so the gather reads the authors only
    /// where a structured decision has this: 0.010 a post more.
    #[serde(default)]
    pub author: bool,
    /// Whether the agent is told each post's counts.
    #[serde(default)]
    pub metrics: bool,
    /// Whether the agent is shown each post's pictures. The gather
    /// asks X for them only where a structured decision has this: up
    /// to 0.020 a post more.
    #[serde(default)]
    pub images: bool,
}

/// One stage of a psyop: its structured decisions score the posts it
/// is given, together, and it keeps those that pass.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Stage {
    /// Who is asked, and what: 255 at most. Agents that differ are
    /// asked at once; one agent is asked its own one after another,
    /// in this order. Each one's scores are made shares of their
    /// total, the shares are weighed by `weight`, and the best post
    /// of the stage is 1. With none, nobody is asked: every post is
    /// 1, in the order it came.
    #[serde(default)]
    pub structured_decisions: Vec<StructuredDecision>,
    /// The least score a post passes with: 0 to 1, of the best post's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_threshold: Option<f64>,
    /// How many of the best pass.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_top: Option<Top>,
}

/// A psyop: rule 1.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Psyop {
    /// Where its posts come from: 1 to 10 sources.
    pub sources: Vec<Source>,
    /// How the posts of sources of one priority are ordered: `newest`,
    /// `oldest`, `likes`, `reposts` or `replies`. Absent, `newest`.
    #[serde(default)]
    pub sort: Sort,
    /// Its stages, in order: 255 at most. With none, every post it
    /// gathers passes.
    #[serde(default)]
    pub stages: Vec<Stage>,
    /// What the agent reads beside each post this puts in its queue:
    /// 500 characters at most.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

/// A name, checked: 1 to 100 characters.
pub fn named(name: &str) -> Result<&str, String> {
    if name.trim().is_empty() || name.chars().count() > 100 {
        return Err("`name` is 1 to 100 characters".to_string());
    }
    Ok(name)
}

/// Whether a psyop could run, save for who its agents are: rule 2.
pub fn check(psyop: &Psyop) -> Result<(), String> {
    if psyop.sources.is_empty() || psyop.sources.len() > SOURCES {
        return Err(format!("a psyop has 1 to {SOURCES} `sources`, and this has {}", psyop.sources.len()));
    }
    for (index, source) in psyop.sources.iter().enumerate() {
        let of = format!("`sources[{index}]`");
        match (source.r#type, source.query.as_deref()) {
            (SourceType::Search, Some(query)) if !query.trim().is_empty() => {}
            (SourceType::Search, _) => return Err(format!("{of} is a `search`, and has no `query` to search for")),
            (_, Some(_)) => return Err(format!("{of} has a `query`, and only a `search` has one")),
            (_, None) => {}
        }
        if source.max_posts.is_some_and(|most| most == 0 || most > MOST_POSTS) {
            return Err(format!("{of}: `max_posts` is 1 to {MOST_POSTS}"));
        }
    }
    if psyop.sources.iter().filter(|source| source.r#type == SourceType::ForYou).count() > 1 {
        return Err("a psyop has one `for_you` source at most: the agent has one For You feed, and a person scrolls it once for a run".to_string());
    }
    if psyop.stages.len() > STAGES {
        return Err(format!("a psyop has {STAGES} `stages` at most, and this has {}", psyop.stages.len()));
    }
    for (index, stage) in psyop.stages.iter().enumerate() {
        let of = format!("`stages[{index}]`");
        if stage.structured_decisions.len() > DECISIONS {
            return Err(format!("{of} has {DECISIONS} `structured_decisions` at most, and this has {}", stage.structured_decisions.len()));
        }
        for (place, decision) in stage.structured_decisions.iter().enumerate() {
            let of = format!("`stages[{index}].structured_decisions[{place}]`");
            if !(decision.weight.is_finite() && decision.weight > 0.0 && decision.weight <= 1_000_000_000.0) {
                return Err(format!("{of}: `weight` is how much it counts beside the others, a number more than 0, and {} was given", decision.weight));
            }
            if decision.instructions.trim().is_empty() {
                return Err(format!("{of} asks an agent, and has no `instructions` for it"));
            }
            if decision.r#type == DecisionType::Score && decision.levels.as_ref().is_none_or(|levels| levels.len() < 2 || levels.len() > 20 || levels.iter().any(|level| level.trim().is_empty())) {
                return Err(format!("{of} is a `score`, which needs 2 to 20 `levels`, none of them empty, from the least to the most"));
            }
            if decision.batch.is_some_and(|batch| batch == 0 || batch > 50) {
                return Err(format!("{of}: `batch` is 1 to 50"));
            }
            if decision.pool.is_some_and(|pool| !(2..=50).contains(&pool)) {
                return Err(format!("{of}: `pool` is 2 to 50"));
            }
            if decision.rounds.is_some_and(|rounds| rounds == 0 || rounds > 10) {
                return Err(format!("{of}: `rounds` is 1 to 10"));
            }
        }
        if stage.output_threshold.is_some_and(|threshold| !(0.0..=1.0).contains(&threshold)) {
            return Err(format!("{of}: `output_threshold` is a score, from 0 to 1"));
        }
        match stage.output_top {
            Some(Top::Fixed { value: 0 }) => return Err(format!("{of}: a `fixed` `output_top` keeps 1 post at least")),
            Some(Top::Fraction { value }) if !(value > 0.0 && value <= 1.0) => return Err(format!("{of}: a `fraction` `output_top` is more than 0, and 1 at most")),
            _ => {}
        }
    }
    if psyop.message.as_ref().is_some_and(|message| message.chars().count() > 500) {
        return Err("`message` is 500 characters at most".to_string());
    }
    Ok(())
}

impl Psyop {
    /// Every structured decision of every stage.
    pub fn decisions(&self) -> impl Iterator<Item = &StructuredDecision> {
        self.stages.iter().flat_map(|stage| stage.structured_decisions.iter())
    }

    /// Whether its gathering asks X for the posts' pictures and
    /// videos: where a structured decision shows them.
    pub fn media(&self) -> bool {
        self.decisions().any(|decision| decision.images)
    }

    /// Whether its gathering reads the posts' authors: where a
    /// structured decision shows them.
    pub fn authors(&self) -> bool {
        self.decisions().any(|decision| decision.author)
    }
}

/// The most one run of a psyop can cost at X, which is the most its
/// gathering can: for each source, the most posts it can read, each
/// with its pictures and videos where a stage shows them; and, where
/// a stage shows who wrote a post, an author for each post it can
/// keep. Nothing else of a run is X's.
///
/// A source reads `max_posts` at most, save for what X's smallest page
/// adds: a search is asked for 10 at least and mentions for 5, so the
/// last page of one may give up to 9 or 4 past it. A run costs less
/// than this by whatever the cache answers, whatever X has fewer of,
/// and whatever a For You source's filter rules out before it is
/// read.
pub fn max_cost(psyop: &Psyop) -> Mills {
    psyop
        .sources
        .iter()
        .map(|source| {
            let past = match source.r#type {
                SourceType::Search => Posts::Search("").least(),
                SourceType::Mentions => Posts::Mentions.least(),
                SourceType::Timeline | SourceType::ForYou => 1,
            } - 1;
            let most = source.max_posts.unwrap_or(POSTS);
            // A source keeps `max_posts` at most, whatever its last page gave past them.
            let authors = if psyop.authors() { money::of_users(most) } else { 0 };
            money::of_posts(most.saturating_add(past), psyop.media()).saturating_add(authors)
        })
        .fold(0, Mills::saturating_add)
}

/// A psyop, as it is kept.
#[derive(Debug, Clone, PartialEq)]
pub struct Kept {
    /// Its name.
    pub name: String,
    /// It, as it was set.
    pub psyop: Psyop,
    /// When it was set.
    pub set_at: DateTime<Utc>,
    /// When it last ran.
    pub last_ran: Option<DateTime<Utc>>,
    /// How that run ended.
    pub last_outcome: Option<Value>,
    /// What a failed stage was given.
    pub pending: Option<Value>,
}

/// The psyop `name`, where there is one.
pub async fn kept(instance: &PgPool, name: &str) -> Result<Option<Kept>, String> {
    let row = sqlx::query("select name, psyop, set_at, last_ran, last_outcome, pending from psyops where name = $1").bind(name).fetch_optional(instance).await.map_err(failed)?;
    row.map(|row| read(&row)).transpose()
}

/// A row, read as a psyop.
fn read(row: &sqlx::postgres::PgRow) -> Result<Kept, String> {
    let Json(psyop): Json<Psyop> = row.try_get("psyop").map_err(failed)?;
    let value = |name: &str| row.try_get::<Option<Json<Value>>, _>(name).map(|value| value.map(|Json(value)| value)).map_err(failed);
    Ok(Kept { name: row.try_get("name").map_err(failed)?, psyop, set_at: row.try_get("set_at").map_err(failed)?, last_ran: row.try_get("last_ran").map_err(failed)?, last_outcome: value("last_outcome")?, pending: value("pending")? })
}

/// What is said of a psyop's last run.
fn ran(kept: &Kept, of: &mut Map<String, Value>) {
    if let Some(last) = kept.last_ran {
        of.insert("last_ran".to_string(), json!(said(last)));
    }
    if let Some(outcome) = &kept.last_outcome {
        of.insert("last_outcome".to_string(), outcome.clone());
    }
}

/// What is said of a psyop that runs now, where one does.
fn running(state: &State, name: &str) -> bool {
    state.running.borrow().contains_key(name)
}

/// The agents a stage may ask: what the civilizations list to the tool, less
/// the agent the tool is of. That agent is the one that runs the
/// stage, and a decision put to it would wait for it to be idle, which
/// it is not until the stage has answered.
async fn reached(state: &State, purpose: &str) -> Result<Reached, String> {
    let own = state.own()?;
    let mut reached = state.decisions.structured_decision_agents(&state.client, own, purpose).await?;
    reached.agents.retain(|known| known.relay.is_some() || known.template != own.agent.template || known.index != own.agent.index);
    Ok(reached)
}

/// The agents `psyop` names that may not be asked, as the civilizations
/// have them now: rule 2. An error where whether one may be could not be
/// found out. `purpose` is what is asked for, as
/// [`purpose`](crate::decisions::purpose) writes it.
pub async fn strangers<'a>(state: &State, purpose: &str, psyop: &'a Psyop) -> Result<Vec<&'a Whom>, String> {
    let (mut strangers, mut unknown): (Vec<&Whom>, Option<String>) = (Vec::new(), None);
    // One that names nobody asks the civilization for nothing.
    if psyop.decisions().next().is_none() {
        return Ok(strangers);
    }
    let unchecked = |why: &str| format!("whether the agents its stages name may be asked could not be checked: {why}");
    let reached = reached(state, purpose).await.map_err(|why| unchecked(&why))?;
    for decision in psyop.decisions() {
        let agent = &decision.agent;
        if strangers.contains(&agent) || reached.agents.iter().any(|known| known.is(agent)) {
            continue;
        }
        if let Some(route) = agent.route().map(|route| routed(Some(&route)))
            && let Some(unreached) = reached.unreached.iter().find(|unreached| unreached.route.as_ref().is_none_or(|unreached| *unreached == route))
        {
            unknown = unknown.or_else(|| Some(unchecked(&unreached.why)));
            continue;
        }
        strangers.push(agent);
    }
    // What is known to be wrong is said first.
    match unknown {
        Some(why) if strangers.is_empty() => Err(why),
        _ => Ok(strangers),
    }
}

/// What is said of agents that may not be asked: each, as a stage names
/// it.
pub fn stranger(strangers: &[&Whom]) -> String {
    let named: Vec<String> = strangers.iter().map(|agent| serde_json::to_string(agent).unwrap_or_default()).collect();
    match named.as_slice() {
        [one] => format!("it names the agent {one}, which is not one of this tool's structured decision agents"),
        all => format!("it names the agents {}, which are not among this tool's structured decision agents", all.join(" and ")),
    }
}

/// `set_psyop`: rules 2, 3 and 5.
pub async fn set(state: &State, name: &str, psyop: Psyop, now: DateTime<Utc>) -> Result<Value, String> {
    named(name)?;
    check(&psyop)?;
    // Rule 2: who its agents are.
    let strangers = strangers(state, &purpose(name, None), &psyop).await.map_err(|why| format!("the psyop is not set: {why}"))?;
    if !strangers.is_empty() {
        return Err(format!("the psyop is not set: {}. `list_structured_decision_agents` answers who can be named", stranger(&strangers)));
    }
    // Rule 5.
    if running(state, name) {
        return Err(format!("a step of the psyop `{name}` runs now, and it is not replaced while one does"));
    }
    let instance = state.store.instance(&state.client).await?;
    let scrapped = kept(instance, name).await?.is_some_and(|kept| kept.pending.is_some());
    // Rule 3.
    let replaced: bool = sqlx::query("insert into psyops (name, psyop, set_at) values ($1, $2, $3) on conflict (name) do update set psyop = excluded.psyop, set_at = excluded.set_at, pending = null returning (xmax <> 0) as replaced")
        .bind(name)
        .bind(Json(&psyop))
        .bind(now)
        .fetch_one(instance)
        .await
        .map_err(failed)?
        .try_get("replaced")
        .map_err(failed)?;
    let mut set = json!({ "name": name, "replaced": replaced, "max_cost": usd(max_cost(&psyop)) });
    if scrapped {
        set["scrapped"] = json!(true);
    }
    Ok(set)
}

/// `get_psyop`.
pub async fn get(state: &State, name: &str) -> Result<Value, String> {
    let instance = state.store.instance(&state.client).await?;
    let Some(kept) = kept(instance, name).await? else { return Err(none(name)) };
    let mut of = Map::new();
    of.insert("name".to_string(), json!(kept.name));
    of.insert("psyop".to_string(), json!(kept.psyop));
    of.insert("max_cost".to_string(), json!(usd(max_cost(&kept.psyop))));
    of.insert("set_at".to_string(), json!(said(kept.set_at)));
    of.insert("running".to_string(), json!(running(state, name)));
    ran(&kept, &mut of);
    if let Some(progress) = crate::run::stated(&kept) {
        of.insert("progress".to_string(), progress);
    }
    Ok(Value::Object(of))
}

/// `list_psyops`: every psyop, by name.
pub async fn list(state: &State, asked: Asked<'_>) -> Result<Value, String> {
    let instance = state.store.instance(&state.client).await?;
    let rows = sqlx::query(r#"select name, psyop, set_at, last_ran, last_outcome, pending from psyops order by name collate "C""#).fetch_all(instance).await.map_err(failed)?;
    let all = rows.iter().map(read).collect::<Result<Vec<Kept>, String>>()?;
    let (page, more_before, more_after) = page::cut(all, asked, |sorted, cursor| Ok((sorted.partition_point(|kept| kept.name.as_str() < cursor), sorted.partition_point(|kept| kept.name.as_str() <= cursor))))?;
    let items = page
        .iter()
        .map(|kept| {
            let mut of = Map::new();
            of.insert("name".to_string(), json!(kept.name));
            of.insert("sources".to_string(), json!(kept.psyop.sources.len()));
            of.insert("stages".to_string(), json!(kept.psyop.stages.len()));
            of.insert("max_cost".to_string(), json!(usd(max_cost(&kept.psyop))));
            of.insert("running".to_string(), json!(running(state, &kept.name)));
            ran(kept, &mut of);
            Value::Object(of)
        })
        .collect();
    Ok(page::answered("psyops", items, more_before, more_after))
}

/// `remove_psyop`: rules 4 and 5.
pub async fn remove(state: &State, name: &str) -> Result<Value, String> {
    if running(state, name) {
        return Err(format!("a step of the psyop `{name}` runs now, and it is not removed while one does"));
    }
    let instance = state.store.instance(&state.client).await?;
    let mut all = instance.begin().await.map_err(failed)?;
    sqlx::query("delete from delivered where psyop = $1").bind(name).execute(&mut *all).await.map_err(failed)?;
    let removed = sqlx::query("delete from psyops where name = $1").bind(name).execute(&mut *all).await.map_err(failed)?.rows_affected() == 1;
    all.commit().await.map_err(failed)?;
    if !removed {
        return Err(none(name));
    }
    Ok(json!({ "name": name, "removed": true }))
}

/// `list_structured_decision_agents`: the agents a stage may ask, as
/// the civilizations have them now: this civilization's first, and then each
/// other civilization's.
pub async fn structured_decision_agents(state: &State, asked: Asked<'_>) -> Result<Value, String> {
    let reached = reached(state, "a psyop").await?;
    // An agent's place in the list: its civilization's route, its template, its index.
    let place = |known: &StructuredDecisionAgent| (routed(known.relay.as_ref()), known.template.clone(), known.index);
    let mut all = reached.agents;
    all.sort_by_key(place);
    // And it is named, as a place, `template:index`, with `@` and its route where it has one.
    let named = |cursor: &str| -> Result<(String, String, u64), String> {
        let no = || format!("`{cursor}` names no agent: one is `template:index`, or `template:index@relay` on another civilization");
        let (agent, route) = cursor.split_once('@').unwrap_or((cursor, ""));
        let (template, index) = agent.rsplit_once(':').ok_or_else(no)?;
        Ok((route.to_string(), template.to_string(), index.parse().map_err(|_| no())?))
    };
    let (page, more_before, more_after) = page::cut(all, asked, |sorted, cursor| {
        let at = named(cursor)?;
        Ok((sorted.partition_point(|known| place(known) < at), sorted.partition_point(|known| place(known) <= at)))
    })?;
    let mut answered = page::answered("structured_decision_agents", page.iter().map(|known| json!(known)).collect(), more_before, more_after);
    if !reached.unreached.is_empty() {
        answered["unreached"] = json!(reached.unreached.iter().map(|unreached| &unreached.why).collect::<Vec<_>>());
    }
    Ok(answered)
}

/// What is said of a name that is no psyop's.
pub fn none(name: &str) -> String {
    format!("there is no psyop named `{name}`: `list_psyops` answers those there are")
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::state::{at, block_on, faked};

    /// A psyop, from JSON.
    pub fn psyop(value: Value) -> Psyop {
        serde_json::from_value(value).expect("a psyop")
    }

    /// The agent `judge`, which the tests' stages name.
    pub fn judge() -> StructuredDecisionAgent {
        StructuredDecisionAgent { template: "aa11".to_string(), index: 0, relay: None, name: Some("judge".to_string()), tags: vec!["structured-decisions".to_string()] }
    }

    #[test]
    fn a_psyop_is_read_as_the_report_writes_one() {
        let read = psyop(json!({
            "sources": [
                { "type": "search", "query": "from:vitalikbuterin -is:retweet", "max_posts": 100, "priority": 10 },
                { "type": "mentions", "max_posts": 50, "filter": { "min_likes": 2 } }
            ],
            "sort": "newest",
            "stages": [
                { "structured_decisions": [
                    { "type": "score", "weight": 2, "agent": { "template": "aa11", "index": 0 }, "instructions": "How much does this post invite a thoughtful reply?", "levels": ["Not at all", "A little", "Clearly", "Strongly"] },
                    { "type": "rank", "weight": 1, "agent": { "template": "bb22", "index": 0 }, "instructions": "Which is most on the subject?" }
                  ], "output_threshold": 0.5 },
                { "structured_decisions": [{ "type": "rank", "weight": 1, "agent": { "template": "aa11", "index": 0 }, "instructions": "Which is most worth replying to?", "pool": 10, "rounds": 3 }], "output_top": { "type": "fixed", "value": 5 } }
            ],
            "message": "Worth a reply."
        }));
        assert_eq!(check(&read), Ok(()));
        // A search of 100, and 9 past it; mentions of 50, and 4 past them.
        // Neither stage shows pictures: each post at 0.005, and X's smallest page past each source.
        assert_eq!(max_cost(&read), (109 + 54) * 5);
        assert_eq!((max_cost(&psyop(json!({ "sources": [{ "type": "timeline" }] }))), max_cost(&psyop(json!({ "sources": [{ "type": "for_you", "max_posts": 30 }, { "type": "timeline", "max_posts": 10 }] })))), (500, 200));
        // A stage that shows pictures has every post asked with its media: four at most, at 0.005 each.
        let shown = psyop(json!({ "sources": [{ "type": "search", "query": "a", "max_posts": 11 }], "stages": [{}, { "structured_decisions": [{ "type": "rank", "weight": 1, "agent": { "template": "aa11", "index": 0 }, "instructions": "?" }, { "type": "score", "weight": 1, "agent": { "template": "aa11", "index": 0 }, "instructions": "?", "levels": ["no", "yes"], "images": true }] }] }));
        assert_eq!((shown.media(), read.media(), max_cost(&shown)), (true, false, 20 * 25));
        // A stage that shows who wrote a post has an author read for each post a source keeps.
        let signed = psyop(json!({ "sources": [{ "type": "search", "query": "a", "max_posts": 11 }, { "type": "timeline" }], "stages": [{ "structured_decisions": [{ "type": "rank", "weight": 1, "agent": { "template": "aa11", "index": 0 }, "instructions": "?", "author": true, "post_id": true }] }] }));
        assert_eq!((signed.authors(), read.authors(), max_cost(&signed)), (true, false, 20 * 5 + 11 * 10 + 100 * 5 + 100 * 10));
        assert!(signed.stages[0].structured_decisions[0].post_id && !read.stages[0].structured_decisions[0].post_id);
        assert_eq!((read.sources[1].filter.as_ref().and_then(|filter| filter.min_likes), read.stages[1].output_top, read.stages[0].structured_decisions[0].author), (Some(2), Some(Top::Fixed { value: 5 }), false));
        // A stage is its structured decisions, each with its weight, and what it keeps; with none it asks nobody.
        assert_eq!((read.stages[0].structured_decisions.len(), read.stages[0].structured_decisions[0].weight, read.stages[0].structured_decisions[1].r#type, read.decisions().count(), shown.stages[0].structured_decisions.len()), (2, 2.0, DecisionType::Rank, 3, 0));
        // The least there is to one: a source, and nothing else.
        let least = psyop(json!({ "sources": [{ "type": "timeline" }] }));
        assert_eq!((check(&least), least.sort, least.stages.len()), (Ok(()), Sort::Newest, 0));
        // A member that is not one is refused, and so is a stage of no kind.
        assert!(serde_json::from_value::<Psyop>(json!({ "sources": [{ "type": "timeline" }], "trigger": { "type": "interval" } })).is_err());
        assert!(serde_json::from_value::<Psyop>(json!({ "sources": [{ "type": "discord" }] })).is_err());
        assert_eq!(check(&psyop(json!({ "sources": [{ "type": "for_you", "max_posts": 50 }] }))), Ok(()));
    }

    #[test]
    fn a_psyop_that_could_not_run_is_refused() {
        let scoring = json!({ "type": "score", "weight": 1, "agent": { "template": "aa11", "index": 0 }, "instructions": "How good?", "levels": ["bad", "good"] });
        // A psyop of one stage of one structured decision, which differs from `scoring` by `change`.
        let with = |change: Value| {
            let mut decision = scoring.clone();
            for (name, value) in change.as_object().expect("an object") {
                if value.is_null() {
                    decision.as_object_mut().expect("an object").remove(name);
                } else {
                    decision[name] = value.clone();
                }
            }
            json!({ "sources": [{ "type": "timeline" }], "stages": [{ "structured_decisions": [decision] }] })
        };
        // A psyop of one stage, which keeps as `kept` says.
        let keeping = |kept: Value| {
            let mut stage = json!({ "structured_decisions": [scoring.clone()] });
            stage.as_object_mut().expect("an object").extend(kept.as_object().expect("an object").clone());
            json!({ "sources": [{ "type": "timeline" }], "stages": [stage] })
        };
        let many = |decisions: usize| json!({ "sources": [{ "type": "timeline" }], "stages": [{ "structured_decisions": vec![scoring.clone(); decisions] }] });
        for (what, why) in [
            (json!({ "sources": [] }), "1 to 10 `sources`"),
            (json!({ "sources": [{ "type": "search" }] }), "has no `query`"),
            (json!({ "sources": [{ "type": "search", "query": " " }] }), "has no `query`"),
            (json!({ "sources": [{ "type": "mentions", "query": "x" }] }), "only a `search` has one"),
            (json!({ "sources": [{ "type": "for_you" }, { "type": "for_you", "max_posts": 5 }] }), "one `for_you` source at most"),
            (json!({ "sources": [{ "type": "timeline", "max_posts": 501 }] }), "`max_posts` is 1 to 500"),
            (json!({ "sources": [{ "type": "timeline" }], "message": "m".repeat(501) }), "500 characters at most"),
            (json!({ "sources": [{ "type": "timeline" }], "stages": vec![json!({}); 256] }), "255 `stages` at most"),
            (many(256), "`stages[0]` has 255 `structured_decisions` at most, and this has 256"),
            (with(json!({ "weight": 0 })), "`stages[0].structured_decisions[0]`: `weight` is how much it counts beside the others, a number more than 0, and 0 was given"),
            (with(json!({ "weight": -2.5 })), "a number more than 0, and -2.5 was given"),
            (with(json!({ "instructions": " " })), "has no `instructions`"),
            (with(json!({ "levels": ["only one"] })), "2 to 20 `levels`"),
            (with(json!({ "levels": null })), "2 to 20 `levels`"),
            (with(json!({ "batch": 0 })), "`batch` is 1 to 50"),
            (with(json!({ "type": "rank", "levels": null, "pool": 1 })), "`pool` is 2 to 50"),
            (with(json!({ "type": "rank", "levels": null, "rounds": 11 })), "`rounds` is 1 to 10"),
            (keeping(json!({ "output_threshold": 1.5 })), "from 0 to 1"),
            (keeping(json!({ "output_top": { "type": "fixed", "value": 0 } })), "1 post at least"),
            (keeping(json!({ "output_top": { "type": "fraction", "value": 0.0 } })), "more than 0"),
        ] {
            assert!(check(&psyop(what.clone())).expect_err("refused").contains(why), "{what}");
        }
        // As many as there may be, of either, is taken.
        assert_eq!((check(&psyop(many(255))), check(&psyop(json!({ "sources": [{ "type": "timeline" }], "stages": vec![json!({}); 255] })))), (Ok(()), Ok(())));
        // What a structured decision must say is not left out, and it is one of the two kinds.
        for no in [with(json!({ "weight": null })), with(json!({ "agent": null })), with(json!({ "instructions": null })), with(json!({ "type": null })), with(json!({ "type": "bare" })), with(json!({ "type": "rate" })), with(json!({ "output_top": { "type": "fixed", "value": 1 } }))] {
            assert!(serde_json::from_value::<Psyop>(no.clone()).is_err(), "{no}");
        }
        // A stage as it was written before, itself asking an agent, is refused.
        for old in [json!({ "type": "bare" }), scoring.clone(), json!({ "type": "rank", "agent": { "template": "aa11", "index": 0 }, "instructions": "Which?" })] {
            assert!(serde_json::from_value::<Psyop>(json!({ "sources": [{ "type": "timeline" }], "stages": [old] })).is_err(), "{old}");
        }
        assert!(named("").is_err() && named(&"n".repeat(101)).is_err() && named("eth replies").is_ok());
    }

    #[test]
    fn a_psyop_is_set_replaced_listed_and_removed() {
        block_on(async {
            let Some((state, _x)) = faked("psyops").await else { return };
            let bare = json!({ "sources": [{ "type": "timeline" }], "message": "Look." });
            assert_eq!(set(&state, "b", psyop(bare.clone()), at(0)).await, Ok(json!({ "name": "b", "replaced": false, "max_cost": 0.5 })));
            // Rule 2: a stage's agent is one of the structured decision agents.
            let ranked = json!({ "sources": [{ "type": "timeline" }], "stages": [{ "structured_decisions": [{ "type": "rank", "weight": 1, "agent": { "template": "aa11", "index": 0 }, "instructions": "Which?" }] }] });
            // And is never named by its name.
            assert!(serde_json::from_value::<Psyop>(json!({ "sources": [{ "type": "timeline" }], "stages": [{ "structured_decisions": [{ "type": "rank", "weight": 1, "agent": { "name": "judge" }, "instructions": "Which?" }] }] })).is_err());
            assert!(set(&state, "a", psyop(ranked.clone()), at(1)).await.expect_err("no agent").contains("is not one of this tool's structured decision agents"));
            state.decisions_fake().structured_decision_agents.send_modify(|agents| agents.push(judge()));
            assert_eq!(set(&state, "a", psyop(ranked), at(1)).await, Ok(json!({ "name": "a", "replaced": false, "max_cost": 0.5 })));
            // One of the same template and index on another civilization is another agent.
            let elsewhere = json!({ "sources": [{ "type": "timeline" }], "stages": [{ "structured_decisions": [{ "type": "rank", "weight": 1, "agent": { "template": "aa11", "index": 0, "relay": ["3xK9"] }, "instructions": "Which?" }] }] });
            assert!(set(&state, "a", psyop(elsewhere.clone()), at(2)).await.expect_err("no agent").contains("is not one of this tool's structured decision agents"));
            state.decisions_fake().structured_decision_agents.send_modify(|agents| agents.push(StructuredDecisionAgent { relay: Some(serde_json::from_value(json!(["3xK9"])).expect("a route")), ..judge() }));
            assert_eq!(set(&state, "a", psyop(elsewhere), at(2)).await, Ok(json!({ "name": "a", "replaced": true, "max_cost": 0.5 })));
            let listed = structured_decision_agents(&state, Asked::default()).await.expect("listed");
            assert_eq!(listed["structured_decision_agents"], json!([
                { "template": "aa11", "index": 0, "name": "judge", "tags": ["structured-decisions"] },
                { "template": "aa11", "index": 0, "relay": ["3xK9"], "name": "judge", "tags": ["structured-decisions"] }
            ]));
            // The agent the tool is of is never one of them, though the civilization lists it: it is the one waiting.
            state.decisions_fake().structured_decision_agents.send_modify(|agents| agents.push(StructuredDecisionAgent { template: "9f2c".to_string(), index: 0, relay: None, name: Some("alice".to_string()), tags: Vec::new() }));
            assert_eq!(structured_decision_agents(&state, Asked::default()).await.expect("listed")["structured_decision_agents"].as_array().expect("agents").len(), 2);
            let itself = json!({ "sources": [{ "type": "timeline" }], "stages": [{ "structured_decisions": [{ "type": "rank", "weight": 1, "agent": { "template": "9f2c", "index": 0 }, "instructions": "Which?" }] }] });
            assert!(set(&state, "own", psyop(itself), at(2)).await.expect_err("itself").contains("is not one of this tool's structured decision agents"));
            let after = structured_decision_agents(&state, Asked { after: Some("aa11:0"), before: None, count: None }).await.expect("listed");
            assert_eq!((after["structured_decision_agents"].as_array().expect("agents").len(), after["structured_decision_agents"][0]["relay"].clone()), (1, json!(["3xK9"])));
            assert_eq!(structured_decision_agents(&state, Asked { after: Some("aa11:0@3xK9"), before: None, count: None }).await.expect("listed")["structured_decision_agents"], json!([]));
            assert!(structured_decision_agents(&state, Asked { after: Some("judge"), before: None, count: None }).await.expect_err("no place").contains("names no agent"));
            assert!(set(&state, "", psyop(bare.clone()), at(2)).await.is_err());
            let got = get(&state, "b").await.expect("a psyop");
            assert_eq!(got, json!({ "name": "b", "psyop": { "sources": [{ "type": "timeline" }], "sort": "newest", "stages": [], "message": "Look." }, "max_cost": 0.5, "set_at": "2027-01-15T08:00:00Z", "running": false }));
            let listed = list(&state, Asked::default()).await.expect("listed");
            assert_eq!(listed, json!({ "psyops": [{ "name": "a", "sources": 1, "stages": 1, "max_cost": 0.5, "running": false }, { "name": "b", "sources": 1, "stages": 0, "max_cost": 0.5, "running": false }], "more_before": false, "more_after": false }));
            assert_eq!(list(&state, Asked { after: Some("a"), before: None, count: Some(1) }).await.expect("listed")["psyops"][0]["name"], json!("b"));
            // Rule 5.
            state.running.send_modify(|running| drop(running.insert("b".to_string(), std::sync::Arc::default())));
            assert!(set(&state, "b", psyop(bare), at(3)).await.expect_err("runs").contains("runs now"));
            assert!(remove(&state, "b").await.expect_err("runs").contains("runs now"));
            assert_eq!(get(&state, "b").await.expect("a psyop")["running"], json!(true));
            state.running.send_modify(std::collections::HashMap::clear);
            // Rule 4.
            let instance = state.store.instance(&state.client).await.expect("the database");
            sqlx::query("insert into delivered (psyop, post_id) values ('b', '1'), ('a', '1')").execute(instance).await.expect("delivered");
            assert_eq!(remove(&state, "b").await, Ok(json!({ "name": "b", "removed": true })));
            let left: i64 = sqlx::query("select count(*) as left_over from delivered").fetch_one(instance).await.expect("counted").try_get("left_over").expect("a number");
            assert_eq!(left, 1);
            assert!(remove(&state, "b").await.expect_err("gone").contains("there is no psyop named `b`"));
            assert!(get(&state, "b").await.is_err());
        });
    }
}
