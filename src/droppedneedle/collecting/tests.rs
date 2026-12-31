use lemonfiber_fixtures::http::Answer;
use lemonfiber_ports::http::Method;
use lemonfiber_ports::service::{
    AskedWith, Candidate, CandidateState, Candidates, CuratedUnit, MusicAsk, MusicCurating,
    MusicUnit, Profile,
};
use serde_json::json;

use super::{
    KEPT_UNKNOWN, NOT_ASKED, NOT_HELD, NOT_IN_THE_CATALOGUE, NOT_ITS_ROOT, NOT_SAID, NO_ROOT,
    NO_SUCH_METADATA, NO_SUCH_PAGE, NO_SUCH_QUALITY, SEARCHES_ALL, TAKES,
};
use crate::droppedneedle::testing::{
    answering, json, posted, refusal, sent, status, unsupported_for, OK_COMPUTER, RADIOHEAD,
};

const ROOT: &str = "/data/media/music";

const ROOTS: &str = r#"{"library_roots":[
    {"id":"held","path":"/data/held","policy":"excluded"},
    {"id":"/data/media/music","path":"/data/media/music","policy":"automatic"},
    {"id":"later","path":"/data/later","policy":"automatic"}],"policy_revision":"r1"}"#;

const POLICY: &str =
    r#"{"quality_min":"mp3_320","quality_max":"lossless","quality_cutoff":"lossless"}"#;

const OK_COMPUTER_HEADER: &str = r#"{"title":"OK Computer","musicbrainz_id":"b1392450-e666-3926-a536-22c65f834433",
    "artist_name":"Radiohead","artist_id":"a74b1b7f-71a5-4011-9441-d0b5e4122711","year":1997,
    "in_library":false,"requested":false}"#;

const RADIOHEAD_HEADER: &str = r#"{"name":"Radiohead","musicbrainz_id":"a74b1b7f-71a5-4011-9441-d0b5e4122711",
    "in_library":false,"followed":false}"#;

fn settled() -> Vec<(Method, &'static str, Vec<Answer>)> {
    vec![
        (Method::Get, "/api/v3/settings/library", json(ROOTS)),
        (
            Method::Get,
            "/api/v3/settings/download-clients/policy",
            json(POLICY),
        ),
    ]
}

fn with(
    mut routes: Vec<(Method, &'static str, Vec<Answer>)>,
) -> Vec<(Method, &'static str, Vec<Answer>)> {
    routes.extend(settled());
    routes
}

fn ask(unit: MusicUnit, reference: &str) -> MusicAsk {
    MusicAsk {
        unit,
        reference: reference.to_owned(),
        root_folder: ROOT.to_owned(),
        quality_profile: 1,
        metadata_profile: 1,
        search: true,
    }
}

fn hits(count: usize) -> String {
    let one = r#"{"kind":"album","title":"Some Album","artist":"Somebody","year":2001,
        "musicbrainz_id":"b1392450-e666-3926-a536-22c65f834433","in_library":false,"requested":false}"#;
    format!(r#"{{"results":[{}]}}"#, vec![one; count].join(","))
}

#[tokio::test]
async fn an_album_lookup_is_a_page_of_what_musicbrainz_finds_through_it_with_where_each_stands() {
    let (droppedneedle, http, _kept) = answering(vec![(
        Method::Get,
        "/api/v3/search/albums",
        json(
            r#"{"bucket":"albums","results":[
            {"kind":"album","title":"OK Computer","artist":"Radiohead","year":1997,
             "musicbrainz_id":"b1392450-e666-3926-a536-22c65f834433","in_library":true,"requested":false},
            {"kind":"album","title":"Unidentified","artist":"Nobody","in_library":true,"requested":false},
            {"kind":"album","title":"Kid A","artist":"Radiohead","year":2000,
             "musicbrainz_id":"6e335887-60ba-38f0-95af-fae7774336bf","in_library":false,"requested":true}]}"#,
        ),
    )]);
    let found = droppedneedle
        .lookup(MusicUnit::Album, "ok computer", None)
        .await
        .ok();
    assert_eq!(
        found,
        Some(Candidates {
            found: vec![
                Candidate {
                    reference: OK_COMPUTER.to_owned(),
                    name: "OK Computer".to_owned(),
                    by: Some("Radiohead".to_owned()),
                    year: Some(1997),
                    cover: None,
                    format: None,
                    state: CandidateState::Here,
                    approximate: false,
                },
                Candidate {
                    reference: "6e335887-60ba-38f0-95af-fae7774336bf".to_owned(),
                    name: "Kid A".to_owned(),
                    by: Some("Radiohead".to_owned()),
                    year: Some(2000),
                    cover: None,
                    format: None,
                    state: CandidateState::Asked,
                    approximate: false,
                },
            ],
            next: None,
        })
    );
    assert_eq!(
        sent(&http),
        ["Get /api/v3/search/albums?q=ok+computer&limit=20&offset=0"]
    );
}

