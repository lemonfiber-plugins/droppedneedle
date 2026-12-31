//! `library.curate` as DroppedNeedle answers it: who it is, whether it wants anything, the
//! albums it holds, its library folders and download clients, its one quality profile and
//! how many indexers it searches; and every operation its API has no equivalent for,
//! answered unsupported.

use async_trait::async_trait;
use lemonfiber_adapter_kit::endpoint::form_encoded;
use lemonfiber_ports::http::Method;
use lemonfiber_ports::media::{Format, Kind, TitleKind, MUSIC};
use lemonfiber_ports::service::{
    AddPlan, Added, Carried, Carrying, Catalogue, CatalogueEntry, Clearing, ClientProbe,
    CuratedFile, CuratedTitle, CuratorId, CustomFormats, CutoffUnmet, DeletedFile, DownloadClient,
    Downloading, Failure, FoundItem, Fulfilling, Grabbed, Heard, Identity, Importing, ItemPart,
    Maintenance, Matched, MusicQuality, Pipeline, QualityProfile, QualityReleases, Queue,
    QueueItem, Queues, Record, Recounting, RegisteredClient, RegisteredFolder, ReleaseProbe,
    RootFolder, Scored, StuckItem, TitleRequest, TraceEvent,
};
use lemonfiber_ports::Client;
use serde_json::{json, Map, Value};

use super::collecting::{AUTOMATIC, LIBRARY, PROFILE};
use super::wire::{Backend, Bundle, Counted, Indexer, Listed, Roots, Shelf};
use super::{tracing, unsupported, DroppedNeedle};
use crate::adapter::UPSTREAM;

const BUNDLE: &str = "/api/v3/admin/support-bundle";

const ASKED_COUNT: &str = "/api/v3/requests/active/count";

pub(super) const INDEXERS: &str = "/api/v3/settings/indexers";

pub(super) const SEARCH_BACKEND: &str = "/api/v3/settings/indexers/search-backend";

const ALBUMS: &str = "/api/v3/library/albums";

/// The search backend that searches DroppedNeedle's own Newznab indexers.
const OWN_INDEXERS: &str = "indexers";

/// How many albums a page of the library holds: DroppedNeedle's most.
const SHELF_PAGE: &str = "200";

/// The field of DroppedNeedle's library settings the revision a save names is in.
const REVISION: &str = "policy_revision";

const ROOTS: &str = "library_roots";

pub(super) const MUSIC_ALONE: &str = "DroppedNeedle curates music alone";

pub(super) const NO_FORMATS: &str = "DroppedNeedle holds no custom formats";

pub(super) const NO_UPGRADES: &str =
    "DroppedNeedle's upgrades are asked for album by album, by its own id";

pub(super) const NO_HARDLINKS: &str =
    "DroppedNeedle's API says nothing of whether it imports by hard link";

pub(super) const NO_RECORDS: &str = "DroppedNeedle carries no records to or from another curator";

pub(super) const NO_FORMAT_CHOICE: &str =
    "DroppedNeedle's download policy is set in its own settings";

pub(super) const NO_QUEUE: &str =
    "DroppedNeedle's API answers no queue in the shape a download client's is";

pub(super) const NO_RELEASES: &str =
    "DroppedNeedle's API answers no release it would grab without searching";

pub(super) const NOT_RECOUNTED: &str = "DroppedNeedle posts nothing it does to an address";

const PROWLARR_UNCOUNTED: &str =
    "DroppedNeedle searches through Prowlarr, whose indexers its API does not count";

pub(super) const NO_REGRAB: &str =
    "DroppedNeedle's API names no release a dropped download could be grabbed again by";

