//! The gate: what the tool lacks that a person must give it, asked
//! for, one thing at a time.
//!
//! A tool needs two things to call X: the X App, which is the image's
//! and so is given once for every tool of it, and the account, which
//! is the agent's. While it lacks one, a request stands, made of
//! whoever the template's `requests` reach, which links to the tool's
//! frontend: that is where a person gives it.
//!
//! The rules:
//!
//! 1. **The X App comes first.** A tool that finds none tries the
//!    image's lock, which every tool of the image contends for. One
//!    that does not get it waits, in no mode, and looks again: for the
//!    App, then for the lock.
//! 2. **The tool that holds the lock looks again for the App**, since
//!    another may have saved one before it held the lock. Finding
//!    one, it lets the lock go. Finding none, it is in the mode
//!    [`Mode::XApp`]: it alone asks, and its frontend is where the App
//!    is registered. When an App is saved, it withdraws its request
//!    and lets the lock go.
//! 3. **The account comes after**, and only after: a tool with an App
//!    and no account, or one whose sign-in lapsed, is in the mode
//!    [`Mode::Account`], and asks until the account is saved.
//! 4. **With both, the tool is [`Mode::Idle`]**, and asks nothing. It
//!    is told when the account lapses, and looks again.
//! 5. **A request stands while its need does**, and takes no answer:
//!    only the need met ends it. One the civilization would not take, or
//!    lost, is made again after [`Pace::later`]. The need is looked at every
//!    [`Pace::every`], and at once when the tool is told something
//!    was saved.
//! 6. **A lock that is lost is a mode that is over.** The lock is a
//!    connection's, and is looked at every pass: where it is gone, the
//!    request is withdrawn and the gate begins again.

use std::io::Write as _;
use std::time::Duration;

use rmcp::model::ContentBlock;
use serde::Serialize;
use sqlx::{Connection as _, PgConnection, Row as _};
use tokio::sync::Notify;
use tokio::time::Instant;

use crate::asks::{self, Ended, Standing};
use crate::credentials;
use crate::state::State;
use crate::store::failed;

/// What the tool is doing about what it lacks.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    /// It has not looked yet.
    #[default]
    Starting,
    /// The image has no X App, and another tool is asking for it: rule
    /// 1.
    Waiting,
    /// This tool asks for the X App: rule 2.
    XApp,
    /// This tool asks for its agent's account: rule 3.
    Account,
    /// It lacks nothing: rule 4.
    Idle,
    /// It lacks nothing, and a psyop's gather waits for a person to
    /// scroll X's For You feed and save posts from it: see
    /// [`scroll`](crate::scroll). It is the gather that puts the tool
    /// in this mode, and takes it out.
    Scroll,
    /// It lacks nothing, and people are asked to post what waits in
    /// the write queue: see [`deliver`](crate::deliver). The least of
    /// the modes: any other takes its place.
    Deliver,
    /// It lacks nothing, and people are asked to add credits to the X
    /// App, whose balance did not cover what the agent would spend:
    /// see [`credits`](crate::credits). It is the call that asks that
    /// puts the tool in this mode, and takes it out. The tool holds
    /// the image's lock meanwhile, as in [`Mode::XApp`]: its frontend
    /// shows X's console, signed in as whoever registered the App.
    Credits,
}

/// How often the gate looks, and asks again: rule 5.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pace {
    /// How often a need is looked at.
    pub every: Duration,
    /// How long after a request that could not stand one is made
    /// again.
    pub later: Duration,
    /// How long after the last post joined the write queue people are
    /// asked to post what waits there.
    pub settle: Duration,
    /// How often X is asked for the App's balance while people are
    /// asked to add credits.
    pub poll: Duration,
}

impl Default for Pace {
    fn default() -> Pace {
        Pace { every: Duration::from_secs(3), later: Duration::from_secs(30), settle: Duration::from_secs(300), poll: Duration::from_secs(60) }
    }
}

/// What every tool of the image locks, to be the one whose frontend
/// shows X's console: the one that asks for the X App, and later the
/// one that asks for credits. A number of the tool's own choosing.
const LOCK: i64 = 0x5850_5359_4f50_5301;

