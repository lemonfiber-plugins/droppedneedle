//! What DroppedNeedle's API answers, read as far as this adapter needs it.

use lemonfiber_ports::service::{Candidate, CandidateState};
use serde::Deserialize;

/// The statuses DroppedNeedle answers an id it holds nothing for with: 404 for an id
/// MusicBrainz does not know, 400 for one it refuses.
pub(super) const NAMES_NOTHING: [u16; 2] = [400, 404];

/// How many hyphen-separated groups a MusicBrainz id has, and how long each is.
const MBID_GROUPS: [usize; 5] = [8, 4, 4, 4, 12];

/// One page of one bucket of a search.
#[derive(Deserialize)]
pub(super) struct Searched {
    #[serde(default)]
    pub results: Vec<Hit>,
}

/// One hit of a search.
#[derive(Deserialize)]
pub(super) struct Hit {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub artist: Option<String>,
    #[serde(default)]
    pub year: Option<i32>,
    #[serde(default)]
    pub musicbrainz_id: Option<String>,
    #[serde(default)]
    pub in_library: bool,
    #[serde(default)]
    pub requested: bool,
}

/// An album's header.
#[derive(Deserialize)]
pub(super) struct Album {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub musicbrainz_id: String,
    #[serde(default)]
    pub artist_name: Option<String>,
    #[serde(default)]
    pub artist_id: Option<String>,
    #[serde(default)]
    pub year: Option<i32>,
    #[serde(default)]
    pub in_library: bool,
    #[serde(default)]
    pub requested: bool,
}

/// An artist's header.
#[derive(Deserialize)]
pub(super) struct Artist {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub musicbrainz_id: String,
    #[serde(default)]
    pub in_library: bool,
    #[serde(default)]
    pub followed: bool,
}

/// The artists the adapter's administrator follows.
#[derive(Deserialize)]
pub(super) struct Following {
    #[serde(default)]
    pub artists: Vec<Followed>,
}

/// One artist followed.
#[derive(Deserialize)]
pub(super) struct Followed {
    #[serde(default)]
    pub artist_mbid: String,
}

/// One page of an artist's discography as DroppedNeedle's release-type filters show it.
#[derive(Deserialize)]
pub(super) struct Releases {
    #[serde(default)]
    pub albums: Vec<Release>,
    #[serde(default)]
    pub has_more: bool,
    #[serde(default)]
    pub next_offset: Option<u32>,
}

/// One album of an artist's discography.
#[derive(Deserialize)]
pub(super) struct Release {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub first_release_date: Option<String>,
    #[serde(default)]
    pub year: Option<i32>,
    #[serde(default)]
    pub in_library: bool,
    #[serde(default)]
    pub requested: bool,
}

impl Release {
    /// Whether it came out on or before `today`, a `YYYY-MM-DD` day.
    pub fn out_by(&self, today: &str) -> bool {
        self.first_release_date
            .as_deref()
            .is_some_and(|date| !date.is_empty() && date <= today)
    }
}

/// The release groups of an artist the library holds.
#[derive(Deserialize)]
pub(super) struct Owned {
    #[serde(default)]
    pub items: Vec<OwnedRelease>,
    /// Whether every one the library holds is among them.
    #[serde(default)]
    pub complete: bool,
}

/// One release group of an artist the library holds.
#[derive(Deserialize)]
pub(super) struct OwnedRelease {
    #[serde(default)]
    pub id: String,
}

/// What the library holds of one album.
#[derive(Deserialize)]
pub(super) struct Status {
    #[serde(default)]
    pub album_id: Option<String>,
    /// How many tracks of it the library holds, where DroppedNeedle says.
    #[serde(default)]
    pub track_count: Option<u64>,
}

/// One album the library holds, with the revisions a removal names.
#[derive(Deserialize)]
pub(super) struct Shelved {
    #[serde(default)]
    pub row_revision: i64,
    #[serde(default)]
    pub listing_revision: i64,
}

/// What an ask for an album or a batch of them came to.
#[derive(Deserialize)]
pub(super) struct Intake {
    #[serde(default)]
    pub success: bool,
    #[serde(default)]
    pub message: String,
}

/// One page of the albums the library holds.
#[derive(Deserialize)]
pub(super) struct Shelf {
    #[serde(default)]
    pub items: Vec<Listed>,
    #[serde(default)]
    pub next: Option<String>,
}

/// One album on a page of the library.
#[derive(Deserialize)]
pub(super) struct Listed {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub release_group_mbid: Option<String>,
    #[serde(default)]
    pub year: Option<i32>,
    #[serde(default)]
    pub track_count: u32,
}

/// One library folder.
#[derive(Deserialize)]
pub(super) struct Root {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub path: String,
    #[serde(default)]
    pub policy: String,
}

/// The library folders, in DroppedNeedle's order.
#[derive(Deserialize)]
pub(super) struct Roots {
    #[serde(default)]
    pub library_roots: Vec<Root>,
    /// Which save of them this is.
    #[serde(default)]
    pub policy_revision: String,
}

/// How DroppedNeedle organizes its library, as far as which save of it this is.
#[derive(Deserialize)]
pub(super) struct Managed {
    pub settings_revision: String,
}

