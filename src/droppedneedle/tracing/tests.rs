use lemonfiber_fixtures::http::{Answer, Fake};
use lemonfiber_ports::http::Method;
use lemonfiber_ports::media::TitleKind;
use lemonfiber_ports::service::stage::{Outcome, Stage};
use lemonfiber_ports::service::{
    CuratorId, DownloadState, Downloading, Fulfilling as _, Pipeline as _, QueueItem, StuckItem,
};
use lemonfiber_ports::Instant;

use super::super::testing::{answering, droppedneedle_in, json, kept, refusal, sent, OK_COMPUTER};
use super::NOT_AN_ALBUM;

const THE_SLIP: &str = "3a8a8a3c-1d5f-4b1e-9b52-6c8f7e2d1a90";

const KID_A: &str = "b8048f24-c026-3398-b23a-b5e50716cbc7";

const MUSIC: TitleKind = TitleKind::Music;

/// A task for `album`, named `id`, in `status`, begun a second after 2026-06-15 began.
fn task(id: &str, album: &str, status: &str, more: &str) -> String {
    format!(
        r#"{{"id":"{id}","release_group_mbid":"{album}","album_title":"OK Computer","status":"{status}","created_at":1781481601.5,"updated_at":1781481700{more}}}"#
    )
}

fn tasks(each: &[String]) -> Vec<Answer> {
    json(&format!(
        r#"{{"items":[{}],"page":1,"page_size":100}}"#,
        each.join(",")
    ))
}

const fn at(seconds: u64) -> Instant {
    Instant::from_seconds(seconds)
}

type Read = (String, String, Option<u16>, bool, Option<bool>);

#[tokio::test]
async fn every_album_asked_of_it_is_held_once_by_its_release_group_live_asks_first() {
    let (droppedneedle, http, _kept) = answering(vec![
        (
            Method::Get,
            "/api/v3/requests/active",
            json(&format!(
                r#"{{"count":2,"items":[
                {{"musicbrainz_id":"{OK_COMPUTER}","album_title":"OK Computer","year":1997,"request_kind":"album","status":"downloading","in_library":false}},
                {{"musicbrainz_id":"{KID_A}","album_title":"Idioteque","request_kind":"track","status":"queued"}}]}}"#
            )),
        ),
        (
            Method::Get,
            "page=1&",
            json(&format!(
                r#"{{"total":3,"page":1,"page_size":100,"total_pages":2,"items":[
                {{"musicbrainz_id":"{OK_COMPUTER}","album_title":"OK Computer","request_kind":"album","status":"imported"}},
                {{"musicbrainz_id":"{THE_SLIP}","album_title":"The Slip","year":2008,"request_kind":"album","status":"imported","in_library":true}}]}}"#
            )),
        ),
        (
            Method::Get,
            "page=2&",
            json(&format!(
                r#"{{"total":3,"page":2,"page_size":100,"total_pages":2,"items":[
                {{"musicbrainz_id":"{KID_A}","album_title":"Kid A","year":-1,"request_kind":"album","status":"cancelled"}}]}}"#
            )),
        ),
    ]);

    let held = droppedneedle.library(MUSIC).await.unwrap_or_default();

    let read: Vec<Read> = held
        .into_iter()
        .map(|item| {
            (
                item.id.to_string(),
                item.title,
                item.year,
                item.monitored,
                item.has_file,
            )
        })
        .collect();
    assert_eq!(
        read,
        [
            (
                OK_COMPUTER.to_owned(),
                "OK Computer".to_owned(),
                Some(1997),
                true,
                Some(false)
            ),
            (
                THE_SLIP.to_owned(),
                "The Slip".to_owned(),
                Some(2008),
                true,
                Some(true)
            ),
            (KID_A.to_owned(), "Kid A".to_owned(), None, false, None),
        ]
    );
    assert_eq!(
        sent(&http),
        [
            "Get /api/v3/requests/active",
            "Get /api/v3/requests/history?page=1&page_size=100&kind=album",
            "Get /api/v3/requests/history?page=2&page_size=100&kind=album",
        ]
    );
}

