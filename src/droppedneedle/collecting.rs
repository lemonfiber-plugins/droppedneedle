//! `music.curate` as DroppedNeedle answers it: albums and artists found in MusicBrainz
//! through it, asked for as requests it searches for at once, and removed with their files.

use async_trait::async_trait;
use lemonfiber_adapter_kit::endpoint::form_encoded;
use lemonfiber_adapter_kit::guarding::Part;
use lemonfiber_ports::http::Method;
use lemonfiber_ports::service::{
    AskedWith, Candidate, Candidates, CuratedUnit, Failure, MusicAsk, MusicCurating, MusicUnit,
    Profile,
};
use serde_json::json;

use super::wire::{
    album_state, an_mbid, artist_state, year, Album, Artist, Following, Hit, Intake, Owned, Policy,
    RecycleBin, Releases, Roots, Searched, Shelved, Status,
};
use super::{unsupported, DroppedNeedle};

const SEARCH: &str = "/api/v3/search";

const NOT_ASKED: &str = "DroppedNeedle did not take what was asked for";

/// Each reason DroppedNeedle gives for it.
const NOT_RECORDED: [&str; 2] = [
    "Request could not be recorded",
    "Batch request could not be recorded",
];

const FOLLOWING: &str = "/api/v3/following/artists";

const ASK_ALBUM: &str = "/api/v3/requests/albums";

const ASK_BATCH: &str = "/api/v3/requests/batches";

const ASKED: &str = "/api/v3/requests/active";

const POLICY: &str = "/api/v3/settings/download-clients/policy";

pub(super) const LIBRARY: &str = "/api/v3/settings/library";

/// The policy of a library folder DroppedNeedle manages by itself.
pub(super) const AUTOMATIC: &str = "automatic";

/// How many candidates a page of a lookup holds.
const PAGE: usize = 20;

/// How many albums of a discography one read asks for: DroppedNeedle's most.
const RELEASES_PAGE: u32 = 200;

/// How many albums one batch asks for: DroppedNeedle's most.
const BATCH_MOST: usize = 500;

/// The one quality profile and the one metadata profile a request names.
pub(super) const PROFILE: u32 = 1;

/// What the one metadata profile is called: where DroppedNeedle catalogues everything from.
const METADATA: &str = "MusicBrainz";

const NO_SUCH_PAGE: &str = "that page begins nowhere a lookup gives";

const NOT_IN_THE_CATALOGUE: &str = "its catalogue holds no such reference";

const NO_SUCH_QUALITY: &str = "it holds no such quality profile";

const NO_SUCH_METADATA: &str = "it holds no such metadata profile";

const NOT_ITS_ROOT: &str = "it files a download into the first of its library folders it \
     manages by itself, which is not that folder";

const NO_ROOT: &str = "it holds no library folder it manages by itself, so it files no download";

const SEARCHES_ALL: &str = "DroppedNeedle searches for everything it is asked for";

const NOT_HELD: &str = "it holds no such album or artist";

const NOT_SAID: &str =
    "it does not say which albums of this artist it holds, so where their files \
     are is not known";

const RECYCLE_BIN: &str = "/api/v3/library/recycle-bin?limit=1";

const TAKES: &str = "removing this takes the music and any covers, lyrics, playlists and logs beside \
     it, and it does not say beforehand which files those are. It moves them to its own recycle bin";

const KEPT_UNKNOWN: &str = ", and how long it keeps them there is not known";

impl DroppedNeedle {
    /// The first library folder DroppedNeedle manages by itself, where a download is filed.
    pub(super) async fn filing_root(&self) -> Result<Option<String>, Failure> {
        let roots: Roots = self
            .read(LIBRARY, "DroppedNeedle's library folders could not be read")
            .await?;
        Ok(roots
            .library_roots
            .into_iter()
            .find(|root| root.policy == AUTOMATIC)
            .map(|root| root.path))
    }

    /// What the one quality profile is called: the bounds of DroppedNeedle's download policy.
    pub(super) async fn quality(&self) -> Result<String, Failure> {
        let policy: Policy = self
            .read(POLICY, "DroppedNeedle's download policy could not be read")
            .await?;
        Ok(if policy.quality_min == policy.quality_max {
            policy.quality_max
        } else {
            format!("{} to {}", policy.quality_min, policy.quality_max)
        })
    }

