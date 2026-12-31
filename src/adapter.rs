//! What this adapter says it is, and the kit that serves its contracts.

use std::sync::Arc;

use lemonfiber_adapter_kit::{Kit, Readiness};
use lemonfiber_contract::adapter::{About, Release, Statement};
use lemonfiber_contract::capabilities::{indexer, library, music};

use crate::droppedneedle::offering::SPEAKS;
use crate::droppedneedle::DroppedNeedle;

/// Where DroppedNeedle answers, by its service id and the port it listens on.
pub const ADDRESS: &str = "http://droppedneedle:8688";

/// The part of `upstream.json` holding the password of the administrator the adapter
/// makes DroppedNeedle's first run for.
pub const PASSWORD: &str = "admin_password";

/// The upstream this adapter fronts, as its project names itself.
pub const UPSTREAM: &str = "DroppedNeedle";

include!(concat!(env!("OUT_DIR"), "/fronted.rs"));

/// What this adapter states of itself: what it speaks and offers, and the release it supports.
fn statement() -> Statement {
    Statement {
        speaks: SPEAKS,
        upstream: UPSTREAM,
        releases: vec![Release {
            version: RELEASE.to_owned(),
            digest: DIGEST.to_owned(),
        }],
    }
}

/// What this adapter says it is.
#[must_use]
pub fn about() -> About {
    statement().about()
}

/// The contracts, served from `droppedneedle` under `key`, ready once DroppedNeedle
/// answers its API to the key the adapter made for itself.
#[must_use]
pub fn kit(key: String, droppedneedle: Arc<DroppedNeedle>) -> Kit {
    let asked = Arc::clone(&droppedneedle);
    let ready: Readiness = Arc::new(move || {
        let asked = Arc::clone(&asked);
        Box::pin(async move { asked.answers().await })
    });
    Kit::new(key, statement())
        .ready_when(ready)
        .serving(indexer::pull::served(Arc::clone(&droppedneedle)))
        .serving(library::curate::served(Arc::clone(&droppedneedle)))
        .serving(music::curate::served(droppedneedle))
}

#[cfg(test)]
mod tests;
