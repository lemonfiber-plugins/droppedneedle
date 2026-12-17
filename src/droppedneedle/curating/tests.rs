use lemonfiber_fixtures::http::Fake;
use lemonfiber_ports::http::Method;
use lemonfiber_ports::media::{Format, Kind, TitleKind};
use lemonfiber_ports::service::{
    AddPlan, Carried, Carrying as _, Catalogue as _, CatalogueEntry, Category, Credential,
    CuratedTitle, CustomFormats as _, DownloadClient, Fulfilling as _, Identity, Importing as _,
    Maintenance as _, MusicQuality as _, Pipeline as _, Protocol, QualityProfile,
    QualityReleases as _, Queues as _, Record, Recounting as _, RegisteredFolder, RootFolder,
    TitleRequest,
};
use lemonfiber_ports::Client as _;
use serde_json::json;

use super::super::testing::{
    answering, droppedneedle_in, json, kept, posted, refusal, sent, status, unsupported_for,
};
use super::{
    MUSIC_ALONE, NOT_RECOUNTED, NO_CLIENTS, NO_FORMATS, NO_FORMAT_CHOICE, NO_HARDLINKS, NO_NUMBERS,
    NO_QUEUE, NO_RECORDS, NO_RELEASES, NO_UPGRADES, PROWLARR_UNCOUNTED,
};

const SETTINGS: &str = r#"{"library_roots":[{"id":"held","path":"/data/held","label":"Held","policy":"excluded","rules":[]}],
    "acoustid_api_key":"********","enabled":true,"policy_revision":"r1","warnings":[]}"#;