/// The image's lock, held: rule 2. It is a connection's own, so a tool
/// that ends, or loses its connection, lets it go.
pub struct Lock {
    connection: PgConnection,
}

impl Lock {
    /// Try the lock: rule 1. Nothing where another holds it.
    pub async fn tried(url: &str) -> Result<Option<Lock>, String> {
        let mut connection = PgConnection::connect(url).await.map_err(failed)?;
        let held: bool = sqlx::query("select pg_try_advisory_lock($1) as held").bind(LOCK).fetch_one(&mut connection).await.map_err(failed)?.try_get("held").map_err(failed)?;
        if held {
            return Ok(Some(Lock { connection }));
        }
        let _ = connection.close().await;
        Ok(None)
    }

    /// Whether the lock is held still: rule 6.
    pub async fn held(&mut self) -> bool {
        sqlx::query("select 1").execute(&mut self.connection).await.is_ok()
    }

    /// Let the lock go.
    pub async fn released(mut self) {
        let _ = sqlx::query("select pg_advisory_unlock($1)").bind(LOCK).execute(&mut self.connection).await;
        let _ = self.connection.close().await;
    }
}

/// What a tool may lack.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Need {
    /// The X App.
    App,
    /// The agent's account.
    Account,
}

/// What a request for `need` says: one sentence, and the link.
pub fn text(app: bool, agent: Option<&str>, frontend: Option<&str>) -> String {
    let place = match frontend {
        Some(frontend) => format!("[open the tool's frontend]({frontend})"),
        None => "open the tool's frontend".to_string(),
    };
    if app {
        return format!("X-Psychological-Operations has no X App, which every agent's X tool on this civilization calls X with: {place}, and register one by the steps shown there.");
    }
    let agent = agent.map_or_else(|| "An agent".to_string(), |name| format!("The agent `{name}`"));
    format!("{agent} is not signed in to X: {place}, sign in as the X account it is to be, and approve the app.")
}

/// Whether a need is met.
async fn met(state: &State, need: Need) -> Result<bool, String> {
    Ok(match need {
        Need::App => credentials::app(state.store.image(&state.client).await?).await?.is_some(),
        Need::Account => credentials::account(state.store.instance(&state.client).await?).await?.is_some_and(|account| !account.lapsed),
    })
}

/// Wait for one of: a request's end, the time to look again, or being
/// told to look at once.
async fn waited(state: &State, standing: &mut Option<Standing>, told: &Notify) -> Option<Ended> {
    let heard = async {
        match standing.as_mut() {
            Some(standing) => asks::heard(standing).await,
            None => std::future::pending().await,
        }
    };
    tokio::select! {
        ended = heard => Some(ended),
        () = tokio::time::sleep(state.pace.every) => None,
        () = told.notified() => None,
    }
}

/// A request kept standing, a pass at a time: rule 5. Whoever keeps
/// it looks, each pass, at whether what it asks for is there, and
/// ends it when it is, or when the asking is to stop.
pub struct Asking {
    standing: Option<Standing>,
    /// When a request may next be made.
    from: Instant,
    /// Whether its request takes an answer.
    respondable: bool,
    /// Why it is made, for whoever authorizes it.
    why: &'static str,
}

impl Asking {
    /// A request not made yet, which takes an answer where
    /// `respondable`, and is made for `why`.
    pub fn begun(respondable: bool, why: &'static str) -> Asking {
        Asking { standing: None, from: Instant::now(), respondable, why }
    }

