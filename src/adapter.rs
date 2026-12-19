//! What this adapter says it is, and the kit that serves its contracts.

use std::sync::Arc;

use lemonfiber_adapter_kit::{Kit, Readiness};
use lemonfiber_contract::adapter::{About, Release};
use lemonfiber_contract::capabilities::{indexer, library, music};

use crate::droppedneedle::DroppedNeedle;

/// Where DroppedNeedle answers, by its service id and the port it listens on.
pub const ADDRESS: &str = "http://droppedneedle:8688";

/// The part of `upstream.json` holding the password of the administrator the adapter
/// makes DroppedNeedle's first run for.
pub const PASSWORD: &str = "admin_password";

/// The upstream this adapter fronts, as its project names itself.
pub const UPSTREAM: &str = "DroppedNeedle";

/// The minor of `music.curate` it answers up to: the one `remove` is declared from.
pub const MUSIC_MINOR: u32 = 1;

include!(concat!(env!("OUT_DIR"), "/fronted.rs"));

/// What this adapter says it is: the contracts it speaks and the release it supports.
#[must_use]
pub fn about() -> About {
    About {
        speaks: vec![
            lemonfiber_contract::spoken(indexer::pull::CAPABILITY, indexer::pull::MAJOR),
            lemonfiber_contract::spoken_at(
                library::curate::CAPABILITY,
                library::curate::MAJOR,
                lemonfiber_ports::service::COMPLETED_FROM,
            ),
            lemonfiber_contract::spoken_at(
                music::curate::CAPABILITY,
                music::curate::MAJOR,
                MUSIC_MINOR,
            ),
        ],
        upstream: UPSTREAM.to_owned(),
        releases: vec![Release {
            version: RELEASE.to_owned(),
            digest: DIGEST.to_owned(),
        }],
    }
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
    Kit::new(key, about())
        .ready_when(ready)
        .serving(indexer::pull::served(Arc::clone(&droppedneedle)))
        .serving(library::curate::served(Arc::clone(&droppedneedle)))
        .serving(music::curate::served(droppedneedle))
}

#[cfg(test)]
mod tests;