#[tokio::test]
async fn an_artist_lookup_says_which_it_follows_and_which_it_holds_any_of() {
    let (droppedneedle, http, _kept) = answering(vec![
        (
            Method::Get,
            "/api/v3/search/artists",
            json(
                r#"{"results":[
                {"kind":"artist","title":"Radiohead","musicbrainz_id":"A74B1B7F-71A5-4011-9441-D0B5E4122711",
                 "in_library":false,"requested":false},
                {"kind":"artist","title":"Thom Yorke","musicbrainz_id":"8ed2e0b3-aa4c-4e13-bec3-dc7393421e9b",
                 "in_library":true,"requested":false},
                {"kind":"artist","title":"Atoms for Peace","musicbrainz_id":"3cb8ee6a-2b1c-4b67-a1e8-37a6b1b38a3a",
                 "artist":"ignored","in_library":false,"requested":false}]}"#,
            ),
        ),
        (
            Method::Get,
            "/api/v3/following/artists",
            json(
                r#"{"artists":[{"artist_mbid":"a74b1b7f-71a5-4011-9441-d0b5e4122711","name":"Radiohead"}]}"#,
            ),
        ),
    ]);
    let found = droppedneedle
        .lookup(MusicUnit::Artist, "radiohead", None)
        .await
        .map(|page| {
            page.found
                .into_iter()
                .map(|one| (one.name, one.by, one.state))
                .collect::<Vec<_>>()
        })
        .ok();
    assert_eq!(
        found,
        Some(vec![
            ("Radiohead".to_owned(), None, CandidateState::Asked),
            ("Thom Yorke".to_owned(), None, CandidateState::PartlyHere),
            ("Atoms for Peace".to_owned(), None, CandidateState::MayAsk),
        ])
    );
    assert_eq!(
        sent(&http),
        [
            "Get /api/v3/search/artists?q=radiohead&limit=20&offset=0",
            "Get /api/v3/following/artists"
        ]
    );
}

#[tokio::test]
async fn a_full_page_says_where_the_next_begins_and_a_page_begins_where_after_says() {
    let (droppedneedle, http, _kept) = answering(vec![(
        Method::Get,
        "/api/v3/search/albums",
        json(&hits(20)),
    )]);
    let page = droppedneedle
        .lookup(MusicUnit::Album, "some", Some("20"))
        .await
        .ok();
    assert_eq!(page.as_ref().map(|page| page.found.len()), Some(20));
    assert_eq!(page.and_then(|page| page.next), Some("40".to_owned()));
    assert_eq!(
        sent(&http),
        ["Get /api/v3/search/albums?q=some&limit=20&offset=20"]
    );
}

#[tokio::test]
async fn a_page_no_lookup_gives_is_refused_and_no_words_find_nothing_without_asking() {
    let (droppedneedle, http, _kept) = answering(vec![]);
    assert_eq!(
        refusal(
            droppedneedle
                .lookup(MusicUnit::Album, "some", Some("two"))
                .await
        ),
        Some(NO_SUCH_PAGE.to_owned())
    );
    assert_eq!(
        droppedneedle
            .lookup(MusicUnit::Artist, "  ", None)
            .await
            .ok(),
        Some(Candidates::default())
    );
    assert!(sent(&http).is_empty());
}