    /// One pass: the request of `text` is made where none stands and
    /// one may be, and then waited on, until it ends, the time to
    /// look again comes, or `told` is told. Answers what someone
    /// answered it with, where someone did. Once the authorizer refused
    /// a request none is made, and a pass only waits.
    pub async fn pass(&mut self, state: &State, text: &str, told: &Notify) -> Option<Vec<ContentBlock>> {
        if self.standing.is_none()
            && Instant::now() >= self.from
            && let Ok(own) = state.own()
        {
            self.standing = state.asks.ask(&state.client, own, text, self.why, self.respondable).await;
            if self.standing.is_none() {
                self.from = Instant::now() + state.pace.later;
            }
        }
        match waited(state, &mut self.standing, told).await {
            None => None,
            Some(Ended::Answered(reply)) => {
                self.standing = None;
                Some(reply)
            }
            Some(Ended::Refused(said)) => {
                self.standing = None;
                state.asks.refuse(said);
                None
            }
            Some(Ended::Over) => {
                self.standing = None;
                self.from = Instant::now() + state.pace.later;
                None
            }
        }
    }

    /// The asking ended: a request that stands is withdrawn.
    pub async fn ended(self) {
        if let Some(standing) = self.standing {
            asks::withdraw(standing).await;
        }
    }
}

/// Keep a request standing until `need` is met: rules 5 and 6. An
/// error where the lock that came with it was lost.
async fn stood(state: &State, need: Need, mut lock: Option<&mut Lock>) -> Result<(), String> {
    let own = state.own()?;
    let text = text(need == Need::App, own.agent.name.as_deref(), asks::frontend(own).as_deref());
    let why = match need {
        Need::App => "To ask people to register the X App this tool calls X with.",
        Need::Account => "To ask people to sign the agent this tool is of in to X.",
    };
    let mut asking = Asking::begun(false, why);
    let outcome = loop {
        match met(state, need).await {
            Ok(true) => break Ok(()),
            Ok(false) => {}
            // A database that cannot be read says nothing of the need.
            Err(why) => log(&why),
        }
        // Rule 6.
        if let Some(lock) = lock.as_deref_mut()
            && !lock.held().await
        {
            break Err("the image's lock was lost while this tool asked for the X App".to_string());
        }
        asking.pass(state, &text, &state.kick).await;
    };
    asking.ended().await;
    outcome
}

/// What cannot be said to anyone is written where a container's log is
/// read.
fn log(why: &str) {
    let _ = writeln!(std::io::stderr(), "{why}");
}

/// One pass of the gate, from having nothing to lacking nothing: rules
/// 1 to 4. It ends when the tool is told the account lapsed.
async fn pass(state: &State) -> Result<(), String> {
    // Rules 1 and 2.
    while !met(state, Need::App).await? {
        match Lock::tried(&state.store.image_url(&state.client)).await? {
            None => {
                state.mode.send_replace(Mode::Waiting);
                tokio::select! {
                    () = tokio::time::sleep(state.pace.every) => {}
                    () = state.kick.notified() => {}
                }
            }
            Some(mut lock) => {
                let asked = match met(state, Need::App).await {
                    Ok(true) => Ok(()),
                    Ok(false) => {
                        state.mode.send_replace(Mode::XApp);
                        stood(state, Need::App, Some(&mut lock)).await
                    }
                    Err(why) => Err(why),
                };
                lock.released().await;
                asked?;
            }
        }
    }
    // Rule 3.
    if !met(state, Need::Account).await? {
        state.mode.send_replace(Mode::Account);
        stood(state, Need::Account, None).await?;
    }
    // Rule 4. A tool that is scrolled for, delivered for, or asked
    // credits for, lacks nothing either, and is left as it is.
    state.mode.send_if_modified(|mode| {
        let changes = !matches!(*mode, Mode::Scroll | Mode::Deliver | Mode::Credits | Mode::Idle);
        if changes {
            *mode = Mode::Idle;
        }
        changes
    });
    state.kick.notified().await;
    Ok(())
}