impl DroppedNeedle {
    async fn shelf(&self) -> Result<Vec<Listed>, Failure> {
        let mut listed = Vec::new();
        let mut after: Option<String> = None;
        loop {
            let mut fields = vec![("limit", SHELF_PAGE)];
            if let Some(after) = after.as_deref() {
                fields.push(("after", after));
            }
            let page: Shelf = self
                .read(
                    &format!("{ALBUMS}?{}", form_encoded(&fields)),
                    "the albums DroppedNeedle holds could not be read",
                )
                .await?;
            listed.extend(page.items);
            match page
                .next
                .filter(|next| !next.is_empty() && Some(next) != after.as_ref())
            {
                Some(next) => after = Some(next),
                None => return Ok(listed),
            }
        }
    }
}

fn music_alone(kind: TitleKind) -> Result<(), Failure> {
    if kind == TitleKind::Music {
        Ok(())
    } else {
        Err(unsupported(MUSIC_ALONE))
    }
}

fn curated(listed: Listed) -> CuratedTitle {
    CuratedTitle {
        reference: 0,
        id: listed.release_group_mbid.map(CuratorId::from),
        year: listed.year.and_then(|year| u32::try_from(year).ok()),
        monitored: false,
        files: listed.track_count,
        title: listed.title,
        seasons: Vec::new(),
    }
}

#[async_trait]
impl Client for DroppedNeedle {
    async fn identity(&self) -> Result<Identity, Failure> {
        let bundle: Bundle = self
            .read(BUNDLE, "the release DroppedNeedle runs could not be read")
            .await?;
        Ok(Identity {
            name: UPSTREAM.to_owned(),
            version: bundle.version,
        })
    }

    async fn register_download_client(&self, client: &DownloadClient) -> Result<(), Failure> {
        self.register(client).await
    }

    async fn update_download_client(
        &self,
        id: &str,
        client: &DownloadClient,
    ) -> Result<(), Failure> {
        self.update(id, client).await
    }

    async fn set_client_field(
        &self,
        id: &str,
        field: &str,
        value: Option<&str>,
    ) -> Result<(), Failure> {
        self.set_field(id, field, value).await
    }

    async fn forget_download_client(&self, id: &str) -> Result<(), Failure> {
        self.forget(id).await
    }

    async fn test_download_clients(&self) -> Result<Vec<ClientProbe>, Failure> {
        self.test_clients().await
    }

    async fn register_root_folder(&self, folder: &RootFolder) -> Result<(), Failure> {
        if folder.media_type != MUSIC {
            return Err(unsupported(MUSIC_ALONE));
        }
        let mut settings: Map<String, Value> = self
            .read(LIBRARY, "DroppedNeedle's library folders could not be read")
            .await?;
        let held: Roots =
            serde_json::from_value(Value::Object(settings.clone())).map_err(|_| {
                self.endpoint
                    .refused_itself("DroppedNeedle's library folders could not be read")
            })?;
        if held
            .library_roots
            .iter()
            .any(|root| root.path == folder.path)
        {
            return Ok(());
        }
        let revision = settings.remove(REVISION).unwrap_or(Value::Null);
        let Some(Value::Array(roots)) = settings.get_mut(ROOTS) else {
            return Err(self
                .endpoint
                .refused_itself("DroppedNeedle's library folders could not be read"));
        };
        roots.push(json!({
            "id": folder.path,
            "label": folder.path,
            "path": folder.path,
            "policy": AUTOMATIC,
        }));
        self.write(
            Method::Put,
            LIBRARY,
            Some(&json!({ "settings": settings, "expected_policy_revision": revision })),
        )
        .await
    }

    async fn root_folders(&self) -> Result<Vec<RegisteredFolder>, Failure> {
        let roots: Roots = self
            .read(LIBRARY, "DroppedNeedle's library folders could not be read")
            .await?;
        Ok(roots
            .library_roots
            .into_iter()
            .map(|root| RegisteredFolder {
                id: root.id,
                path: root.path,
            })
            .collect())
    }

    async fn download_clients(&self) -> Result<Vec<RegisteredClient>, Failure> {
        self.held_clients().await
    }

    async fn quality_profiles(&self) -> Result<Vec<QualityProfile>, Failure> {
        Ok(vec![QualityProfile {
            id: PROFILE,
            name: self.quality().await?,
        }])
    }
}

