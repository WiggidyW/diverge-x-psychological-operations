//! What every door of the program shares.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use tokio::sync::{Notify, watch};

use diverge_sdk::container_proxy::inside::Client;
use diverge_sdk::civilization::key;
use diverge_sdk::shared::permission::{Reach, agents, civilizations};

use crate::arguments::Mills;
use crate::asks::Asks;
use crate::decisions::Decisions;
use crate::desktop::Desktop;
use crate::gate::{Mode, Pace};
use crate::oauth::Signing;
use crate::store::Store;
use crate::x::client::X;

/// What the tool is told of itself at its registration.
#[derive(Debug, Clone, PartialEq)]
pub struct Own {
    /// The agent it is of: the one whose X account this is.
    pub agent: key::Agent,
    /// Its own tool template, by id: what a link to its frontend
    /// names it by.
    pub template: String,
    /// The agents a psyop's stage may name.
    pub structured_decision_agents: agents::Within,
    /// The other civilizations whose agents it may ask as well.
    pub structured_decision_civilizations: Reach<civilizations::Listed>,
    /// The most the agent may spend at X in any 24 hours.
    pub quota: Mills,
    /// Whether the agent has the tools that use X's API itself.
    pub x_api: bool,
    /// Whether the agent has the psyops' tools.
    pub psyops: bool,
}

impl Own {
    /// Whether its template reaches any other civilization: a list of none
    /// reaches none, and no civilization is then asked for its agents.
    pub fn others(&self) -> bool {
        !matches!(&self.structured_decision_civilizations, Reach::Listed(listed) if listed.ids.is_empty())
    }
}

/// The container's own: its client of the proxy beside it, its two
/// databases, X, and the civilization.
#[derive(Default)]
pub struct State {
    /// The proxy, as one client: the civilization and Postgres.
    pub client: Client,
    /// The instance's database, and the image's.
    pub store: Store,
    /// X's API.
    pub x: X,
    /// The civilization: the agents that rank, and decisions put to them.
    pub decisions: Decisions,
    /// The psyops a step of which runs now, by name, each with what
    /// stops it.
    pub running: Mutex<HashMap<String, Arc<crate::run::Stop>>>,
    /// The civilization: requests made of people.
    pub asks: Asks,
    /// What the tool is doing about what it lacks: see the
    /// [`gate`](crate::gate).
    pub mode: watch::Sender<Mode>,
    /// Told when something the tool lacked is saved, or its account
    /// lapses, so that the gate looks at once.
    pub kick: Notify,
    /// How often the gate looks, and asks again.
    pub pace: Pace,
    /// Where the account's sign-in stands.
    pub signing: Signing,
    /// Told when something joins the write queue or leaves it, and
    /// when the tool's mode is taken from the delivery of it.
    pub queued: Notify,
    /// The post whose page the browser is at while a person delivers
    /// the write queue: the front one's.
    pub front: Mutex<Option<String>>,
    /// What the calls that run now hold of the quota.
    pub holds: std::sync::Arc<crate::money::Holds>,
    /// What a person is scrolling X's For You feed for, where a
    /// psyop's gather waits for them: see [`scroll`](crate::scroll).
    pub scroll: Mutex<Option<crate::scroll::Scroll>>,
    /// Held by the gather that is scrolled for, so that one is at a
    /// time.
    pub scrolling: tokio::sync::Mutex<()>,
    /// Told when a person saves a page, so that the gather that waits
    /// looks at once.
    pub saved: Notify,
    /// The display and the browser the frontend shows.
    pub desktop: Desktop,
    /// Set once the agent's browser profile was put back, or was
    /// found not to be kept.
    pub profiled: tokio::sync::OnceCell<()>,
    /// The sum of the agent's browser profile last kept or put back.
    pub profile: Mutex<Option<String>>,
    /// The sum of the console's browser profile last kept or put back,
    /// while it is in the container.
    pub console: Mutex<Option<String>>,
    /// The civilization's part in a test's requests, where a test plays it.
    #[cfg(test)]
    pub asking: Option<Arc<crate::asks::fake::Fake>>,
    /// The civilization's part in a test, where a test plays it.
    #[cfg(test)]
    pub ranking: Option<Arc<crate::decisions::fake::Fake>>,
    /// What this tool is, once it is registered.
    pub own: OnceLock<Own>,
    /// Held by whoever renews the account's token, so that one does at
    /// a time.
    pub renewing: tokio::sync::Mutex<()>,
    /// Held by whichever of this tool's calls waits to ask X for the
    /// App's balance, so that one does at a time.
    pub balancing: tokio::sync::Mutex<()>,
    /// Held by the call that asks people for credits, so that one does
    /// at a time.
    pub crediting: tokio::sync::Mutex<()>,
    /// What people are asked to bring the App's balance to, while this
    /// tool asks them.
    pub credits: Mutex<Option<crate::credits::Wanted>>,
    /// Told when a person says credits were added, so that the call
    /// that waits looks at once.
    pub credited: Notify,
    /// Whether a person said so since the call that waits last looked.
    pub check: std::sync::atomic::AtomicBool,
}

