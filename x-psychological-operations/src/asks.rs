//! A request made of people, through the civilization: made, heard, and
//! withdrawn.
//!
//! The civilization keeps a request for exactly as long as the scope that
//! made it is open, and stores none. So a request stands for as long
//! as its [`Standing`] is held.
//!
//! The rules:
//!
//! 1. **A request is one text block, of markdown**, made of everyone
//!    the tool may ask. Who that reaches is the template's `requests`.
//!    It takes an answer only where whoever asks reads one: the
//!    requests for credits and for For You posts. The rest take none.
//! 2. **It stands until someone answers it, it is withdrawn, or it is
//!    over**: the civilization would not take it, it reached nobody, or it
//!    was lost. What an answer says is given to whoever asked, who
//!    may read it or not.
//! 3. **The link to the tool's frontend is Diverge's own**: it names
//!    the tool by its tool template and the agent it is of, and
//!    names no civilization, so it is read against the civilization the request
//!    came from.

use diverge_sdk::container_proxy::inside::Client;
use diverge_sdk::civilization::client::Cancel;
use diverge_sdk::civilization::endpoints::requests::create;
use diverge_sdk::civilization::link::{self, Link, Tab, Target};
use futures_util::StreamExt as _;
use rmcp::model::ContentBlock;

use crate::civilization::Civilization;
use crate::state::Own;

/// How a request that stood came to stand no longer: rule 2.
#[derive(Debug, Clone, PartialEq)]
pub enum Ended {
    /// Someone answered it, with this.
    Answered(Vec<ContentBlock>),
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

/// Rule 3: the link to the tool's frontend, as text.
pub fn frontend(own: &Own) -> Option<String> {
    let agent = link::Agent { template: own.agent.template.clone(), index: own.agent.index };
    Link::new(Target::Tool { template: own.template.clone(), agent: Some(agent) }, Tab::Frontend).map(|link| link.to_string())
}

/// What requests are made through: the civilization, or in a test, a fake.
#[derive(Default)]
pub struct Asks {
    /// The civilization, over the connection kept.
    civilization: Civilization,
    /// A fake, which a test plays the civilization's part through.
    #[cfg(test)]
    fake: Option<std::sync::Arc<fake::Fake>>,
}

impl Asks {
    /// Rule 1: the request, made. Nothing where the civilization was not
    /// reached, or would not open it.
    pub async fn ask(&self, client: &Client, text: &str, respondable: bool) -> Option<Standing> {
        #[cfg(test)]
        if let Some(fake) = &self.fake {
            return fake.ask(text, respondable);
        }
        let request = create::client::request::Frame { request: vec![ContentBlock::text(text)], to: create::client::request::To::All, respondable, relay: None };
        let opened = self
            .civilization
            .open(client, "the request", |handle| {
                let request = request.clone();
                async move { create::client::execute::execute(&handle, &request).await }
            })
            .await;
        opened.ok().map(|(stream, cancel)| Standing::Civilization(stream, cancel))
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
    use std::sync::{Arc, Mutex, PoisonError};

    use tokio::sync::mpsc;

    use super::*;

    /// A request the fake holds. Letting go of it withdraws it, as
    /// letting go of the civilization's does.
    pub struct Held(Arc<Fake>, usize);

    impl Drop for Held {
        fn drop(&mut self) {
            self.0.made.lock().unwrap_or_else(PoisonError::into_inner)[self.1].withdrawn = true;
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
        pub withdrawn: bool,
    }

    /// A civilization that makes every request, unless told to take none,
    /// and ends each only as the test says.
    #[derive(Default)]
    pub struct Fake {
        /// Every request made, in order.
        pub made: Mutex<Vec<Made>>,
        /// Whether the civilization takes no request.
        pub refusing: AtomicBool,
    }

    impl Fake {
        /// A request, made or not.
        pub fn ask(self: &Arc<Fake>, text: &str, respondable: bool) -> Option<Standing> {
            if self.refusing.load(Ordering::SeqCst) {
                return None;
            }
            let (ends, events) = mpsc::unbounded_channel();
            let mut made = self.made.lock().unwrap_or_else(PoisonError::into_inner);
            made.push(Made { text: text.to_string(), ends, respondable, withdrawn: false });
            Some(Standing::Fake(events, Held(Arc::clone(self), made.len() - 1)))
        }

        /// The texts of the requests made so far.
        pub fn texts(&self) -> Vec<String> {
            self.made.lock().unwrap_or_else(PoisonError::into_inner).iter().map(|made| made.text.clone()).collect()
        }

        /// End the request made `at`th.
        pub fn end(&self, at: usize, ended: Ended) {
            let _ = self.made.lock().unwrap_or_else(PoisonError::into_inner)[at].ends.send(ended);
        }

        /// Whether the request made `at`th takes an answer.
        pub fn respondable(&self, at: usize) -> bool {
            self.made.lock().unwrap_or_else(PoisonError::into_inner)[at].respondable
        }

        /// Whether the request made `at`th was withdrawn.
        pub fn withdrawn(&self, at: usize) -> bool {
            self.made.lock().unwrap_or_else(PoisonError::into_inner)[at].withdrawn
        }
    }

    impl Asks {
        /// What asks through `fake`, and no civilization.
        pub fn of(fake: Arc<Fake>) -> Asks {
            Asks { civilization: Civilization::default(), fake: Some(fake) }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_link_names_the_tool_by_its_template_and_its_agent() {
        let own = Own { agent: serde_json::from_value(serde_json::json!({ "template": "9f2c", "index": 3, "name": "alice" })).expect("an agent"), template: "77aa".to_string(), structured_decision_agents: serde_json::from_value(serde_json::json!("any")).expect("a reach"), structured_decision_civilizations: serde_json::from_value(serde_json::json!({ "ids": [] })).expect("a reach"), quota: 1000, x_api: true, psyops: true };
        assert_eq!(frontend(&own).as_deref(), Some("diverge://tools/77aa/9f2c/3/frontend"));
    }
}