#[async_trait]
impl Catalogue for DroppedNeedle {
    async fn lookup(&self, _kind: Kind, _term: &str) -> Result<Vec<CatalogueEntry>, Failure> {
        Err(unsupported(MUSIC_ALONE))
    }

    async fn add_plan(&self, _kind: Kind) -> Result<AddPlan, Failure> {
        Err(unsupported(MUSIC_ALONE))
    }

    async fn add(
        &self,
        _kind: Kind,
        _entry: &CatalogueEntry,
        _plan: &AddPlan,
    ) -> Result<Added, Failure> {
        Err(unsupported(MUSIC_ALONE))
    }

    async fn indexer_count(&self) -> Result<usize, Failure> {
        let backend: Backend = self
            .read(
                SEARCH_BACKEND,
                "where DroppedNeedle searches could not be read",
            )
            .await?;
        if backend.backend != OWN_INDEXERS {
            return Err(unsupported(PROWLARR_UNCOUNTED));
        }
        let indexers: Vec<Indexer> = self
            .read(INDEXERS, "DroppedNeedle's indexers could not be read")
            .await?;
        Ok(indexers.iter().filter(|indexer| indexer.enabled).count())
    }
}

#[async_trait]
impl Maintenance for DroppedNeedle {
    async fn search_upgrades(&self, _kind: TitleKind) -> Result<(), Failure> {
        Err(unsupported(NO_UPGRADES))
    }

    async fn wanting(&self) -> Result<bool, Failure> {
        let asked: Counted = self
            .read(
                ASKED_COUNT,
                "how many asks DroppedNeedle holds could not be read",
            )
            .await?;
        Ok(asked.count > 0)
    }

    async fn cutoff_unmet(&self, _kind: TitleKind) -> Result<CutoffUnmet, Failure> {
        Err(unsupported(NO_UPGRADES))
    }
}

#[async_trait]
impl CustomFormats for DroppedNeedle {
    async fn custom_formats(&self) -> Result<Scored, Failure> {
        Err(unsupported(NO_FORMATS))
    }

    async fn remove_custom_format(&self, _id: u32) -> Result<(), Failure> {
        Err(unsupported(NO_FORMATS))
    }

    async fn matched(&self, _release: &str) -> Result<Matched, Failure> {
        Err(unsupported(NO_FORMATS))
    }
}

#[async_trait]
impl Importing for DroppedNeedle {
    async fn hardlinks(&self) -> Result<bool, Failure> {
        Err(unsupported(NO_HARDLINKS))
    }

    async fn set_hardlinks(&self, _hardlink: bool) -> Result<(), Failure> {
        Err(unsupported(NO_HARDLINKS))
    }
}

#[async_trait]
impl Carrying for DroppedNeedle {
    async fn records(&self, _kind: Record) -> Result<Vec<Carried>, Failure> {
        Err(unsupported(NO_RECORDS))
    }

    async fn carry(&self, _kind: Record, _item: &Carried) -> Result<(), Failure> {
        Err(unsupported(NO_RECORDS))
    }
}

#[async_trait]
impl Clearing for DroppedNeedle {
    async fn files(&self, _kind: Kind, _id: &CuratorId) -> Result<Vec<CuratedFile>, Failure> {
        Err(unsupported(MUSIC_ALONE))
    }

    async fn delete_files(
        &self,
        _kind: Kind,
        _id: &CuratorId,
        _files: &[CuratorId],
    ) -> Result<Vec<DeletedFile>, Failure> {
        Err(unsupported(MUSIC_ALONE))
    }
}

#[async_trait]
impl Queues for DroppedNeedle {
    async fn queue(&self) -> Result<Queue, Failure> {
        Err(unsupported(NO_QUEUE))
    }
}

#[async_trait]
impl QualityReleases for DroppedNeedle {
    async fn probe_releases(&self, _kind: TitleKind) -> Result<ReleaseProbe, Failure> {
        Err(unsupported(NO_RELEASES))
    }
}

