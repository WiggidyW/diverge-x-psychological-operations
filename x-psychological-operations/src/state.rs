//! What every door of the program shares.

use std::sync::{Arc, OnceLock};

use diverge_sdk::daemon::key;
use diverge_sdk::shared::permission::agents;

use crate::arguments::Mills;

/// What the tool is told of itself at its registration.
#[derive(Debug, Clone, PartialEq)]
pub struct Own {
    /// The agent it is of: the one whose X account this is.
    pub agent: key::Agent,
    /// The agents a psyop's stage may name.
    pub rankers: agents::Within,
    /// The most the agent may spend at X in any 24 hours.
    pub quota: Mills,
}

/// The container's own.
#[derive(Default)]
pub struct State {
    /// What this tool is, once it is registered.
    pub own: OnceLock<Own>,
}

/// The state, shared.
pub type Shared = Arc<State>;
