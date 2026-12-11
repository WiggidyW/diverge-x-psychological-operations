//! The wait for a person to scroll X's For You feed and save posts
//! from it. Not built yet: a gather waits for nobody.

use std::time::Duration;

use crate::psyops::Kept;
use crate::state::State;

/// Wait for a person to save what the psyop's For You source wants.
pub async fn waited(_state: &State, _kept: &Kept, _timeout: Duration) -> Result<(), String> {
    Ok(())
}
