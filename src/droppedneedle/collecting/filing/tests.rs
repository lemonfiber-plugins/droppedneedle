use lemonfiber_fixtures::http::Answer;
use lemonfiber_ports::http::Method;
use lemonfiber_ports::service::{MusicCurating, MusicUnit};
use serde_json::json;

use super::super::NOT_SAID;
use super::{LOOKS, TOO_SLOW};
use crate::droppedneedle::testing::{
    answering, json as answers, posted, refusal, sent, status, OK_COMPUTER, RADIOHEAD,
};

type Routes = Vec<(Method, &'static str, Vec<Answer>)>;

const HELD: &str = r#"{"album_id":"local-1","in_library":true,"track_count":2}"#;

const LIBRARY: &str = r#"{"policy_revision":"p1","library_roots":[
    {"id":"first","path":"/data/media/music","policy":"automatic"},
    {"id":"second","path":"/data/media/older/","policy":"automatic"}]}"#;

const MADE: &str = r#"{"job_id":"plan-1","preview_token":"kept-to-itself"}"#;

const PLANNING: &str =
    r#"{"job_id":"plan-1","phase":"planning","state":"running","operation_row_revision":1}"#;

const READY: &str =
    r#"{"job_id":"plan-1","phase":"ready","state":"ready","operation_row_revision":4}"#;

const BOTH: &str = r#"{"items":[
    {"source_root_id":"first","source_relative_path":"Radiohead/OK Computer/01 Airbag.flac","eligibility":"blocked"},
    {"source_root_id":"second","source_relative_path":"02 Paranoid Android.mp3"}],"next_cursor":null}"#;

fn planning(plan: Vec<Answer>, items: Vec<Answer>) -> Routes {
    vec![
        (Method::Get, "/status", answers(HELD)),
        (
            Method::Get,
            "/api/v3/settings/library-management",
            answers(r#"{"settings_revision":"s1"}"#),
        ),
        (Method::Get, "/api/v3/settings/library", answers(LIBRARY)),
        (Method::Post, "/previews/plan-1/discard", answers("{}")),
        (Method::Post, "/previews", answers(MADE)),
        (Method::Get, "/previews/plan-1/items", items),
        (Method::Get, "/previews/plan-1", plan),
    ]
}

fn plan(body: &str) -> Answer {
    Answer::reply(200, body.to_owned())
}

#[tokio::test(start_paused = true)]
async fn an_album_s_files_are_read_from_a_plan_that_is_discarded_and_never_applied() {
    let (droppedneedle, http, _kept) =
        answering(planning(vec![plan(PLANNING), plan(READY)], answers(BOTH)));

    let files = droppedneedle.files(MusicUnit::Album, OK_COMPUTER).await;

    assert_eq!(
        files.ok(),
        Some(vec![
            "/data/media/music/Radiohead/OK Computer/01 Airbag.flac".to_owned(),
            "/data/media/older/02 Paranoid Android.mp3".to_owned(),
        ])
    );
    let written: Vec<String> = sent(&http)
        .into_iter()
        .filter(|one| !one.starts_with("Get "))
        .collect();
    assert_eq!(
        written,
        [
            "Post /api/v3/library/management/previews",
            "Post /api/v3/library/management/previews/plan-1/discard",
        ]
    );
    assert_eq!(
        posted(&http, Method::Post, "/previews"),
        Some(json!({
            "selection": { "kind": "albums", "ids": ["local-1"] },
            "expected_settings_revision": "s1",
            "expected_policy_revision": "p1",
            "include_organized": true,
        }))
    );
    assert_eq!(
        posted(&http, Method::Post, "/discard"),
        Some(json!({ "expected_operation_row_revision": 4 }))
    );
}

#[tokio::test]
async fn an_artist_s_files_are_those_of_each_album_a_removal_takes_page_after_page() {
    let mut routes = planning(
        vec![plan(READY)],
        vec![
            plan(
                r#"{"items":[{"source_root_id":"first","source_relative_path":"a.flac"}],"next_cursor":"more"}"#,
            ),
            plan(
                r#"{"items":[{"source_root_id":"first","source_relative_path":"b.flac"}],"next_cursor":null}"#,
            ),
        ],
    );
    routes.insert(
        0,
        (
            Method::Get,
            "11111111-1111-1111-1111-111111111111/status",
            answers(r#"{"album_id":"asked-for","in_library":false,"track_count":0}"#),
        ),
    );
    routes.push((
        Method::Get,
        "/owned-releases",
        answers(
            r#"{"items":[{"id":"b1392450-e666-3926-a536-22c65f834433"},
                {"id":"11111111-1111-1111-1111-111111111111"},{"id":"not-one"}],"complete":true}"#,
        ),
    ));
    routes.push((
        Method::Get,
        "/api/v3/artists/a74b1b7f",
        answers(
            r#"{"name":"Radiohead","musicbrainz_id":"a74b1b7f-71a5-4011-9441-d0b5e4122711","in_library":true,"followed":false}"#,
        ),
    ));
    let (droppedneedle, http, _kept) = answering(routes);

    let files = droppedneedle.files(MusicUnit::Artist, RADIOHEAD).await;

    assert_eq!(
        files.ok(),
        Some(vec![
            "/data/media/music/a.flac".to_owned(),
            "/data/media/music/b.flac".to_owned(),
        ])
    );
    assert_eq!(
        posted(&http, Method::Post, "/previews")
            .and_then(|body| body.pointer("/selection/ids").cloned()),
        Some(json!(["local-1"]))
    );
    assert!(sent(&http)
        .iter()
        .any(|one| one.ends_with("/items?limit=200&cursor=more")));
}