#[tokio::test]
async fn a_candidate_is_the_album_or_artist_its_reference_names_or_none() {
    let (droppedneedle, http, _kept) = answering(vec![
        (Method::Get, "/basic", json(OK_COMPUTER_HEADER)),
        (
            Method::Get,
            "/api/v3/artists/a74b1b7f",
            json(RADIOHEAD_HEADER),
        ),
        (
            Method::Get,
            "/api/v3/artists/",
            status(400, r#"{"error":{"code":"INVALID_INPUT"}}"#),
        ),
    ]);
    assert_eq!(
        droppedneedle
            .candidate(MusicUnit::Album, OK_COMPUTER)
            .await
            .ok()
            .flatten()
            .map(|one| (one.name, one.by, one.year, one.state)),
        Some((
            "OK Computer".to_owned(),
            Some("Radiohead".to_owned()),
            Some(1997),
            CandidateState::MayAsk
        ))
    );
    assert_eq!(
        droppedneedle
            .candidate(MusicUnit::Artist, RADIOHEAD)
            .await
            .ok()
            .flatten()
            .map(|one| (one.reference, one.name, one.by)),
        Some((RADIOHEAD.to_owned(), "Radiohead".to_owned(), None))
    );
    assert_eq!(
        droppedneedle
            .candidate(MusicUnit::Artist, "00000000-0000-0000-0000-000000000000")
            .await
            .ok(),
        Some(None)
    );
    assert_eq!(
        droppedneedle
            .candidate(MusicUnit::Album, "conformance")
            .await
            .ok(),
        Some(None)
    );
    assert_eq!(
        droppedneedle
            .candidate(MusicUnit::Artist, "conformance")
            .await
            .ok(),
        Some(None)
    );
    assert_eq!(
        sent(&http),
        [
            format!("Get /api/v3/albums/{OK_COMPUTER}/basic"),
            format!("Get /api/v3/artists/{RADIOHEAD}"),
            "Get /api/v3/artists/00000000-0000-0000-0000-000000000000".to_owned(),
        ]
    );
}

#[tokio::test]
async fn an_album_unknown_to_musicbrainz_is_no_candidate() {
    let (droppedneedle, _, _kept) = answering(vec![(Method::Get, "/basic", status(404, ""))]);
    assert_eq!(
        droppedneedle
            .candidate(MusicUnit::Album, OK_COMPUTER)
            .await
            .ok(),
        Some(None)
    );
}

#[tokio::test]
async fn an_ask_without_a_search_is_unsupported_and_one_naming_what_it_does_not_hold_refused() {
    let (droppedneedle, http, _kept) = answering(settled());
    let mut unsearched = ask(MusicUnit::Album, OK_COMPUTER);
    unsearched.search = false;
    assert_eq!(
        unsupported_for(droppedneedle.request(&unsearched).await),
        Some(SEARCHES_ALL.to_owned())
    );
    let mut quality = ask(MusicUnit::Album, OK_COMPUTER);
    quality.quality_profile = 2;
    assert_eq!(
        refusal(droppedneedle.request(&quality).await),
        Some(NO_SUCH_QUALITY.to_owned())
    );
    let mut metadata = ask(MusicUnit::Album, OK_COMPUTER);
    metadata.metadata_profile = 2;
    assert_eq!(
        refusal(droppedneedle.request(&metadata).await),
        Some(NO_SUCH_METADATA.to_owned())
    );
    let mut elsewhere = ask(MusicUnit::Album, OK_COMPUTER);
    elsewhere.root_folder = "/data/later".to_owned();
    assert_eq!(
        refusal(droppedneedle.request(&elsewhere).await),
        Some(NOT_ITS_ROOT.to_owned())
    );
    assert_eq!(
        refusal(
            droppedneedle
                .request(&ask(MusicUnit::Album, "conformance"))
                .await
        ),
        Some(NOT_IN_THE_CATALOGUE.to_owned())
    );
    assert!(!sent(&http).iter().any(|one| one.contains("/requests/")));
}

#[tokio::test]
async fn an_ask_of_a_curator_with_no_folder_it_manages_by_itself_is_refused() {
    let (droppedneedle, _, _kept) = answering(vec![(
        Method::Get,
        "/api/v3/settings/library",
        json(r#"{"library_roots":[{"id":"a","path":"/data/a","policy":"excluded"}]}"#),
    )]);
    assert_eq!(
        refusal(
            droppedneedle
                .request(&ask(MusicUnit::Album, OK_COMPUTER))
                .await
        ),
        Some(NO_ROOT.to_owned())
    );
}

#[tokio::test]
async fn an_album_is_asked_for_by_its_names_and_answered_as_it_then_stands() {
    let asked = OK_COMPUTER_HEADER.replace(r#""requested":false"#, r#""requested":true"#);
    let (droppedneedle, http, _kept) = answering(with(vec![
        (
            Method::Get,
            "/basic",
            vec![
                Answer::reply(200, OK_COMPUTER_HEADER.to_owned()),
                Answer::reply(200, asked),
            ],
        ),
        (
            Method::Post,
            "/api/v3/requests/albums",
            status(
                202,
                r#"{"success":true,"message":"Queued","musicbrainz_id":"x","status":"queued"}"#,
            ),
        ),
    ]));
    assert_eq!(
        droppedneedle
            .request(&ask(MusicUnit::Album, OK_COMPUTER))
            .await
            .ok()
            .map(|one| one.state),
        Some(CandidateState::Asked)
    );
    assert_eq!(
        posted(&http, Method::Post, "/api/v3/requests/albums"),
        Some(json!({
            "musicbrainz_id": OK_COMPUTER,
            "album": "OK Computer",
            "artist": "Radiohead",
            "artist_mbid": RADIOHEAD,
            "year": 1997,
        }))
    );
}

#[tokio::test]
async fn an_ask_it_does_not_record_is_refused_with_its_reason() {
    let (droppedneedle, _, _kept) = answering(with(vec![
        (Method::Get, "/basic", json(OK_COMPUTER_HEADER)),
        (
            Method::Post,
            "/api/v3/requests/albums",
            status(
                202,
                r#"{"success":false,"message":"Request could not be recorded"}"#,
            ),
        ),
    ]));
    assert_eq!(
        refusal(
            droppedneedle
                .request(&ask(MusicUnit::Album, OK_COMPUTER))
                .await
        ),
        Some(format!("{NOT_ASKED}: Request could not be recorded"))
    );
}

#[tokio::test]
async fn an_ask_of_what_its_catalogue_does_not_hold_or_no_longer_names_is_refused() {
    let (unknown, _, _kept) = answering(with(vec![(
        Method::Get,
        "/api/v3/artists/",
        status(404, ""),
    )]));
    assert_eq!(
        refusal(unknown.request(&ask(MusicUnit::Artist, RADIOHEAD)).await),
        Some(NOT_IN_THE_CATALOGUE.to_owned())
    );
    let (gone, _, _kept) = answering(with(vec![
        (
            Method::Get,
            "/basic",
            vec![
                Answer::reply(200, OK_COMPUTER_HEADER.to_owned()),
                Answer::reply(404, String::new()),
            ],
        ),
        (
            Method::Post,
            "/api/v3/requests/albums",
            status(202, r#"{"success":true}"#),
        ),
    ]));
    assert_eq!(
        refusal(gone.request(&ask(MusicUnit::Album, OK_COMPUTER)).await),
        Some(NOT_IN_THE_CATALOGUE.to_owned())
    );
    let (missing, _, _kept) = answering(with(vec![(Method::Get, "/basic", status(404, ""))]));
    assert_eq!(
        refusal(missing.request(&ask(MusicUnit::Album, OK_COMPUTER)).await),
        Some(NOT_IN_THE_CATALOGUE.to_owned())
    );
}

#[tokio::test]
async fn an_artist_is_followed_with_its_later_albums_fetched_and_every_album_out_asked_for() {
    let followed = RADIOHEAD_HEADER.replace(r#""followed":false"#, r#""followed":true"#);
    let (droppedneedle, http, _kept) = answering(with(vec![
        (
            Method::Get,
            "/releases?",
            vec![
                Answer::reply(
                    200,
                    r#"{"albums":[
                    {"id":"6e335887-60ba-38f0-95af-fae7774336bf","title":"In Rainbows","first_release_date":"2007-10-10","year":2007,"in_library":false,"requested":false},
                    {"id":"11111111-1111-1111-1111-111111111111","title":"Held","first_release_date":"1995","in_library":true,"requested":false},
                    {"id":"22222222-2222-2222-2222-222222222222","title":"Asked","first_release_date":"1993","in_library":false,"requested":true}],
                    "has_more":true,"next_offset":3}"#
                        .to_owned(),
                ),
                Answer::reply(
                    200,
                    r#"{"albums":[
                    {"id":"33333333-3333-3333-3333-333333333333","title":"Next Year","first_release_date":"2026-06-16","in_library":false,"requested":false},
                    {"id":"44444444-4444-4444-4444-444444444444","title":"Undated","in_library":false,"requested":false},
                    {"id":"bbce0087-d386-4246-a51d-dbcdfdbe8fb2","title":"A Moon Shaped Pool","first_release_date":"2016-05-08","year":2016,"in_library":false,"requested":false}],
                    "has_more":false,"next_offset":6}"#
                        .to_owned(),
                ),
            ],
        ),
        (
            Method::Get,
            "/api/v3/artists/a74b1b7f",
            vec![
                Answer::reply(200, RADIOHEAD_HEADER.to_owned()),
                Answer::reply(200, followed),
            ],
        ),
        (Method::Put, "/follow", json(r#"{"followed":true}"#)),
        (Method::Put, "/auto-download", json(r#"{"auto_download":true}"#)),
        (
            Method::Post,
            "/api/v3/requests/batches",
            status(202, r#"{"success":true,"message":"2 asked","requested":2,"skipped":0,"overflow":0,"status":"pending"}"#),
        ),
    ]));
    assert_eq!(
        droppedneedle
            .request(&ask(MusicUnit::Artist, RADIOHEAD))
            .await
            .ok()
            .map(|one| one.state),
        Some(CandidateState::Asked)
    );
    assert_eq!(
        posted(&http, Method::Put, "/follow"),
        Some(json!({ "followed": true, "artist_name": "Radiohead" }))
    );
    assert_eq!(
        posted(&http, Method::Put, "/auto-download"),
        Some(json!({ "enabled": true }))
    );
    assert_eq!(
        posted(&http, Method::Post, "/api/v3/requests/batches"),
        Some(json!({ "items": [
            {
                "musicbrainz_id": "6e335887-60ba-38f0-95af-fae7774336bf",
                "album_title": "In Rainbows",
                "artist_mbid": RADIOHEAD,
                "artist_name": "Radiohead",
                "year": 2007,
            },
            {
                "musicbrainz_id": "bbce0087-d386-4246-a51d-dbcdfdbe8fb2",
                "album_title": "A Moon Shaped Pool",
                "artist_mbid": RADIOHEAD,
                "artist_name": "Radiohead",
                "year": 2016,
            },
        ]}))
    );
    let releases: Vec<String> = sent(&http)
        .into_iter()
        .filter(|one| one.contains("/releases?"))
        .collect();
    assert_eq!(
        releases,
        [
            format!("Get /api/v3/artists/{RADIOHEAD}/releases?offset=0&limit=200"),
            format!("Get /api/v3/artists/{RADIOHEAD}/releases?offset=3&limit=200"),
        ]
    );
}

#[tokio::test]
async fn an_artist_with_nothing_out_to_ask_for_is_followed_and_no_batch_sent() {
    let (droppedneedle, http, _kept) = answering(with(vec![
        (
            Method::Get,
            "/releases?",
            json(r#"{"albums":[],"has_more":true,"next_offset":0}"#),
        ),
        (
            Method::Get,
            "/api/v3/artists/a74b1b7f",
            json(RADIOHEAD_HEADER),
        ),
        (Method::Put, "/follow", json("{}")),
        (Method::Put, "/auto-download", json("{}")),
    ]));
    assert!(droppedneedle
        .request(&ask(MusicUnit::Artist, RADIOHEAD))
        .await
        .is_ok());
    assert!(!sent(&http).iter().any(|one| one.contains("/batches")));
}

#[tokio::test]
async fn what_a_request_may_name_is_both_units_its_filing_folder_and_one_profile_of_each() {
    let (droppedneedle, _, _kept) = answering(settled());
    assert_eq!(
        droppedneedle.profiles().await.ok(),
        Some(AskedWith {
            units: vec![CuratedUnit::Album, CuratedUnit::Artist],
            root_folders: vec![ROOT.to_owned()],
            quality: vec![Profile {
                id: 1,
                name: "mp3_320 to lossless".to_owned(),
            }],
            metadata: vec![Profile {
                id: 1,
                name: "MusicBrainz".to_owned(),
            }],
        })
    );
    let (one_quality, _, _kept) = answering(vec![
        (
            Method::Get,
            "/api/v3/settings/library",
            json(r#"{"library_roots":[]}"#),
        ),
        (
            Method::Get,
            "/api/v3/settings/download-clients/policy",
            json(r#"{"quality_min":"lossless","quality_max":"lossless"}"#),
        ),
    ]);
    assert_eq!(
        one_quality
            .profiles()
            .await
            .ok()
            .map(|asked| (asked.root_folders, asked.quality)),
        Some((
            Vec::new(),
            vec![Profile {
                id: 1,
                name: "lossless".to_owned()
            }]
        ))
    );
}

#[tokio::test]
async fn an_album_held_is_removed_with_its_files_by_the_revisions_it_was_read_at() {
    let (droppedneedle, http, _kept) = answering(vec![
        (
            Method::Get,
            "/status",
            json(r#"{"album_id":"local-1","in_library":true,"track_count":12,"tracks":[]}"#),
        ),
        (
            Method::Get,
            "/api/v3/library/albums/local-1",
            json(r#"{"id":"local-1","row_revision":7,"listing_revision":3}"#),
        ),
        (
            Method::Delete,
            "/api/v3/library/albums/local-1",
            json(r#"{"id":"local-1","removed_track_ids":[]}"#),
        ),
    ]);
    let removed = droppedneedle.remove(MusicUnit::Album, OK_COMPUTER).await;
    assert!(removed.is_ok());
    assert_eq!(refusal(removed), None);
    assert_eq!(
        sent(&http),
        [
            format!("Get /api/v3/library/albums/{OK_COMPUTER}/status"),
            "Get /api/v3/library/albums/local-1".to_owned(),
            "Delete /api/v3/library/albums/local-1?expected_revision=7&expected_listing_revision=3&delete_files=true".to_owned(),
        ]
    );
}

#[tokio::test]
async fn an_album_asked_for_and_not_held_has_its_ask_taken_back_and_one_neither_is_refused() {
    let asked = OK_COMPUTER_HEADER.replace(r#""requested":false"#, r#""requested":true"#);
    let (droppedneedle, http, _kept) = answering(vec![
        (
            Method::Get,
            "/status",
            json(r#"{"album_id":null,"in_library":false}"#),
        ),
        (
            Method::Get,
            "/basic",
            vec![
                Answer::reply(200, asked),
                Answer::reply(200, OK_COMPUTER_HEADER.to_owned()),
            ],
        ),
        (Method::Delete, "/api/v3/requests/active/", json("{}")),
    ]);
    assert!(droppedneedle
        .remove(MusicUnit::Album, OK_COMPUTER)
        .await
        .is_ok());
    assert!(sent(&http).contains(&format!("Delete /api/v3/requests/active/{OK_COMPUTER}")));
    assert_eq!(
        refusal(droppedneedle.remove(MusicUnit::Album, OK_COMPUTER).await),
        Some(NOT_HELD.to_owned())
    );
    assert_eq!(
        refusal(droppedneedle.remove(MusicUnit::Artist, "conformance").await),
        Some(NOT_HELD.to_owned())
    );
}

#[tokio::test]
async fn an_artist_is_unfollowed_and_every_album_of_it_held_removed() {
    let held = RADIOHEAD_HEADER
        .replace(r#""followed":false"#, r#""followed":true"#)
        .replace(r#""in_library":false"#, r#""in_library":true"#);
    let (droppedneedle, http, _kept) = answering(vec![
        (
            Method::Get,
            "/owned-releases",
            json(
                r#"{"items":[{"id":"b1392450-e666-3926-a536-22c65f834433","secondary_types":[]},{"id":"not-one","secondary_types":[]}],"complete":true}"#,
            ),
        ),
        (Method::Get, "/api/v3/artists/a74b1b7f", json(&held)),
        (Method::Put, "/follow", json("{}")),
        (Method::Get, "/status", json(r#"{"album_id":"local-1"}"#)),
        (
            Method::Get,
            "/api/v3/library/albums/local-1",
            json(r#"{"row_revision":1,"listing_revision":1}"#),
        ),
        (Method::Delete, "/api/v3/library/albums/local-1", json("{}")),
    ]);
    assert!(droppedneedle
        .remove(MusicUnit::Artist, RADIOHEAD)
        .await
        .is_ok());
    assert_eq!(
        posted(&http, Method::Put, "/follow"),
        Some(json!({ "followed": false }))
    );
    assert_eq!(
        sent(&http)
            .iter()
            .filter(|one| one.starts_with("Delete "))
            .count(),
        1
    );
}

#[tokio::test]
async fn an_artist_held_but_not_followed_is_not_unfollowed_and_one_neither_is_refused() {
    let held = RADIOHEAD_HEADER.replace(r#""in_library":false"#, r#""in_library":true"#);
    let (droppedneedle, http, _kept) = answering(vec![
        (Method::Get, "/owned-releases", json(r#"{"items":[]}"#)),
        (
            Method::Get,
            "/api/v3/artists/a74b1b7f",
            vec![
                Answer::reply(200, held),
                Answer::reply(200, RADIOHEAD_HEADER.to_owned()),
                Answer::reply(404, String::new()),
            ],
        ),
    ]);
    assert!(droppedneedle
        .remove(MusicUnit::Artist, RADIOHEAD)
        .await
        .is_ok());
    assert!(!sent(&http).iter().any(|one| one.contains("/follow")));
    assert_eq!(
        refusal(droppedneedle.remove(MusicUnit::Artist, RADIOHEAD).await),
        Some(NOT_HELD.to_owned())
    );
    assert_eq!(
        refusal(droppedneedle.remove(MusicUnit::Artist, RADIOHEAD).await),
        Some(NOT_HELD.to_owned())
    );
}

#[tokio::test]
async fn an_album_it_does_not_hold_has_no_file() {
    let (droppedneedle, _http, _kept) = answering(vec![(
        Method::Get,
        "/status",
        json(r#"{"album_id":null,"in_library":false,"track_count":0}"#),
    )]);
    assert_eq!(
        droppedneedle
            .files(MusicUnit::Album, OK_COMPUTER)
            .await
            .ok(),
        Some(Vec::new())
    );
}

#[tokio::test]
async fn an_artist_with_no_album_a_removal_names_has_no_file_and_one_listed_in_part_is_not_known() {
    let followed = RADIOHEAD_HEADER.replace(r#""followed":false"#, r#""followed":true"#);
    for (owned, none) in [
        (r#"{"items":[],"complete":true}"#, true),
        (r#"{"items":[{"id":"not-one"}],"complete":true}"#, true),
        (r#"{"items":[],"complete":false}"#, false),
    ] {
        let (droppedneedle, http, _kept) = answering(vec![
            (Method::Get, "/owned-releases", json(owned)),
            (Method::Get, "/api/v3/artists/a74b1b7f", json(&followed)),
        ]);
        let files = droppedneedle.files(MusicUnit::Artist, RADIOHEAD).await;
        assert_eq!(files.is_ok(), none, "{owned}");
        assert_eq!(
            refusal(files),
            (!none).then(|| NOT_SAID.to_owned()),
            "{owned}"
        );
        assert!(sent(&http).iter().all(|one| one.starts_with("Get ")));
    }
}

fn holding(bin: Vec<Answer>) -> Vec<(Method, &'static str, Vec<Answer>)> {
    let followed = RADIOHEAD_HEADER.replace(r#""followed":false"#, r#""followed":true"#);
    let owned = format!(r#"{{"items":[{{"id":"{OK_COMPUTER}"}}],"complete":true}}"#);
    vec![
        (
            Method::Get,
            "/status",
            json(r#"{"album_id":"local-1","in_library":true,"track_count":2}"#),
        ),
        (Method::Get, "/owned-releases", json(&owned)),
        (Method::Get, "/api/v3/artists/a74b1b7f", json(&followed)),
        (Method::Get, "/api/v3/library/recycle-bin", bin),
    ]
}

#[tokio::test]
async fn which_files_a_removal_takes_is_not_known_and_what_becomes_of_them_is_said() {
    for (unit, reference) in [
        (MusicUnit::Album, OK_COMPUTER),
        (MusicUnit::Artist, RADIOHEAD),
    ] {
        for (days, kept) in [(1, "1 day"), (30, "30 days")] {
            let bin = json(&format!(
                r#"{{"items":[],"retention_days":{days},"bins_known":true}}"#
            ));
            let (droppedneedle, http, _kept) = answering(holding(bin));
            assert_eq!(
                refusal(droppedneedle.files(unit, reference).await),
                Some(format!(
                    "{TAKES} and deletes them for good after {kept}, or sooner where somebody \
                     empties it"
                )),
                "{unit:?}"
            );
            assert!(sent(&http).iter().all(|one| one.starts_with("Get ")));
        }
    }
}

#[tokio::test]
async fn how_long_the_bin_keeps_what_a_removal_takes_is_said_to_be_unknown_where_it_is() {
    for bin in [
        json(r#"{"items":[],"bins_known":false}"#),
        json(r#"{"items":[],"retention_days":null,"bins_known":true}"#),
        status(503, ""),
    ] {
        let (droppedneedle, _http, _kept) = answering(holding(bin));
        assert_eq!(
            refusal(droppedneedle.files(MusicUnit::Album, OK_COMPUTER).await),
            Some(format!("{TAKES}{KEPT_UNKNOWN}"))
        );
    }
}

#[tokio::test]
async fn an_artist_neither_followed_nor_held_and_a_reference_that_is_no_id_have_no_file() {
    let (droppedneedle, http, _kept) = answering(vec![(
        Method::Get,
        "/api/v3/artists/a74b1b7f",
        vec![
            Answer::reply(200, RADIOHEAD_HEADER.to_owned()),
            Answer::reply(404, String::new()),
        ],
    )]);
    for (unit, reference) in [
        (MusicUnit::Artist, RADIOHEAD),
        (MusicUnit::Artist, RADIOHEAD),
        (MusicUnit::Artist, "conformance"),
        (MusicUnit::Album, "conformance"),
    ] {
        assert_eq!(
            droppedneedle.files(unit, reference).await.ok(),
            Some(Vec::new()),
            "{unit:?} {reference}"
        );
    }
    assert_eq!(sent(&http).len(), 2);
}
