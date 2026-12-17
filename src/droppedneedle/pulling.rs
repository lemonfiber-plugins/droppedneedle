//! The aggregators DroppedNeedle searches Usenet through: a Prowlarr as its one Prowlarr
//! connection and its search backend, and an `NZBHydra2` as a Newznab indexer of its own,
//! named so this adapter tells it from the operator's. DroppedNeedle asks either at every
//! search, so reading its indexers again asks nothing of it.

use async_trait::async_trait;
use lemonfiber_ports::http::Method;
use lemonfiber_ports::service::{AggregatorAt, Failure, KnownAggregator, PullsIndexers};
use serde::Deserialize;
use serde_json::json;

use super::{unsupported, DroppedNeedle};

const CONNECTION: &str = "/api/v3/settings/prowlarr/config";

const BACKEND: &str = "/api/v3/settings/indexers/search-backend";

const INDEXERS: &str = "/api/v3/settings/indexers";

const SERVARR: &str = "servarr";

const NZBHYDRA2: &str = "nzbhydra2";

/// The search backend that asks the Prowlarr connection.
const PROWLARR_BACKEND: &str = "prowlarr";

/// The id the Prowlarr connection answers by, DroppedNeedle holding only one.
const PROWLARR_ID: &str = "prowlarr";

/// What every Newznab indexer this adapter adds is named with, after its aggregator's name.
const MARK: &str = " (lemonfiber)";

/// The Newznab categories of music, the ones DroppedNeedle searches by default.
const MUSIC_CATEGORIES: [u32; 3] = [3000, 3010, 3040];

const FIRST: u32 = 1;

const READS: &str = "DroppedNeedle searches Usenet through Prowlarr, in the servarr API, and \
                     NZBHydra2";

#[derive(Deserialize)]
struct Connection {
    #[serde(default)]
    enabled: bool,
    #[serde(default)]
    url: String,
    #[serde(default)]
    api_key: String,
}

#[derive(Deserialize)]
struct Backend {
    #[serde(default)]
    backend: String,
}

#[derive(Deserialize)]
struct Indexer {
    #[serde(default)]
    id: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    url: String,
    #[serde(default)]
    api_key: String,
}

impl DroppedNeedle {
    async fn own_indexers(&self) -> Result<Vec<Indexer>, Failure> {
        let listed: Vec<Indexer> = self
            .read(INDEXERS, "DroppedNeedle's indexers could not be read")
            .await?;
        Ok(listed
            .into_iter()
            .filter(|indexer| indexer.name.ends_with(MARK))
            .collect())
    }

    /// The Prowlarr DroppedNeedle searches through, where its connection is on and its
    /// search backend asks it.
    async fn searched_prowlarr(&self) -> Result<Option<KnownAggregator>, Failure> {
        let connection: Connection = self
            .read(
                CONNECTION,
                "DroppedNeedle's Prowlarr connection could not be read",
            )
            .await?;
        let backend: Backend = self
            .read(BACKEND, "DroppedNeedle's search backend could not be read")
            .await?;
        Ok((connection.enabled
            && !connection.url.is_empty()
            && backend.backend == PROWLARR_BACKEND)
            .then(|| KnownAggregator {
                id: PROWLARR_ID.to_owned(),
                url: connection.url,
                keyed: !connection.api_key.is_empty(),
            }))
    }

    async fn search_through_prowlarr(&self, aggregator: &AggregatorAt) -> Result<(), Failure> {
        self.write(
            Method::Put,
            CONNECTION,
            Some(&json!({
                "enabled": true,
                "url": aggregator.url,
                "api_key": aggregator.key,
            })),
        )
        .await?;
        self.write(
            Method::Put,
            BACKEND,
            Some(&json!({ "backend": PROWLARR_BACKEND })),
        )
        .await
    }

    async fn search_through_hydra(&self, aggregator: &AggregatorAt) -> Result<(), Failure> {
        let held = self
            .own_indexers()
            .await?
            .into_iter()
            .find(|indexer| indexer.url == aggregator.url);
        let id = held.as_ref().map_or("", |indexer| indexer.id.as_str());
        let body = json!({
            "id": id,
            "name": format!("{}{MARK}", aggregator.name),
            "url": aggregator.url,
            "api_key": aggregator.key,
            "categories": MUSIC_CATEGORIES,
            "enabled": true,
            "priority": FIRST,
        });
        match held {
            Some(indexer) => {
                self.write(
                    Method::Put,
                    &format!("{INDEXERS}/{}", indexer.id),
                    Some(&body),
                )
                .await
            }
            None => self.write(Method::Post, INDEXERS, Some(&body)).await,
        }
    }
}

#[async_trait]
impl PullsIndexers for DroppedNeedle {
    async fn aggregators(&self) -> Result<Vec<KnownAggregator>, Failure> {
        let prowlarr = self.searched_prowlarr().await?;
        let hydras = self
            .own_indexers()
            .await?
            .into_iter()
            .map(|indexer| KnownAggregator {
                id: indexer.id,
                url: indexer.url,
                keyed: !indexer.api_key.is_empty(),
            });
        Ok(prowlarr.into_iter().chain(hydras).collect())
    }

    async fn add_aggregator(&self, aggregator: &AggregatorAt) -> Result<(), Failure> {
        match aggregator.protocol.0.as_str() {
            SERVARR => self.search_through_prowlarr(aggregator).await,
            NZBHYDRA2 => self.search_through_hydra(aggregator).await,
            _ => Err(unsupported(READS)),
        }
    }

    async fn pull(&self) -> Result<(), Failure> {
        Ok(())
    }
}

#[cfg(test)]
mod tests;