    async fn album(&self, reference: &str) -> Result<Option<Album>, Failure> {
        if !an_mbid(reference) {
            return Ok(None);
        }
        self.found(
            &format!("/api/v3/albums/{reference}/basic"),
            "the album could not be read",
        )
        .await
    }

    async fn artist(&self, reference: &str) -> Result<Option<Artist>, Failure> {
        if !an_mbid(reference) {
            return Ok(None);
        }
        self.found(
            &format!("/api/v3/artists/{reference}"),
            "the artist could not be read",
        )
        .await
    }

    async fn followed(&self) -> Result<Vec<String>, Failure> {
        let following: Following = self
            .read(
                FOLLOWING,
                "the artists DroppedNeedle follows could not be read",
            )
            .await?;
        Ok(following
            .artists
            .into_iter()
            .map(|artist| artist.artist_mbid.to_ascii_lowercase())
            .collect())
    }

    async fn asked_for(&self, path: &str, body: &serde_json::Value) -> Result<(), Failure> {
        let intake: Intake = self
            .written(
                Method::Post,
                path,
                body,
                "what DroppedNeedle made of the ask could not be read",
            )
            .await?;
        if intake.success {
            Ok(())
        } else {
            Err(self
                .endpoint
                .refused_for(NOT_ASKED, &intake.message, &NOT_RECORDED))
        }
    }

    async fn ask_album(&self, album: &Album) -> Result<(), Failure> {
        self.asked_for(
            ASK_ALBUM,
            &json!({
                "musicbrainz_id": album.musicbrainz_id,
                "album": album.title,
                "artist": album.artist_name,
                "artist_mbid": album.artist_id,
                "year": album.year,
            }),
        )
        .await
    }

    /// Follow `artist` with its later albums fetched, and ask in one batch for every album
    /// of its discography already out that the library neither holds nor has asked for.
    async fn ask_artist(&self, artist: &Artist) -> Result<(), Failure> {
        let reference = &artist.musicbrainz_id;
        self.write(
            Method::Put,
            &format!("/api/v3/artists/{reference}/follow"),
            Some(&json!({ "followed": true, "artist_name": artist.name })),
        )
        .await?;
        self.write(
            Method::Put,
            &format!("/api/v3/artists/{reference}/auto-download"),
            Some(&json!({ "enabled": true })),
        )
        .await?;
        let today = self.today();
        let mut items = Vec::new();
        let mut offset = 0;
        loop {
            let page: Releases = self
                .read(
                    &format!(
                        "/api/v3/artists/{reference}/releases?{}",
                        form_encoded(&[
                            ("offset", &offset.to_string()),
                            ("limit", &RELEASES_PAGE.to_string()),
                        ])
                    ),
                    "the artist's albums could not be read",
                )
                .await?;
            items.extend(
                page.albums
                    .iter()
                    .filter(|album| album.out_by(&today) && !album.in_library && !album.requested)
                    .map(|album| {
                        json!({
                            "musicbrainz_id": album.id,
                            "album_title": album.title,
                            "artist_mbid": reference,
                            "artist_name": artist.name,
                            "year": album.year,
                        })
                    }),
            );
            match page
                .next_offset
                .filter(|next| page.has_more && *next > offset)
            {
                Some(next) => offset = next,
                None => break,
            }
        }
        for batch in items.chunks(BATCH_MOST) {
            self.asked_for(ASK_BATCH, &json!({ "items": batch }))
                .await?;
        }
        Ok(())
    }

    /// What the library holds of the album `reference` names.
    async fn standing(&self, reference: &str) -> Result<Status, Failure> {
        self.read(
            &format!("/api/v3/library/albums/{reference}/status"),
            "what the library holds of the album could not be read",
        )
        .await
    }

    /// The albums of the artist `reference` names that the library holds.
    async fn owned(&self, reference: &str) -> Result<Owned, Failure> {
        self.read(
            &format!("/api/v3/artists/{reference}/owned-releases"),
            "the artist's albums the library holds could not be read",
        )
        .await
    }