#[tokio::test]
async fn a_plan_that_leaves_a_file_open_is_not_known_and_still_discarded() {
    for items in [
        r#"{"items":[]}"#,
        r#"{"items":[{"source_root_id":"first"}]}"#,
        r#"{"items":[{"source_relative_path":"a.flac"}]}"#,
        r#"{"items":[{"source_root_id":"gone","source_relative_path":"a.flac"}]}"#,
        r#"{"items":[{"source_root_id":"first","source_relative_path":"../a.flac"}]}"#,
        r#"{"items":[{"source_root_id":"first","source_relative_path":"/a.flac"}]}"#,
        r#"{"items":[{"source_root_id":"first","source_relative_path":"a.flac"},{"source_root_id":"first"}]}"#,
        r#"{"items":[{"source_root_id":"first","source_relative_path":"a.flac"}],"next_cursor":"same"}"#,
    ] {
        let (droppedneedle, http, _kept) = answering(planning(vec![plan(READY)], answers(items)));

        let files = droppedneedle.files(MusicUnit::Album, OK_COMPUTER).await;

        assert_eq!(refusal(files), Some(NOT_SAID.to_owned()), "{items}");
        assert!(posted(&http, Method::Post, "/discard").is_some(), "{items}");
    }
}

#[tokio::test(start_paused = true)]
async fn a_plan_that_fails_or_is_not_ready_in_time_leaves_the_files_not_known() {
    for (stands, said, looks) in [
        (
            r#"{"job_id":"plan-1","phase":"planning","state":"failed"}"#,
            NOT_SAID,
            1,
        ),
        (PLANNING, TOO_SLOW, LOOKS),
    ] {
        let (droppedneedle, http, _kept) = answering(planning(vec![plan(stands)], answers(BOTH)));

        let files = droppedneedle.files(MusicUnit::Album, OK_COMPUTER).await;

        assert_eq!(refusal(files), Some(said.to_owned()), "{stands}");
        let looked = sent(&http)
            .iter()
            .filter(|one| one.ends_with("/previews/plan-1"))
            .count();
        assert_eq!(looked, looks, "{stands}");
    }
}

#[tokio::test]
async fn a_plan_droppedneedle_will_not_make_is_a_failure_and_never_no_file() {
    let mut routes = planning(vec![plan(READY)], answers(BOTH));
    routes.insert(
        0,
        (
            Method::Post,
            "/previews",
            status(409, r#"{"detail":"the library is off"}"#),
        ),
    );
    let (droppedneedle, _http, _kept) = answering(routes);

    let files = droppedneedle.files(MusicUnit::Album, OK_COMPUTER).await;

    assert!(files.is_err());
}
