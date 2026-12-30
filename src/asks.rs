//! A request made of people, through the civilization: made, heard, and
//! withdrawn.
//!
//! The civilization keeps a request for exactly as long as the scope that
//! made it is open, and stores none. So a request stands for as long
//! as its [`Standing`] is held.
//!
//! The rules:
//!
//! 1. **A request is one text block, of markdown**, made of exactly
//!    those the template's `requests` names, and of nobody where it
//!    names nobody.
//!    It takes an answer only where whoever asks reads one: the
//!    requests for credits and for For You posts. The rest take none.
//! 2. **It stands until someone answers it, it is withdrawn, or it is
//!    over**: the civilization would not take it, it reached nobody, or it
//!    was lost. What an answer says is given to whoever asked, who
//!    may read it or not.
//! 3. **A request the authorizer refuses is the last**: it is
//!    respected. No other is made until the tool next starts, and what
//!    the authorizer said is kept, for the agent to be told. One it
//!    gave no answer to is over as any other, and may be made again.
//! 4. **The link to the tool's frontend is Diverge's own**: it names
//!    the tool by its tool template and the agent it is of, and
//!    names no civilization, so it is read against the civilization the request
//!    came from.

use diverge_sdk::container_proxy::inside::Client;
use diverge_sdk::civilization::client::Cancel;
use diverge_sdk::civilization::endpoints::requests::create;
use diverge_sdk::civilization::link::{self, Link, Tab, Target};
use futures_util::StreamExt as _;
use rmcp::model::ContentBlock;
use tokio::sync::OnceCell;

use crate::civilization::Civilization;
use crate::state::Own;

/// How a request that stood came to stand no longer: rule 2.
#[derive(Debug, Clone, PartialEq)]
pub enum Ended {
    /// Someone answered it, with this.
    Answered(Vec<ContentBlock>),
    /// The authorizer refused it, with this, where it said more: rule 3.
    Refused(Option<String>),
    /// It is over, with no answer.
    Over,
}

/// A request that stands: rule 2.
pub enum Standing {
    /// One the civilization holds: what it says of it, and what withdraws
    /// it.
    Civilization(create::client::execute::ExecuteStream, Cancel),
    /// One a test's fake holds: how it ends, and what marks it
    /// withdrawn when it is let go.
    #[cfg(test)]
    Fake(tokio::sync::mpsc::UnboundedReceiver<Ended>, #[expect(dead_code, reason = "held for what letting go of it does")] fake::Held),
}

/// Rule 4: the link to the tool's frontend, as text.
pub fn frontend(own: &Own) -> Option<String> {
    let agent = link::Agent { template: own.agent.template.clone(), index: own.agent.index };
    Link::new(Target::Tool { template: own.template.clone(), agent: Some(agent) }, Tab::Frontend).map(|link| link.to_string())
}

/// What requests are made through: the civilization, or in a test, a fake.
#[derive(Default)]
pub struct Asks {
    /// The civilization, over the connection kept.
    civilization: Civilization,
    /// Why no request is made any more, once one was refused: rule 3.
    refused: OnceCell<String>,
    /// A fake, which a test plays the civilization's part through.
    #[cfg(test)]
    fake: Option<std::sync::Arc<fake::Fake>>,
}

impl Asks {
    /// Rule 1: the request, made, of those `own` names, and why.
    /// Nothing where that is nobody, where one was refused, or where the
    /// civilization was not reached or would not open it.
    pub async fn ask(&self, client: &Client, own: &Own, text: &str, why: &str, respondable: bool) -> Option<Standing> {
        let to = own.requests.to()?;
        if self.refused().is_some() {
            return None;
        }
        #[cfg(test)]
        if let Some(fake) = &self.fake {
            return fake.ask(text, respondable);
        }
        let request = create::client::request::Frame { justification: Some(why.to_string()), request: vec![ContentBlock::text(text)], to: create::client::request::To::Only(to), respondable, relay: None };
        let opened = self
            .civilization
            .open(client, "the request", |handle| {
                let request = request.clone();
                async move { create::client::execute::execute(&handle, &request).await }
            })
            .await;
        opened.ok().map(|(stream, cancel)| Standing::Civilization(stream, cancel))
    }

    /// Rule 3: a request was refused, and the authorizer `said` this.
    pub fn refuse(&self, said: Option<String>) {
        let why = "this tool is not authorized to ask people for anything";
        // The first refusal is the one that stands.
        let _ = self.refused.set(said.map_or_else(|| why.to_string(), |said| format!("{why}: {said}")));
    }