    /// Whether the library holds an album of the artist `reference` names that a removal takes.
    async fn holds_an_album_of(&self, reference: &str) -> Result<bool, Failure> {
        let Some(artist) = self.artist(reference).await? else {
            return Ok(false);
        };
        if !artist.followed && !artist.in_library {
            return Ok(false);
        }
        let owned = self.owned(reference).await?;
        if !owned.complete {
            return Err(self.endpoint.refused_itself(NOT_SAID));
        }
        for album in owned.items.iter().filter(|album| an_mbid(&album.id)) {
            if self.standing(&album.id).await?.album_id.is_some() {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Why it is not known which files a removal takes, with what becomes of them: DroppedNeedle
    /// removes nothing without a recycle bin, and empties it after the days its settings say.
    async fn taken_with_others(&self) -> Failure {
        let bin: Result<RecycleBin, Failure> = self
            .read(RECYCLE_BIN, "DroppedNeedle's recycle bin could not be read")
            .await;
        match bin.ok().and_then(|bin| bin.retention_days) {
            Some(days) => self.endpoint.refused_saying(&[
                Part::Own(TAKES),
                Part::Own(" and deletes them for good after "),
                Part::Number(days),
                Part::Own(if days == 1 { " day" } else { " days" }),
                Part::Own(", or sooner where somebody empties it"),
            ]),
            None => self.endpoint.refused_in_parts(&[TAKES, KEPT_UNKNOWN]),
        }
    }

    /// Remove the album `reference` names with its files, or take back the ask for it where
    /// the library does not hold it; false where neither is there.
    async fn removed_album(&self, reference: &str) -> Result<bool, Failure> {
        let status = self.standing(reference).await?;
        if let Some(id) = status.album_id {
            let shelved: Shelved = self
                .read(
                    &format!("/api/v3/library/albums/{id}"),
                    "the album the library holds could not be read",
                )
                .await?;
            self.write(
                Method::Delete,
                &format!(
                    "/api/v3/library/albums/{id}?{}",
                    form_encoded(&[
                        ("expected_revision", &shelved.row_revision.to_string()),
                        (
                            "expected_listing_revision",
                            &shelved.listing_revision.to_string()
                        ),
                        ("delete_files", "true"),
                    ])
                ),
                None,
            )
            .await?;
            return Ok(true);
        }
        let asked = self
            .album(reference)
            .await?
            .is_some_and(|album| album.requested);
        if asked {
            self.write(Method::Delete, &format!("{ASKED}/{reference}"), None)
                .await?;
        }
        Ok(asked)
    }

    async fn removed_artist(&self, reference: &str) -> Result<bool, Failure> {
        let Some(artist) = self.artist(reference).await? else {
            return Ok(false);
        };
        if !artist.followed && !artist.in_library {
            return Ok(false);
        }
        if artist.followed {
            self.write(
                Method::Put,
                &format!("/api/v3/artists/{reference}/follow"),
                Some(&json!({ "followed": false })),
            )
            .await?;
        }
        let owned = self.owned(reference).await?;
        for album in owned.items {
            if an_mbid(&album.id) {
                self.removed_album(&album.id).await?;
            }
        }
        Ok(true)
    }
}

fn hit(unit: MusicUnit, hit: Hit, followed: &[String]) -> Option<Candidate> {
    let reference = hit.musicbrainz_id.filter(|id| an_mbid(id))?;
    let state = match unit {
        MusicUnit::Album => album_state(hit.in_library, hit.requested),
        MusicUnit::Artist => artist_state(
            hit.in_library,
            followed.contains(&reference.to_ascii_lowercase()),
        ),
    };
    Some(Candidate {
        reference,
        name: hit.title,
        by: match unit {
            MusicUnit::Album => hit.artist,
            MusicUnit::Artist => None,
        },
        year: year(hit.year),
        cover: None,
        format: None,
        state,
        approximate: false,
    })
}

#[async_trait]
impl MusicCurating for DroppedNeedle {
    async fn lookup(
        &self,
        unit: MusicUnit,
        term: &str,
        after: Option<&str>,
    ) -> Result<Candidates, Failure> {
        let offset = match after {
            None => 0,
            Some(after) => after
                .parse::<usize>()
                .map_err(|_| self.endpoint.refused_itself(NO_SUCH_PAGE))?,
        };
        if term.trim().is_empty() {
            return Ok(Candidates::default());
        }
        let bucket = match unit {
            MusicUnit::Album => "albums",
            MusicUnit::Artist => "artists",
        };
        let searched: Searched = self
            .read(
                &format!(
                    "{SEARCH}/{bucket}?{}",
                    form_encoded(&[
                        ("q", term),
                        ("limit", &PAGE.to_string()),
                        ("offset", &offset.to_string()),
                    ])
                ),
                "what DroppedNeedle found could not be read",
            )
            .await?;
        let followed = match unit {
            MusicUnit::Album => Vec::new(),
            MusicUnit::Artist => self.followed().await?,
        };
        let next = (searched.results.len() == PAGE).then(|| (offset + PAGE).to_string());
        Ok(Candidates {
            found: searched
                .results
                .into_iter()
                .filter_map(|found| hit(unit, found, &followed))
                .collect(),
            next,
        })
    }

    async fn candidate(
        &self,
        unit: MusicUnit,
        reference: &str,
    ) -> Result<Option<Candidate>, Failure> {
        Ok(match unit {
            MusicUnit::Album => self.album(reference).await?.map(Album::candidate),
            MusicUnit::Artist => self.artist(reference).await?.map(Artist::candidate),
        })
    }

    async fn request(&self, ask: &MusicAsk) -> Result<Candidate, Failure> {
        if !ask.search {
            return Err(unsupported(SEARCHES_ALL));
        }
        if ask.quality_profile != i64::from(PROFILE) {
            return Err(self.endpoint.refused_itself(NO_SUCH_QUALITY));
        }
        if ask.metadata_profile != i64::from(PROFILE) {
            return Err(self.endpoint.refused_itself(NO_SUCH_METADATA));
        }
        match self.filing_root().await? {
            None => return Err(self.endpoint.refused_itself(NO_ROOT)),
            Some(root) if root != ask.root_folder => {
                return Err(self.endpoint.refused_itself(NOT_ITS_ROOT))
            }
            Some(_) => {}
        }
        let not_in_the_catalogue = || self.endpoint.refused_itself(NOT_IN_THE_CATALOGUE);
        match ask.unit {
            MusicUnit::Album => {
                let album = self
                    .album(&ask.reference)
                    .await?
                    .ok_or_else(not_in_the_catalogue)?;
                self.ask_album(&album).await?;
            }
            MusicUnit::Artist => {
                let artist = self
                    .artist(&ask.reference)
                    .await?
                    .ok_or_else(not_in_the_catalogue)?;
                self.ask_artist(&artist).await?;
            }
        }
        self.candidate(ask.unit, &ask.reference)
            .await?
            .ok_or_else(not_in_the_catalogue)
    }

    async fn profiles(&self) -> Result<AskedWith, Failure> {
        Ok(AskedWith {
            units: vec![CuratedUnit::Album, CuratedUnit::Artist],
            root_folders: self.filing_root().await?.into_iter().collect(),
            quality: vec![Profile {
                id: i64::from(PROFILE),
                name: self.quality().await?,
            }],
            metadata: vec![Profile {
                id: i64::from(PROFILE),
                name: METADATA.to_owned(),
            }],
        })
    }

    async fn remove(&self, unit: MusicUnit, reference: &str) -> Result<(), Failure> {
        let removed = if an_mbid(reference) {
            match unit {
                MusicUnit::Album => self.removed_album(reference).await?,
                MusicUnit::Artist => self.removed_artist(reference).await?,
            }
        } else {
            false
        };
        if removed {
            Ok(())
        } else {
            Err(self.endpoint.refused_itself(NOT_HELD))
        }
    }

    async fn files(&self, unit: MusicUnit, reference: &str) -> Result<Vec<String>, Failure> {
        let holds = an_mbid(reference)
            && match unit {
                MusicUnit::Album => self.standing(reference).await?.album_id.is_some(),
                MusicUnit::Artist => self.holds_an_album_of(reference).await?,
            };
        if holds {
            Err(self.taken_with_others().await)
        } else {
            Ok(Vec::new())
        }
    }
}

#[cfg(test)]
mod tests;
