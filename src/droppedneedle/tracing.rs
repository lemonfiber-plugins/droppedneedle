//! What DroppedNeedle tells of the albums asked of it, each named by its release group's
//! MusicBrainz id: the asks, the download tasks it ran for one, and an ask made again.

use std::collections::BTreeSet;
use std::time::{Duration, UNIX_EPOCH};

use lemonfiber_adapter_kit::endpoint::form_encoded;
use lemonfiber_ports::http::Method;
use lemonfiber_ports::service::stage::{Outcome, Stage};
use lemonfiber_ports::service::{
    CuratorId, DownloadState, Downloading, Failure, FoundItem, QueueItem, StuckItem, TraceEvent,
};
use lemonfiber_ports::Instant;

use super::wire::{an_mbid, year, Ask, Asks, Task, Tasks};
use super::DroppedNeedle;

const ACTIVE: &str = "/api/v3/requests/active";

const HISTORY: &str = "/api/v3/requests/history";

const TASKS: &str = "/api/v3/downloads/tasks";

const RETRY: &str = "/api/v3/requests/retry";

/// The most asks or tasks a page of DroppedNeedle's holds.
const PAGE: &str = "100";

const ALBUM: &str = "album";

const THE_ASKS: &str = "the albums asked of DroppedNeedle could not be read";

const THE_TASKS: &str = "DroppedNeedle's downloads could not be read";

/// The statuses an ask DroppedNeedle no longer fetches for ends in.
const DROPPED: [&str; 2] = ["cancelled", "rejected"];

/// The statuses of a task still under way, with the stage and state each is at.
const UNDER_WAY: [(&str, Stage, DownloadState); 3] = [
    ("queued", Stage::Grabbed, DownloadState::Queued),
    (
        "downloading",
        Stage::Downloading,
        DownloadState::Downloading,
    ),
    ("processing", Stage::Importing, DownloadState::Downloading),
];

/// The statuses of a task that stopped short of the whole album.
const FELL_SHORT: [&str; 2] = ["failed", "partial"];

const COMPLETED: &str = "completed";

const NOT_AN_ALBUM: &str = "the id names no album DroppedNeedle was asked for";

impl DroppedNeedle {
    /// Every album asked of DroppedNeedle, live asks first, each once.
    pub(super) async fn albums_asked(&self) -> Result<Vec<FoundItem>, Failure> {
        let live: Asks = self.read(ACTIVE, THE_ASKS).await?;
        let mut asks = live.items;
        let mut page = 1;
        loop {
            let settled: Asks = self
                .read(
                    &format!(
                        "{HISTORY}?{}",
                        form_encoded(&[
                            ("page", &page.to_string()),
                            ("page_size", PAGE),
                            ("kind", ALBUM)
                        ])
                    ),
                    THE_ASKS,
                )
                .await?;
            asks.extend(settled.items);
            if page >= settled.total_pages {
                break;
            }
            page += 1;
        }
        let mut named = BTreeSet::new();
        Ok(asks
            .into_iter()
            .filter(|ask| ask.request_kind == ALBUM && named.insert(ask.musicbrainz_id.clone()))
            .map(found)
            .collect())
    }

    /// The download tasks DroppedNeedle ran for the album `id`, newest first.
    pub(super) async fn tasks_for(&self, id: &CuratorId) -> Result<Vec<Task>, Failure> {
        self.tasks(&[("release_group_mbid", self.release_group(id)?)])
            .await
    }