/// The phase of a plan that can be read whole.
pub(super) const READY: &str = "ready";

/// Each state of a plan that is still being made.
pub(super) const UNFINISHED: [&str; 2] = ["queued", "running"];

/// A plan of what organizing albums would change, and how far it is.
#[derive(Deserialize)]
pub(super) struct Planning {
    pub job_id: String,
    #[serde(default)]
    pub phase: String,
    #[serde(default)]
    pub state: String,
    #[serde(default)]
    pub operation_row_revision: i64,
}

/// A page of the files a plan is about.
#[derive(Deserialize)]
pub(super) struct Plan {
    pub items: Vec<Planned>,
    #[serde(default)]
    pub next_cursor: Option<String>,
}

/// One file a plan is about: the library folder it is in, and its path in that folder.
#[derive(Deserialize)]
pub(super) struct Planned {
    #[serde(default)]
    pub source_root_id: Option<String>,
    #[serde(default)]
    pub source_relative_path: Option<String>,
}

/// The download policy's quality bounds.
#[derive(Deserialize)]
pub(super) struct Policy {
    #[serde(default)]
    pub quality_min: String,
    #[serde(default)]
    pub quality_max: String,
}

/// Where Usenet searches go.
#[derive(Deserialize)]
pub(super) struct Backend {
    #[serde(default)]
    pub backend: String,
}

/// One Newznab indexer.
#[derive(Deserialize)]
pub(super) struct Indexer {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub api_key: String,
    #[serde(default)]
    pub enabled: bool,
}

/// How many asks are live.
#[derive(Deserialize)]
pub(super) struct Counted {
    #[serde(default)]
    pub count: u64,
}

/// What a support bundle says of the release.
#[derive(Deserialize)]
pub(super) struct Bundle {
    #[serde(default)]
    pub version: String,
}

/// Whether `reference` is spelled as a MusicBrainz id: five groups of hexadecimal digits.
pub(super) fn an_mbid(reference: &str) -> bool {
    let groups: Vec<&str> = reference.split('-').collect();
    groups.len() == MBID_GROUPS.len()
        && groups.iter().zip(MBID_GROUPS).all(|(group, length)| {
            group.len() == length && group.bytes().all(|byte| byte.is_ascii_hexdigit())
        })
}

/// A year DroppedNeedle gives, where a candidate can hold it.
pub(super) fn year(year: Option<i32>) -> Option<u16> {
    year.and_then(|year| u16::try_from(year).ok())
}

/// An album, as a candidate stands.
pub(super) fn album_state(in_library: bool, requested: bool) -> CandidateState {
    if in_library {
        CandidateState::Here
    } else if requested {
        CandidateState::Asked
    } else {
        CandidateState::MayAsk
    }
}

/// An artist, as a candidate stands: partly here while the library holds any of it, since
/// an artist is every album and those that come later.
pub(super) fn artist_state(in_library: bool, followed: bool) -> CandidateState {
    if in_library {
        CandidateState::PartlyHere
    } else if followed {
        CandidateState::Asked
    } else {
        CandidateState::MayAsk
    }
}

impl Album {
    /// It as a candidate.
    pub fn candidate(self) -> Candidate {
        Candidate {
            state: album_state(self.in_library, self.requested),
            reference: self.musicbrainz_id,
            name: self.title,
            by: self.artist_name,
            year: year(self.year),
            cover: None,
            format: None,
            approximate: false,
        }
    }
}

impl Artist {
    /// It as a candidate.
    pub fn candidate(self) -> Candidate {
        Candidate {
            state: artist_state(self.in_library, self.followed),
            reference: self.musicbrainz_id,
            name: self.name,
            by: None,
            year: None,
            cover: None,
            format: None,
            approximate: false,
        }
    }
}

#[cfg(test)]
mod tests;

/// The asks DroppedNeedle holds live, or one page of those it settled.
#[derive(Deserialize)]
pub(super) struct Asks {
    #[serde(default)]
    pub items: Vec<Ask>,
    #[serde(default)]
    pub total_pages: u32,
}

/// One ask for an album or a track, named by its MusicBrainz id.
#[derive(Deserialize)]
pub(super) struct Ask {
    pub musicbrainz_id: String,
    #[serde(default)]
    pub album_title: String,
    #[serde(default)]
    pub year: Option<i32>,
    #[serde(default)]
    pub request_kind: String,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub in_library: Option<bool>,
}

/// One page of DroppedNeedle's download tasks, newest first.
#[derive(Deserialize)]
pub(super) struct Tasks {
    #[serde(default)]
    pub items: Vec<Task>,
}

/// One download task, for one album's release group.
#[derive(Deserialize)]
pub(super) struct Task {
    pub id: String,
    pub release_group_mbid: String,
    #[serde(default)]
    pub album_title: String,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub created_at: f64,
    #[serde(default)]
    pub updated_at: f64,
    #[serde(default)]
    pub completed_at: Option<f64>,
    #[serde(default)]
    pub downloaded_bytes: i64,
    #[serde(default)]
    pub total_size_bytes: Option<i64>,
}