impl State {
    /// What this tool is. Before its registration, nothing is.
    pub fn own(&self) -> Result<&Own, String> {
        self.own.get().ok_or_else(|| "this tool is not registered yet".to_string())
    }

    /// The civilization's part, which a test plays.
    #[cfg(test)]
    pub fn decisions_fake(&self) -> Arc<crate::decisions::fake::Fake> {
        self.ranking.clone().expect("a test's state")
    }

    /// The civilization's part in requests, which a test plays.
    #[cfg(test)]
    pub fn asks_fake(&self) -> Arc<crate::asks::fake::Fake> {
        self.asking.clone().expect("a test's state")
    }
}

/// The state, shared.
pub type Shared = Arc<State>;

/// A whole second, `seconds` after 2027-01-15T08:00:00Z.
#[cfg(test)]
pub fn at(seconds: i64) -> chrono::DateTime<chrono::Utc> {
    chrono::DateTime::from_timestamp(1_800_000_000 + seconds, 0).expect("a time")
}

/// Run a test that waits.
#[cfg(test)]
pub fn block_on(test: impl Future<Output = ()>) {
    tokio::runtime::Builder::new_multi_thread().enable_all().build().expect("a runtime").block_on(test);
}

/// What a test's tool is told it is: the agent `alice`'s, with a
/// quota of one dollar.
#[cfg(test)]
pub fn own() -> Own {
    Own { agent: serde_json::from_value(serde_json::json!({ "template": "9f2c", "index": 0, "name": "alice" })).expect("an agent"), template: "77aa".to_string(), structured_decision_agents: serde_json::from_value(serde_json::json!({ "any_tags": ["structured-decisions"] })).expect("a reach"), structured_decision_civilizations: serde_json::from_value(serde_json::json!({ "ids": [] })).expect("a reach"), quota: 1000, x_api: true, psyops: true }
}

/// A test's pace: what takes seconds takes hundredths of one.
#[cfg(test)]
fn quick() -> Pace {
    use std::time::Duration;
    Pace { every: Duration::from_millis(20), later: Duration::from_millis(120), settle: Duration::from_millis(400), poll: Duration::from_millis(100) }
}

/// A tool for a test: X is a fake, which is answered beside it, and
/// its two databases are new ones. Nothing without `X_TEST_POSTGRES`:
/// see [`fresh`](crate::store::fresh).
#[cfg(test)]
pub async fn faked(what: &str) -> Option<(Shared, Arc<crate::x::client::fake::Fake>)> {
    let instance = crate::store::fresh(&format!("{what}_instance")).await?;
    let image = crate::store::fresh(&format!("{what}_image")).await?;
    let (fake, base) = crate::x::client::fake::started().await;
    let ranking = Arc::new(crate::decisions::fake::Fake::default());
    let asking = Arc::new(crate::asks::fake::Fake::default());
    let state = Arc::new(State { store: Store::at(instance, image), x: X::at(base), decisions: Decisions::of(ranking.clone()), ranking: Some(ranking), asks: Asks::of(asking.clone()), asking: Some(asking), pace: quick(), ..State::default() });
    state.own.set(own()).expect("set once");
    Some((state, fake))
}

/// Another agent's tool of the same image, for a test: a database of
/// its own, the image's database `first` has, and the same fake X.
#[cfg(test)]
pub async fn beside(first: &State, what: &str) -> Shared {
    let instance = crate::store::fresh(&format!("{what}_instance")).await.expect("the server");
    let asking = Arc::new(crate::asks::fake::Fake::default());
    let state = Arc::new(State { store: first.store.beside(instance), x: X::at(first.x.base.clone()), asks: Asks::of(asking.clone()), asking: Some(asking), pace: quick(), ..State::default() });
    state.own.set(own()).expect("set once");
    state
}