    /// `id` as the release group's MusicBrainz id it names an album by.
    fn release_group<'a>(&self, id: &'a CuratorId) -> Result<&'a str, Failure> {
        Some(id.as_str())
            .filter(|id| an_mbid(id))
            .ok_or_else(|| self.endpoint.refused_itself(NOT_AN_ALBUM))
    }

    /// The download tasks DroppedNeedle holds in each of `statuses`.
    async fn tasks_in(&self, statuses: &[&str]) -> Result<Vec<Task>, Failure> {
        let mut tasks = Vec::new();
        for status in statuses {
            tasks.extend(self.tasks(&[("status", status)]).await?);
        }
        Ok(tasks)
    }

    async fn tasks(&self, filter: &[(&str, &str)]) -> Result<Vec<Task>, Failure> {
        let mut fields = vec![("page_size", PAGE)];
        fields.extend_from_slice(filter);
        let page: Tasks = self
            .read(&format!("{TASKS}?{}", form_encoded(&fields)), THE_TASKS)
            .await?;
        Ok(page.items)
    }

    /// Every album whose download stopped short of the whole of it, each once.
    pub(super) async fn stuck(&self) -> Result<Vec<StuckItem>, Failure> {
        let mut named = BTreeSet::new();
        Ok(self
            .tasks_in(&FELL_SHORT)
            .await?
            .into_iter()
            .filter(|task| named.insert(task.album_title.clone()))
            .map(|task| StuckItem {
                title: task.album_title,
                stage: Stage::Downloading,
                queued: Some(CuratorId::from(task.id)),
                title_id: Some(CuratorId::from(task.release_group_mbid)),
                release: None,
            })
            .collect())
    }

    /// Every album download under way or stopped short.
    pub(super) async fn under_way(&self) -> Result<Vec<Downloading>, Failure> {
        let statuses: Vec<&str> = UNDER_WAY
            .iter()
            .map(|(status, _, _)| *status)
            .chain(FELL_SHORT)
            .collect();
        Ok(self
            .tasks_in(&statuses)
            .await?
            .into_iter()
            .map(downloading)
            .collect())
    }

    /// Ask DroppedNeedle for the album `id` again.
    pub(super) async fn asked_again(&self, id: &CuratorId) -> Result<(), Failure> {
        self.write(
            Method::Post,
            &format!(
                "{RETRY}/{}?{}",
                self.release_group(id)?,
                form_encoded(&[("kind", ALBUM)])
            ),
            None,
        )
        .await
    }
}

fn found(ask: Ask) -> FoundItem {
    FoundItem {
        monitored: !DROPPED.contains(&ask.status.as_str()),
        has_file: ask.in_library,
        year: year(ask.year).filter(|year| *year > 0),
        title: ask.album_title,
        id: CuratorId::from(ask.musicbrainz_id),
        reference: None,
    }
}

/// What `task` tells of its album's journey: grabbed when it began, then imported or
/// failed where it ended so.
pub(super) fn events(task: &Task) -> Vec<TraceEvent> {
    let ended = match task.status.as_str() {
        COMPLETED => Some((
            Outcome::Imported,
            task.completed_at.unwrap_or(task.updated_at),
        )),
        status if FELL_SHORT.contains(&status) => Some((Outcome::DownloadFailed, task.updated_at)),
        _ => None,
    };
    std::iter::once((Outcome::Grabbed, task.created_at))
        .chain(ended)
        .map(|(outcome, at)| TraceEvent {
            outcome,
            at: at_second(at),
            part: None,
        })
        .collect()
}

/// Where `task` stands in the queue, where it is still there.
pub(super) fn queued(task: &Task) -> Option<QueueItem> {
    let stuck = FELL_SHORT.contains(&task.status.as_str());
    let stage = if stuck {
        Stage::Downloading
    } else {
        under_way_as(task)?.0
    };
    Some(QueueItem {
        part: None,
        stage,
        stuck,
    })
}

fn under_way_as(task: &Task) -> Option<(Stage, DownloadState)> {
    UNDER_WAY
        .iter()
        .find(|(status, _, _)| *status == task.status)
        .map(|(_, stage, state)| (*stage, *state))
}

fn downloading(task: Task) -> Downloading {
    let bytes = task
        .total_size_bytes
        .and_then(|bytes| u64::try_from(bytes).ok())
        .unwrap_or_default();
    let done = u64::try_from(task.downloaded_bytes).unwrap_or_default();
    Downloading {
        state: under_way_as(&task).map_or(DownloadState::Failed, |(_, state)| state),
        title_id: CuratorId::from(task.release_group_mbid),
        release: task.album_title,
        bytes,
        left: bytes.saturating_sub(done),
        expected: None,
        download_id: None,
        queued: Some(CuratorId::from(task.id)),
        episode: None,
    }
}

/// The instant `seconds` after the epoch names, where it names one.
fn at_second(seconds: f64) -> Option<Instant> {
    Duration::try_from_secs_f64(seconds)
        .ok()
        .filter(|since| !since.is_zero())
        .map(|since| Instant::of(UNIX_EPOCH + since))
}

#[cfg(test)]
mod tests;