#[tokio::test]
async fn it_is_droppedneedle_at_the_release_its_support_bundle_names() {
    let (droppedneedle, http, _kept) = answering(vec![(
        Method::Get,
        "/api/v3/admin/support-bundle",
        json(r#"{"version":"3.4.0","health":{}}"#),
    )]);
    assert_eq!(
        droppedneedle.identity().await.ok(),
        Some(Identity {
            name: "DroppedNeedle".to_owned(),
            version: "3.4.0".to_owned(),
        })
    );
    assert_eq!(sent(&http), ["Get /api/v3/admin/support-bundle"]);
}

#[tokio::test]
async fn it_wants_something_while_any_ask_is_live() {
    let (droppedneedle, _, _kept) = answering(vec![(
        Method::Get,
        "/api/v3/requests/active/count",
        vec![
            lemonfiber_fixtures::http::Answer::reply(200, r#"{"count":2}"#),
            lemonfiber_fixtures::http::Answer::reply(200, r#"{"count":0}"#),
        ],
    )]);
    assert_eq!(droppedneedle.wanting().await.ok(), Some(true));
    assert_eq!(droppedneedle.wanting().await.ok(), Some(false));
}

#[tokio::test]
async fn its_albums_are_its_music_titles_page_after_page_and_no_other_kind_is() {
    let (droppedneedle, http, _kept) = answering(vec![(
        Method::Get,
        "/api/v3/library/albums?",
        vec![
            lemonfiber_fixtures::http::Answer::reply(
                200,
                r#"{"items":[{"id":"1","title":"OK Computer","artist_name":"Radiohead","year":1997,"track_count":12}],"total":2,"next":"cursor-2"}"#,
            ),
            lemonfiber_fixtures::http::Answer::reply(
                200,
                r#"{"items":[{"id":"2","title":"Undated","track_count":3,"year":-4}],"total":2,"next":null}"#,
            ),
        ],
    )]);
    assert_eq!(
        droppedneedle.titles(TitleKind::Music).await.ok(),
        Some(vec![
            CuratedTitle {
                reference: 0,
                id: None,
                title: "OK Computer".to_owned(),
                year: Some(1997),
                monitored: false,
                files: 12,
                seasons: Vec::new(),
            },
            CuratedTitle {
                reference: 0,
                id: None,
                title: "Undated".to_owned(),
                year: None,
                monitored: false,
                files: 3,
                seasons: Vec::new(),
            },
        ])
    );
    assert_eq!(
        sent(&http),
        [
            "Get /api/v3/library/albums?limit=200",
            "Get /api/v3/library/albums?limit=200&after=cursor-2",
        ]
    );
    assert_eq!(
        unsupported_for(droppedneedle.titles(TitleKind::Books).await).as_deref(),
        Some(MUSIC_ALONE)
    );
}

#[tokio::test]
async fn a_cursor_that_does_not_move_ends_the_library() {
    let (droppedneedle, http, _kept) = answering(vec![(
        Method::Get,
        "/api/v3/library/albums?",
        json(r#"{"items":[],"next":"same"}"#),
    )]);
    assert_eq!(
        droppedneedle.titles(TitleKind::Music).await.ok(),
        Some(Vec::new())
    );
    assert_eq!(sent(&http).len(), 2);
}

#[tokio::test]
async fn it_counts_its_own_indexers_switched_on_and_none_it_searches_through_prowlarr() {
    let (droppedneedle, _, _kept) = answering(vec![
        (
            Method::Get,
            "/api/v3/settings/indexers/search-backend",
            vec![
                lemonfiber_fixtures::http::Answer::reply(200, r#"{"backend":"indexers"}"#),
                lemonfiber_fixtures::http::Answer::reply(200, r#"{"backend":"prowlarr"}"#),
            ],
        ),
        (
            Method::Get,
            "/api/v3/settings/indexers",
            json(
                r#"[{"id":"a","enabled":true},{"id":"b","enabled":false},{"id":"c","enabled":true}]"#,
            ),
        ),
    ]);
    let counted = droppedneedle.indexer_count().await;
    assert_eq!(counted.as_ref().ok(), Some(&2));
    assert_eq!(unsupported_for(counted), None);
    assert_eq!(
        unsupported_for(droppedneedle.indexer_count().await).as_deref(),
        Some(PROWLARR_UNCOUNTED)
    );
}

#[tokio::test]
async fn its_one_quality_profile_is_named_for_its_download_policy() {
    let (droppedneedle, _, _kept) = answering(vec![(
        Method::Get,
        "/api/v3/settings/download-clients/policy",
        json(r#"{"quality_min":"flac","quality_max":"hi_res"}"#),
    )]);
    assert_eq!(
        droppedneedle.quality_profiles().await.ok(),
        Some(vec![QualityProfile {
            id: 1,
            name: "flac to hi_res".to_owned(),
        }])
    );
}

#[tokio::test]
async fn its_library_folders_are_its_root_folders() {
    let (droppedneedle, _, _kept) = answering(vec![(
        Method::Get,
        "/api/v3/settings/library",
        json(SETTINGS),
    )]);
    assert_eq!(
        droppedneedle.root_folders().await.ok(),
        Some(vec![RegisteredFolder {
            id: "held".to_owned(),
            path: "/data/held".to_owned(),
        }])
    );
}

#[tokio::test]
async fn a_music_folder_is_added_as_one_it_manages_by_itself_keeping_every_other_setting() {
    let (droppedneedle, http, _kept) = answering(vec![
        (Method::Get, "/api/v3/settings/library", json(SETTINGS)),
        (Method::Put, "/api/v3/settings/library", json(SETTINGS)),
    ]);
    assert!(droppedneedle
        .register_root_folder(&RootFolder {
            path: "/data/media/music".to_owned(),
            media_type: "music".to_owned(),
        })
        .await
        .is_ok());
    assert_eq!(
        posted(&http, Method::Put, "/api/v3/settings/library"),
        Some(json!({
            "settings": {
                "library_roots": [
                    {"id": "held", "path": "/data/held", "label": "Held", "policy": "excluded", "rules": []},
                    {"id": "/data/media/music", "path": "/data/media/music", "label": "/data/media/music", "policy": "automatic"},
                ],
                "acoustid_api_key": "********",
                "enabled": true,
                "warnings": [],
            },
            "expected_policy_revision": "r1",
        }))
    );
}

#[tokio::test]
async fn a_folder_it_holds_already_is_left_and_one_of_another_kind_is_unsupported() {
    let (droppedneedle, http, _kept) = answering(vec![(
        Method::Get,
        "/api/v3/settings/library",
        json(SETTINGS),
    )]);
    assert!(droppedneedle
        .register_root_folder(&RootFolder {
            path: "/data/held".to_owned(),
            media_type: "music".to_owned(),
        })
        .await
        .is_ok());
    assert_eq!(
        unsupported_for(
            droppedneedle
                .register_root_folder(&RootFolder {
                    path: "/data/media/books".to_owned(),
                    media_type: "books".to_owned(),
                })
                .await
        )
        .as_deref(),
        Some(MUSIC_ALONE)
    );
    assert_eq!(sent(&http), ["Get /api/v3/settings/library"]);
}

#[tokio::test]
async fn library_settings_in_another_shape_or_a_save_it_refuses_are_refused() {
    let music = RootFolder {
        path: "/data/media/music".to_owned(),
        media_type: "music".to_owned(),
    };
    for unread in [r#"{"library_roots":"none"}"#, r#"{"enabled":true}"#] {
        let (droppedneedle, _, _kept) = answering(vec![(
            Method::Get,
            "/api/v3/settings/library",
            json(unread),
        )]);
        assert_eq!(
            refusal(droppedneedle.register_root_folder(&music).await).as_deref(),
            Some("DroppedNeedle's library folders could not be read")
        );
    }
    let (droppedneedle, _, _kept) = answering(vec![
        (Method::Get, "/api/v3/settings/library", json(SETTINGS)),
        (
            Method::Put,
            "/api/v3/settings/library",
            status(409, r#"{"error":{"code":"CONFLICT"}}"#),
        ),
    ]);
    assert!(refusal(droppedneedle.register_root_folder(&music).await).is_some());
}

fn client() -> DownloadClient {
    DownloadClient {
        name: "SABnzbd".to_owned(),
        host: "sabnzbd".to_owned(),
        port: 8080,
        protocol: Protocol("sabnzbd".to_owned()),
        credential: Credential::ApiKey("the-client-key".to_owned()),
        category: Category {
            field: "category".to_owned(),
            value: "music".to_owned(),
        },
    }
}

fn plan() -> AddPlan {
    AddPlan {
        root_folder: "/data/media/music".to_owned(),
        quality_profile: 1,
    }
}

fn entry() -> CatalogueEntry {
    CatalogueEntry {
        title: "OK Computer".to_owned(),
        year: None,
        reference: 1,
        held_as: None,
    }
}

fn asked_for() -> TitleRequest {
    TitleRequest {
        reference: 1,
        root_folder: "/data/media/music".to_owned(),
        quality_profile: 1,
        seasons: Vec::new(),
        anime: false,
        later_seasons: false,
        search: true,
    }
}

fn carried() -> Carried {
    Carried {
        name: "Radiohead".to_owned(),
        profile: None,
        folder: None,
        rest: String::new(),
    }
}

fn nothing_asked(said: Vec<(Option<String>, &str)>, http: &Fake) {
    for (detail, expected) in said {
        assert_eq!(detail.as_deref(), Some(expected));
    }
    assert!(http.requests().is_empty());
}

#[tokio::test]
async fn its_catalogue_of_series_and_films_and_its_upgrades_and_formats_are_unsupported() {
    let http = Fake::silent();
    let kept = kept();
    let droppedneedle = droppedneedle_in(&http, &kept);
    let music = TitleKind::Music;
    nothing_asked(
        vec![
            (
                unsupported_for(droppedneedle.lookup(Kind::Tv, "OK Computer").await),
                MUSIC_ALONE,
            ),
            (
                unsupported_for(droppedneedle.add_plan(Kind::Tv).await),
                MUSIC_ALONE,
            ),
            (
                unsupported_for(droppedneedle.add(Kind::Tv, &entry(), &plan()).await),
                MUSIC_ALONE,
            ),
            (
                unsupported_for(droppedneedle.search_upgrades(music).await),
                NO_UPGRADES,
            ),
            (
                unsupported_for(droppedneedle.cutoff_unmet(music).await),
                NO_UPGRADES,
            ),
            (
                unsupported_for(droppedneedle.custom_formats().await),
                NO_FORMATS,
            ),
            (
                unsupported_for(droppedneedle.remove_custom_format(1).await),
                NO_FORMATS,
            ),
            (
                unsupported_for(droppedneedle.matched("OK Computer").await),
                NO_FORMATS,
            ),
        ],
        &http,
    );
}

#[tokio::test]
async fn hard_links_records_its_queue_releases_and_its_format_choice_are_unsupported() {
    let http = Fake::silent();
    let kept = kept();
    let droppedneedle = droppedneedle_in(&http, &kept);
    let music = TitleKind::Music;
    nothing_asked(
        vec![
            (
                unsupported_for(droppedneedle.hardlinks().await),
                NO_HARDLINKS,
            ),
            (
                unsupported_for(droppedneedle.set_hardlinks(true).await),
                NO_HARDLINKS,
            ),
            (
                unsupported_for(droppedneedle.records(Record::Author).await),
                NO_RECORDS,
            ),
            (
                unsupported_for(droppedneedle.carry(Record::Author, &carried()).await),
                NO_RECORDS,
            ),
            (unsupported_for(droppedneedle.queue().await), NO_QUEUE),
            (
                unsupported_for(droppedneedle.probe_releases(music).await),
                NO_RELEASES,
            ),
            (
                unsupported_for(droppedneedle.apply_music_format(Format::Lossless).await),
                NO_FORMAT_CHOICE,
            ),
        ],
        &http,
    );
}

#[tokio::test]
async fn every_operation_on_a_numbered_title_and_its_events_are_unsupported() {
    let http = Fake::silent();
    let kept = kept();
    let droppedneedle = droppedneedle_in(&http, &kept);
    let music = TitleKind::Music;
    nothing_asked(
        vec![
            (
                unsupported_for(droppedneedle.library(music).await),
                NO_NUMBERS,
            ),
            (
                unsupported_for(droppedneedle.find_items(music, "OK Computer").await),
                NO_NUMBERS,
            ),
            (
                unsupported_for(droppedneedle.item_history(music, 1).await),
                NO_NUMBERS,
            ),
            (
                unsupported_for(droppedneedle.item_queue(music, 1).await),
                NO_NUMBERS,
            ),
            (
                unsupported_for(droppedneedle.item_parts(music, 1, None).await),
                NO_NUMBERS,
            ),
            (
                unsupported_for(droppedneedle.stuck_items(music).await),
                NO_NUMBERS,
            ),
            (
                unsupported_for(droppedneedle.catalogued(Kind::Tv, 1).await),
                MUSIC_ALONE,
            ),
            (
                unsupported_for(droppedneedle.held_title(Kind::Tv, 1).await),
                MUSIC_ALONE,
            ),
            (
                unsupported_for(droppedneedle.request(Kind::Tv, &asked_for()).await),
                MUSIC_ALONE,
            ),
            (
                unsupported_for(droppedneedle.search(music, 1).await),
                NO_NUMBERS,
            ),
            (
                unsupported_for(droppedneedle.remove(Kind::Tv, 1).await),
                MUSIC_ALONE,
            ),
            (
                unsupported_for(droppedneedle.downloading(music).await),
                NO_NUMBERS,
            ),
            (
                unsupported_for(droppedneedle.unqueue(music, 1, true).await),
                NO_NUMBERS,
            ),
            (
                unsupported_for(droppedneedle.grab(music, 1, "OK Computer").await),
                NO_NUMBERS,
            ),
            (
                unsupported_for(droppedneedle.events(None, None, None, None).await),
                NOT_RECOUNTED,
            ),
        ],
        &http,
    );
}
#[tokio::test]
async fn its_download_clients_are_set_in_its_own_settings() {
    let http = Fake::silent();
    let kept = kept();
    let droppedneedle = droppedneedle_in(&http, &kept);
    nothing_asked(
        vec![
            (
                unsupported_for(droppedneedle.register_download_client(&client()).await),
                NO_CLIENTS,
            ),
            (
                unsupported_for(droppedneedle.update_download_client("1", &client()).await),
                NO_CLIENTS,
            ),
            (
                unsupported_for(droppedneedle.set_client_field("1", "host", None).await),
                NO_CLIENTS,
            ),
            (
                unsupported_for(droppedneedle.forget_download_client("1").await),
                NO_CLIENTS,
            ),
            (
                unsupported_for(droppedneedle.test_download_clients().await),
                NO_CLIENTS,
            ),
            (
                unsupported_for(droppedneedle.download_clients().await),
                NO_CLIENTS,
            ),
        ],
        &http,
    );
}