#[tokio::test]
async fn an_album_is_found_by_any_part_of_its_title_whatever_its_case() {
    let (droppedneedle, _http, _kept) = answering(vec![
        (
            Method::Get,
            "/api/v3/requests/active",
            json(r#"{"count":0,"items":[]}"#),
        ),
        (
            Method::Get,
            "/api/v3/requests/history",
            json(&format!(
                r#"{{"total":2,"page":1,"page_size":100,"total_pages":1,"items":[
                {{"musicbrainz_id":"{OK_COMPUTER}","album_title":"OK Computer","request_kind":"album","status":"imported"}},
                {{"musicbrainz_id":"{THE_SLIP}","album_title":"The Slip","request_kind":"album","status":"imported"}}]}}"#
            )),
        ),
    ]);

    let found = droppedneedle
        .find_items(MUSIC, "the SLIP")
        .await
        .unwrap_or_default();

    assert_eq!(
        found.into_iter().map(|item| item.id).collect::<Vec<_>>(),
        [CuratorId::from(THE_SLIP)]
    );
}

#[tokio::test]
async fn an_albums_tasks_tell_when_it_was_grabbed_and_how_each_download_ended() {
    let routes = || {
        vec![(
            Method::Get,
            "/api/v3/downloads/tasks?page_size=100&release_group_mbid=",
            tasks(&[
                task("t1", OK_COMPUTER, "processing", ""),
                task(
                    "t2",
                    OK_COMPUTER,
                    "completed",
                    r#","completed_at":1781481800"#,
                ),
                task("t3", OK_COMPUTER, "completed", r#","completed_at":null"#),
                task("t4", OK_COMPUTER, "failed", ""),
                format!(
                    r#"{{"id":"t5","release_group_mbid":"{OK_COMPUTER}","status":"cancelled","created_at":0}}"#
                ),
            ]),
        )]
    };
    let (droppedneedle, http, _kept) = answering(routes());
    let album = CuratorId::from(OK_COMPUTER);

    let history = droppedneedle
        .item_history(MUSIC, &album)
        .await
        .unwrap_or_default();

    let begun = Some(at(1_781_481_601));
    let told: Vec<(Outcome, Option<Instant>)> = history
        .into_iter()
        .map(|event| (event.outcome, event.at))
        .collect();
    assert_eq!(
        told,
        [
            (Outcome::Grabbed, begun),
            (Outcome::Grabbed, begun),
            (Outcome::Imported, Some(at(1_781_481_800))),
            (Outcome::Grabbed, begun),
            (Outcome::Imported, Some(at(1_781_481_700))),
            (Outcome::Grabbed, begun),
            (Outcome::DownloadFailed, Some(at(1_781_481_700))),
            (Outcome::Grabbed, None),
        ]
    );
    assert_eq!(
        sent(&http),
        [format!(
            "Get /api/v3/downloads/tasks?page_size=100&release_group_mbid={OK_COMPUTER}"
        )]
    );
}

#[tokio::test]
async fn an_albums_queue_is_its_tasks_still_under_way_or_stopped_short() {
    let (droppedneedle, _http, _kept) = answering(vec![(
        Method::Get,
        "/api/v3/downloads/tasks?",
        tasks(&[
            task("t1", OK_COMPUTER, "queued", ""),
            task("t2", OK_COMPUTER, "downloading", ""),
            task("t3", OK_COMPUTER, "processing", ""),
            task("t4", OK_COMPUTER, "partial", ""),
            task("t5", OK_COMPUTER, "completed", ""),
        ]),
    )]);

    let queue = droppedneedle
        .item_queue(MUSIC, &CuratorId::from(OK_COMPUTER))
        .await
        .unwrap_or_default();

    let item = |stage, stuck| QueueItem {
        part: None,
        stage,
        stuck,
    };
    assert_eq!(
        queue,
        [
            item(Stage::Grabbed, false),
            item(Stage::Downloading, false),
            item(Stage::Importing, false),
            item(Stage::Downloading, true),
        ]
    );
}

#[tokio::test]
async fn an_album_has_no_parts_and_nothing_is_asked_for_them() {
    let http = Fake::silent();
    let kept = kept();
    let droppedneedle = droppedneedle_in(&http, &kept);

    let parts = droppedneedle
        .item_parts(MUSIC, &CuratorId::from(OK_COMPUTER), Some(1))
        .await;

    assert_eq!(parts.ok(), Some(Vec::new()));
    assert!(http.requests().is_empty());
}

#[tokio::test]
async fn an_id_that_names_no_album_is_refused_before_anything_is_asked() {
    let http = Fake::silent();
    let kept = kept();
    let droppedneedle = droppedneedle_in(&http, &kept);
    let elsewhere = CuratorId::from("../admin");

    for refused in [
        refusal(droppedneedle.item_history(MUSIC, &elsewhere).await),
        refusal(droppedneedle.item_queue(MUSIC, &elsewhere).await),
        refusal(droppedneedle.search(MUSIC, &elsewhere).await),
    ] {
        assert!(
            refused.is_some_and(|detail| detail.contains(NOT_AN_ALBUM)),
            "{:?}",
            http.requests()
        );
    }
    assert!(http.requests().is_empty());
}

#[tokio::test]
async fn an_album_whose_download_stopped_short_is_stuck_once_by_its_title() {
    let (droppedneedle, http, _kept) = answering(vec![
        (
            Method::Get,
            "status=failed",
            tasks(&[task("t1", OK_COMPUTER, "failed", "")]),
        ),
        (
            Method::Get,
            "status=partial",
            tasks(&[
                task("t2", OK_COMPUTER, "partial", ""),
                task("t3", KID_A, "partial", "").replace("OK Computer", "Kid A"),
            ]),
        ),
    ]);

    let stuck = droppedneedle.stuck_items(MUSIC).await.unwrap_or_default();

    let item = |title: &str, task: &str, album: &str| StuckItem {
        title: title.to_owned(),
        stage: Stage::Downloading,
        queued: Some(CuratorId::from(task)),
        title_id: Some(CuratorId::from(album)),
        release: None,
    };
    assert_eq!(
        stuck,
        [
            item("OK Computer", "t1", OK_COMPUTER),
            item("Kid A", "t3", KID_A)
        ]
    );
    assert_eq!(
        sent(&http),
        [
            "Get /api/v3/downloads/tasks?page_size=100&status=failed",
            "Get /api/v3/downloads/tasks?page_size=100&status=partial",
        ]
    );
}

#[tokio::test]
async fn every_download_under_way_or_stopped_short_is_downloading_with_what_is_left() {
    let (droppedneedle, _http, _kept) = answering(vec![
        (
            Method::Get,
            "status=queued",
            tasks(&[task(
                "t1",
                OK_COMPUTER,
                "queued",
                r#","total_size_bytes":null"#,
            )]),
        ),
        (
            Method::Get,
            "status=downloading",
            tasks(&[task(
                "t2",
                OK_COMPUTER,
                "downloading",
                r#","total_size_bytes":100,"downloaded_bytes":40"#,
            )]),
        ),
        (
            Method::Get,
            "status=processing",
            tasks(&[task(
                "t3",
                OK_COMPUTER,
                "processing",
                r#","total_size_bytes":100,"downloaded_bytes":120"#,
            )]),
        ),
        (
            Method::Get,
            "status=failed",
            tasks(&[task(
                "t4",
                OK_COMPUTER,
                "failed",
                r#","total_size_bytes":-1,"downloaded_bytes":-1"#,
            )]),
        ),
        (Method::Get, "status=partial", tasks(&[])),
    ]);

    let downloading = droppedneedle.downloading(MUSIC).await.unwrap_or_default();

    let one = |task: &str, bytes: u64, left: u64, state: DownloadState| Downloading {
        title_id: CuratorId::from(OK_COMPUTER),
        release: "OK Computer".to_owned(),
        bytes,
        left,
        expected: None,
        state,
        download_id: None,
        queued: Some(CuratorId::from(task)),
        episode: None,
    };
    assert_eq!(
        downloading,
        [
            one("t1", 0, 0, DownloadState::Queued),
            one("t2", 100, 60, DownloadState::Downloading),
            one("t3", 100, 0, DownloadState::Downloading),
            one("t4", 0, 0, DownloadState::Failed),
        ]
    );
}

#[tokio::test]
async fn an_album_is_searched_for_again_by_asking_for_it_again() {
    let (droppedneedle, http, _kept) = answering(vec![(
        Method::Post,
        "/api/v3/requests/retry/",
        json(r#"{"success":true,"message":"queued"}"#),
    )]);

    let searched = droppedneedle
        .search(MUSIC, &CuratorId::from(OK_COMPUTER))
        .await;

    assert!(searched.is_ok(), "{searched:?}");
    assert_eq!(
        sent(&http),
        [format!(
            "Post /api/v3/requests/retry/{OK_COMPUTER}?kind=album"
        )]
    );
}