    /// Rule 3: why nobody is asked any more, where a request was
    /// refused.
    pub fn refused(&self) -> Option<&str> {
        self.refused.get().map(String::as_str)
    }
}

/// What a reply says, as text: its text blocks, a line each, and a
/// mark for each block that is not text.
pub fn written(reply: &[ContentBlock]) -> String {
    let lines: Vec<String> = reply.iter().map(|block| block.as_text().map_or_else(|| "[content that is not text]".to_string(), |text| text.text.clone())).collect();
    lines.join("\n").trim().to_string()
}

/// A reply, as the last sentence of an error.
pub fn replied(reply: &[ContentBlock]) -> String {
    match written(reply) {
        said if said.is_empty() => "Their reply says nothing.".to_string(),
        said => format!("Their reply: {said}"),
    }
}

/// Rule 2: a request's end, waited for.
pub async fn heard(standing: &mut Standing) -> Ended {
    match standing {
        Standing::Civilization(stream, _) => loop {
            match stream.next().await {
                Some(Ok(create::server::response::Frame::Created(_))) => {}
                Some(Ok(create::server::response::Frame::Responded(responded))) => return Ended::Answered(responded.response),
                Some(Ok(create::server::response::Frame::Unauthorized)) => return Ended::Refused(None),
                Some(Ok(create::server::response::Frame::UnauthorizedWithMessage(said))) => return Ended::Refused(Some(said)),
                _ => return Ended::Over,
            }
        },
        #[cfg(test)]
        Standing::Fake(events, _) => events.recv().await.unwrap_or(Ended::Over),
    }
}

/// Rule 2: a request, withdrawn.
pub async fn withdraw(standing: Standing) {
    match standing {
        Standing::Civilization(_, cancel) => {
            let _ = cancel.cancel().await;
        }
        // Let go, which is what withdraws it: see `fake::Held`.
        #[cfg(test)]
        Standing::Fake(..) => {}
    }
}

/// The civilization's part, played by a test.
#[cfg(test)]
pub mod fake {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;

    use tokio::sync::{mpsc, watch};

    use super::*;

    /// A request the fake holds. Letting go of it withdraws it, as
    /// letting go of the civilization's does.
    pub struct Held(Arc<AtomicBool>);

    impl Drop for Held {
        fn drop(&mut self) {
            self.0.store(true, Ordering::SeqCst);
        }
    }

    /// One request the fake was asked to make.
    pub struct Made {
        /// Its text.
        pub text: String,
        /// Where the test says how it ends.
        pub ends: mpsc::UnboundedSender<Ended>,
        /// Whether it takes an answer.
        pub respondable: bool,
        /// Whether it was withdrawn, or let go of, which is the same.
        pub withdrawn: Arc<AtomicBool>,
    }

    /// A civilization that makes every request, unless told to take none,
    /// and ends each only as the test says.
    #[derive(Default)]
    pub struct Fake {
        /// Every request made, in order.
        pub made: watch::Sender<Vec<Made>>,
        /// Whether the civilization takes no request.
        pub refusing: AtomicBool,
    }

    impl Fake {
        /// A request, made or not.
        pub fn ask(&self, text: &str, respondable: bool) -> Option<Standing> {
            if self.refusing.load(Ordering::SeqCst) {
                return None;
            }
            let (ends, events) = mpsc::unbounded_channel();
            let withdrawn = Arc::new(AtomicBool::new(false));
            let held = Held(Arc::clone(&withdrawn));
            self.made.send_modify(|made| made.push(Made { text: text.to_string(), ends, respondable, withdrawn }));
            Some(Standing::Fake(events, held))
        }

        /// The texts of the requests made so far.
        pub fn texts(&self) -> Vec<String> {
            self.made.borrow().iter().map(|made| made.text.clone()).collect()
        }

        /// End the request made `at`th.
        pub fn end(&self, at: usize, ended: Ended) {
            let _ = self.made.borrow()[at].ends.send(ended);
        }

        /// Whether the request made `at`th takes an answer.
        pub fn respondable(&self, at: usize) -> bool {
            self.made.borrow()[at].respondable
        }

        /// Whether the request made `at`th was withdrawn.
        pub fn withdrawn(&self, at: usize) -> bool {
            self.made.borrow()[at].withdrawn.load(Ordering::SeqCst)
        }
    }

    impl Asks {
        /// What asks through `fake`, and no civilization.
        pub fn of(fake: Arc<Fake>) -> Asks {
            Asks { fake: Some(fake), ..Asks::default() }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_link_names_the_tool_by_its_template_and_its_agent() {
        let own = Own { agent: serde_json::from_value(serde_json::json!({ "template": "9f2c", "index": 3, "name": "alice" })).expect("an agent"), ..crate::state::own() };
        assert_eq!(frontend(&own).as_deref(), Some("diverge://tools/77aa/9f2c/3/frontend"));
    }
}