/// The gate, for the container's life. It is begun once, when the tool
/// is registered.
pub async fn run(state: crate::state::Shared) {
    loop {
        if let Err(why) = pass(&state).await {
            log(&why);
            tokio::time::sleep(state.pace.later).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::credentials::seed;
    use crate::state::{Shared, at, beside, block_on, faked};

    /// Wait for `what` to hold, looking often, for a few seconds at
    /// most.
    async fn until(what: impl Fn() -> bool, of: &str) {
        for _ in 0..400 {
            if what() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        panic!("it never came to be that {of}");
    }

    fn mode(state: &Shared) -> Mode {
        *state.mode.borrow()
    }

    #[test]
    fn a_request_is_one_sentence_and_a_link() {
        assert_eq!(text(true, Some("alice"), Some("diverge://tools/77aa/9f2c/0/frontend")), "X-Psychological-Operations has no X App, which every agent's X tool on this civilization calls X with: [open the tool's frontend](diverge://tools/77aa/9f2c/0/frontend), and register one by the steps shown there.");
        assert_eq!(text(false, Some("alice"), Some("diverge://x")), "The agent `alice` is not signed in to X: [open the tool's frontend](diverge://x), sign in as the X account it is to be, and approve the app.");
        assert_eq!(text(false, None, None), "An agent is not signed in to X: open the tool's frontend, sign in as the X account it is to be, and approve the app.");
    }

    #[test]
    fn a_tool_that_lacks_nothing_asks_nothing() {
        block_on(async {
            let Some((state, _x)) = faked("gate_idle").await else { return };
            seed(&state, true, Some(at(7200))).await;
            let gate = tokio::spawn(run(Arc::clone(&state)));
            until(|| mode(&state) == Mode::Idle, "the tool is idle").await;
            assert_eq!(state.asks_fake().texts().len(), 0);
            gate.abort();
        });
    }

    #[test]
    fn the_app_is_asked_for_and_then_the_account() {
        block_on(async {
            let Some((state, _x)) = faked("gate_both").await else { return };
            let asks = state.asks_fake();
            let gate = tokio::spawn(run(Arc::clone(&state)));
            // Rule 2: this tool asks for the App.
            until(|| mode(&state) == Mode::XApp && asks.texts().len() == 1, "the App is asked for").await;
            assert!(asks.texts()[0].contains("has no X App") && asks.texts()[0].contains("diverge://tools/77aa/9f2c/0/frontend"));
            // Rule 5: answered, it is made again, since the need stands.
            asks.end(0, Ended::Answered(Vec::new()));
            until(|| asks.texts().len() == 2, "it is asked for again").await;
            // One that is over is made again too, later.
            asks.end(1, Ended::Over);
            until(|| asks.texts().len() == 3, "it is asked for a third time").await;
            assert_eq!(mode(&state), Mode::XApp);
            // The App is saved: the request is withdrawn, and the account is asked for.
            seed(&state, true, None).await;
            state.kick.notify_one();
            until(|| mode(&state) == Mode::Account && asks.texts().len() == 4, "the account is asked for").await;
            assert!(asks.withdrawn(2) && asks.texts()[3].contains("The agent `alice` is not signed in to X"));
            // The account is saved: withdrawn, and idle.
            seed(&state, false, Some(at(7200))).await;
            until(|| mode(&state) == Mode::Idle, "the tool is idle").await;
            assert!(asks.withdrawn(3));
            // Rule 4: an account that lapses is asked for again.
            let instance = state.store.instance(&state.client).await.expect("the database");
            sqlx::query("update x_account set lapsed = true").execute(instance).await.expect("lapsed");
            state.kick.notify_one();
            until(|| mode(&state) == Mode::Account && asks.texts().len() == 5, "the account is asked for again").await;
            gate.abort();
        });
    }

    #[test]
    fn one_tool_of_the_image_asks_for_the_app_and_the_others_wait() {
        block_on(async {
            let Some((first, _x)) = faked("gate_lock").await else { return };
            let second = beside(&first, "gate_lock_second").await;
            let gates = [tokio::spawn(run(Arc::clone(&first))), tokio::spawn(run(Arc::clone(&second)))];
            // Rule 1: one asks, and the other waits.
            until(|| [mode(&first), mode(&second)].contains(&Mode::XApp) && [mode(&first), mode(&second)].contains(&Mode::Waiting), "one asks and one waits").await;
            let (asking, waiting) = if mode(&first) == Mode::XApp { (&first, &second) } else { (&second, &first) };
            until(|| asking.asks_fake().texts().len() == 1, "the one that holds the lock asks").await;
            assert_eq!(waiting.asks_fake().texts().len(), 0);
            // The App is saved: the one that waited goes on to its account, and never asked for an App.
            seed(asking, true, None).await;
            until(|| mode(asking) == Mode::Account && mode(waiting) == Mode::Account, "both ask for their accounts").await;
            until(|| waiting.asks_fake().texts().len() == 1, "the one that waited asks for its account").await;
            assert!(waiting.asks_fake().texts()[0].contains("is not signed in to X") && asking.asks_fake().withdrawn(0));
            for gate in gates {
                gate.abort();
            }
        });
    }

    #[test]
    fn the_lock_is_one_tools_at_a_time_and_goes_with_its_connection() {
        block_on(async {
            let Some((state, _x)) = faked("gate_lock_alone").await else { return };
            let url = state.store.image_url(&state.client);
            let mut held = Lock::tried(&url).await.expect("tried").expect("held");
            assert!(Lock::tried(&url).await.expect("tried").is_none() && held.held().await);
            held.released().await;
            // Rule 6: a connection that ends lets the lock go.
            let lost = Lock::tried(&url).await.expect("tried").expect("held");
            drop(lost);
            let mut again = None;
            for _ in 0..200 {
                again = Lock::tried(&url).await.expect("tried");
                if again.is_some() {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            again.expect("held again").released().await;
        });
    }

    #[test]
    fn a_civilization_that_takes_no_request_is_asked_again_later() {
        block_on(async {
            let Some((state, _x)) = faked("gate_refused").await else { return };
            seed(&state, true, None).await;
            let asks = state.asks_fake();
            asks.refusing.store(true, std::sync::atomic::Ordering::SeqCst);
            let gate = tokio::spawn(run(Arc::clone(&state)));
            until(|| mode(&state) == Mode::Account, "the account is wanted").await;
            tokio::time::sleep(Duration::from_millis(100)).await;
            assert_eq!(asks.texts().len(), 0);
            asks.refusing.store(false, std::sync::atomic::Ordering::SeqCst);
            until(|| asks.texts().len() == 1, "the request is made once the civilization takes it").await;
            gate.abort();
        });
    }

    #[test]
    fn a_refusal_is_respected_and_what_is_wanted_may_still_come() {
        block_on(async {
            let Some((state, _x)) = faked("gate_unauthorized").await else { return };
            seed(&state, true, None).await;
            let asks = state.asks_fake();
            let gate = tokio::spawn(run(Arc::clone(&state)));
            until(|| asks.texts().len() == 1, "the account is asked for").await;
            assert_eq!(crate::read::get_status(&state, at(0)).await.expect("the status").get("nobody_asked"), None);
            asks.end(0, Ended::Refused(None));
            until(|| state.asks.refused().is_some(), "the refusal is kept").await;
            // Well past when a request that was lost is made again.
            tokio::time::sleep(state.pace.later * 3).await;
            assert_eq!((asks.texts().len(), mode(&state)), (1, Mode::Account));
            assert_eq!(crate::read::get_status(&state, at(0)).await.expect("the status")["nobody_asked"], "this tool is not authorized to ask people for anything");
            // A person who opens the page by themselves signs in all the same.
            seed(&state, false, Some(at(172_800))).await;
            until(|| mode(&state) == Mode::Idle, "the tool lacks nothing").await;
            assert_eq!(asks.texts().len(), 1);
            gate.abort();
        });
    }

    #[test]
    fn a_tool_whose_template_names_nobody_asks_nobody() {
        block_on(async {
            let nobody = crate::state::Own { requests: crate::arguments::Requests::default(), ..crate::state::own() };
            let fake = Arc::new(crate::asks::fake::Fake::default());
            let asks = crate::asks::Asks::of(Arc::clone(&fake));
            let client = diverge_sdk::container_proxy::inside::Client::default();
            assert!(asks.ask(&client, &nobody, "Look.", "a test", false).await.is_none());
            assert!(asks.ask(&client, &crate::state::own(), "Look.", "a test", false).await.is_some());
            assert_eq!(fake.texts(), ["Look."]);
        });
    }
}