#[async_trait]
impl MusicQuality for DroppedNeedle {
    async fn apply_music_format(&self, _format: Format) -> Result<(), Failure> {
        Err(unsupported(NO_FORMAT_CHOICE))
    }
}

#[async_trait]
impl Pipeline for DroppedNeedle {
    async fn library(&self, kind: TitleKind) -> Result<Vec<FoundItem>, Failure> {
        music_alone(kind)?;
        self.albums_asked().await
    }

    async fn find_items(&self, kind: TitleKind, term: &str) -> Result<Vec<FoundItem>, Failure> {
        let needle = term.to_lowercase();
        Ok(self
            .library(kind)
            .await?
            .into_iter()
            .filter(|item| item.title.to_lowercase().contains(&needle))
            .collect())
    }

    async fn item_history(
        &self,
        kind: TitleKind,
        id: &CuratorId,
    ) -> Result<Vec<TraceEvent>, Failure> {
        music_alone(kind)?;
        Ok(self
            .tasks_for(id)
            .await?
            .iter()
            .flat_map(tracing::events)
            .collect())
    }

    async fn item_queue(&self, kind: TitleKind, id: &CuratorId) -> Result<Vec<QueueItem>, Failure> {
        music_alone(kind)?;
        Ok(self
            .tasks_for(id)
            .await?
            .iter()
            .filter_map(tracing::queued)
            .collect())
    }

    async fn item_parts(
        &self,
        kind: TitleKind,
        _id: &CuratorId,
        _season: Option<u32>,
    ) -> Result<Vec<ItemPart>, Failure> {
        music_alone(kind)?;
        Ok(Vec::new())
    }

    async fn stuck_items(&self, kind: TitleKind) -> Result<Vec<StuckItem>, Failure> {
        music_alone(kind)?;
        self.stuck().await
    }
}

#[async_trait]
impl Fulfilling for DroppedNeedle {
    async fn catalogued(
        &self,
        _kind: Kind,
        _reference: i64,
    ) -> Result<Option<CuratedTitle>, Failure> {
        Err(unsupported(MUSIC_ALONE))
    }

    async fn titles(&self, kind: TitleKind) -> Result<Vec<CuratedTitle>, Failure> {
        music_alone(kind)?;
        Ok(self.shelf().await?.into_iter().map(curated).collect())
    }

    async fn held_title(
        &self,
        _kind: Kind,
        _id: &CuratorId,
    ) -> Result<Option<CuratedTitle>, Failure> {
        Err(unsupported(MUSIC_ALONE))
    }

    async fn request(&self, _kind: Kind, _request: &TitleRequest) -> Result<CuratedTitle, Failure> {
        Err(unsupported(MUSIC_ALONE))
    }

    async fn search(&self, kind: TitleKind, id: &CuratorId) -> Result<(), Failure> {
        music_alone(kind)?;
        self.asked_again(id).await
    }

    async fn remove(&self, _kind: Kind, _id: &CuratorId) -> Result<(), Failure> {
        Err(unsupported(MUSIC_ALONE))
    }

    async fn downloading(&self, kind: TitleKind) -> Result<Vec<Downloading>, Failure> {
        music_alone(kind)?;
        self.under_way().await
    }

    async fn unqueue(
        &self,
        _kind: TitleKind,
        _id: &CuratorId,
        _blocklist: bool,
    ) -> Result<String, Failure> {
        Err(unsupported(NO_REGRAB))
    }

    async fn grab(
        &self,
        _kind: TitleKind,
        _id: &CuratorId,
        _release: &str,
    ) -> Result<Grabbed, Failure> {
        Err(unsupported(NO_REGRAB))
    }
}

#[async_trait]
impl Recounting for DroppedNeedle {
    async fn events(
        &self,
        _address: Option<&str>,
        _pin: Option<&str>,
        _key: Option<&str>,
        _every: Option<u32>,
    ) -> Result<Option<Heard>, Failure> {
        Err(unsupported(NOT_RECOUNTED))
    }
}

#[cfg(test)]
mod tests;
