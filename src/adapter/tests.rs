use std::sync::Arc;

use axum::body::Body;
use axum::http::{header, HeaderValue, Request, StatusCode};
use lemonfiber_adapter_kit::testing::{request, unborne};
use lemonfiber_contract::adapter::{about_path, ready_path, About};
use lemonfiber_contract::capabilities::music;
use lemonfiber_contract::wire::{ACT, OPERATORS};
use lemonfiber_fixtures::http::{Answer, Fake};
use tower::ServiceExt as _;

use super::{about, kit, DIGEST, RELEASE, UPSTREAM};
use crate::droppedneedle::testing::{
    answering, droppedneedle_in, json, kept, sent, status, BASE, KEY,
};
use crate::droppedneedle::DroppedNeedle;
use lemonfiber_ports::http::Method;

const PROFILES: &str = "/lemonfiber/music.curate/v1/profiles";

fn a_key() -> String {
    ('e'..='t').collect()
}

async fn served(
    droppedneedle: DroppedNeedle,
    method: &str,
    path: &str,
    key: Option<&str>,
    body: &str,
) -> (StatusCode, Vec<u8>) {
    let mut request = Request::builder().method(method).uri(path);
    if let Some(key) = key {
        request = request.header(header::AUTHORIZATION, format!("Bearer {key}"));
    }
    let Ok(request) = request.body(Body::from(body.to_owned())) else {
        return (StatusCode::IM_A_TEAPOT, Vec::new());
    };
    let Ok(response) = kit(a_key(), Arc::new(droppedneedle))
        .router()
        .oneshot(request)
        .await;
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .map(|bytes| bytes.to_vec())
        .unwrap_or_default();
    (status, bytes)
}

async fn answered(
    method: &str,
    path: &str,
    key: Option<&str>,
    body: &str,
) -> (StatusCode, Vec<u8>) {
    let kept = kept();
    served(
        droppedneedle_in(&Fake::silent(), &kept),
        method,
        path,
        key,
        body,
    )
    .await
}

#[test]
fn it_speaks_both_curating_contracts_and_indexer_pull_and_names_the_release_its_recordings_were_taken_from(
) {
    let said = about();
    assert_eq!(
        said.speaks,
        [
            "indexer.pull@1.1",
            "library.curate@1.11",
            "music.curate@1.3"
        ]
    );
    assert_eq!(said.upstream, UPSTREAM);
    assert_eq!(
        said.releases
            .iter()
            .map(|release| (release.version.as_str(), release.digest.as_str()))
            .collect::<Vec<_>>(),
        [(RELEASE, DIGEST)]
    );
}

#[tokio::test]
async fn it_answers_every_operation_it_says_it_offers_and_no_other() {
    let kept = kept();
    let droppedneedle = Arc::new(droppedneedle_in(&Fake::silent(), &kept));
    let searching = serde_json::json!({"ask": {
        "unit": "album",
        "reference": "conformance",
        "root_folder": "/data/conformance",
        "quality_profile": 1,
        "metadata_profile": 1,
        "search": true,
    }});

    assert_eq!(
        unborne(
            &kit(a_key(), droppedneedle),
            &[(music::curate::request::OPERATION, searching)]
        )
        .await,
        Vec::<String>::new()
    );
}

#[tokio::test]
async fn about_is_answered_under_the_plugin_s_key() {
    let key = a_key();
    let (status, body) = answered("GET", &about_path(), Some(&key), "").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(serde_json::from_slice::<About>(&body).ok(), Some(about()));
}

#[tokio::test]
async fn nothing_is_answered_without_the_key_or_under_another() {
    for key in [None, Some("not-the-plugin-s-key")] {
        assert_eq!(
            answered("POST", PROFILES, key, "{}").await.0,
            StatusCode::UNAUTHORIZED
        );
        assert_eq!(
            answered("GET", &about_path(), key, "").await.0,
            StatusCode::UNAUTHORIZED
        );
    }
}

#[tokio::test]
async fn an_unreachable_droppedneedle_is_answered_as_the_refusal_the_contract_declares() {
    let key = a_key();
    let (status, body) = answered("POST", PROFILES, Some(&key), "{}").await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    let refusal: Option<serde_json::Value> = serde_json::from_slice(&body).ok();
    assert_eq!(
        refusal.and_then(|refusal| refusal.get("type").cloned()),
        Some(serde_json::json!("unavailable"))
    );
}

#[tokio::test]
async fn an_operation_of_either_contract_is_answered_from_what_droppedneedle_says() {
    let key = a_key();
    let (droppedneedle, _, _kept) = answering(vec![(
        Method::Get,
        "/api/v3/admin/support-bundle",
        json(r#"{"version":"3.4.0"}"#),
    )]);
    let (status, body) = served(
        droppedneedle,
        "POST",
        "/lemonfiber/library.curate/v1/identity",
        Some(&key),
        "{}",
    )
    .await;
    let said: Option<serde_json::Value> = serde_json::from_slice(&body).ok();
    assert_eq!(
        (status, said.and_then(|said| said.get("version").cloned())),
        (StatusCode::OK, Some(serde_json::json!("3.4.0")))
    );
    let (droppedneedle, _, _kept) = answering(vec![
        (
            Method::Get,
            "/api/v3/settings/library",
            json(
                r#"{"library_roots":[{"id":"m","path":"/data/media/music","policy":"automatic"}]}"#,
            ),
        ),
        (
            Method::Get,
            "/api/v3/settings/download-clients/policy",
            json(r#"{"quality_min":"mp3_320","quality_max":"lossless"}"#),
        ),
    ]);
    let (status, _) = served(droppedneedle, "POST", PROFILES, Some(&key), "{}").await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn a_capability_it_does_not_speak_is_refused_as_unknown() {
    let key = a_key();
    let (status, _) = answered(
        "POST",
        "/lemonfiber/download.usenet/v1/transfers",
        Some(&key),
        "{}",
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn it_is_ready_while_droppedneedle_answers_its_api_to_the_key_it_made() {
    let key = a_key();
    let (up, http, _kept) = answering(vec![
        (Method::Get, "/health", json(r#"{"status":"ok"}"#)),
        (Method::Get, "/api/v3/me", json("{}")),
    ]);
    let (status, body) = served(up, "GET", &ready_path(), Some(&key), "").await;
    assert_eq!(
        (status, body.as_slice()),
        (StatusCode::OK, b"true".as_slice())
    );
    assert!(http
        .requests()
        .iter()
        .any(|asked| asked.url == format!("{BASE}/api/v3/me")
            && asked
                .headers
                .contains(&("X-Api-Key".to_owned(), KEY.to_owned()))));
    for down in [Fake::silent(), Fake::always(Answer::reply(503, ""))] {
        let kept = kept();
        let (status, body) = served(
            droppedneedle_in(&down, &kept),
            "GET",
            &ready_path(),
            Some(&key),
            "",
        )
        .await;
        assert_eq!(
            (status, body.as_slice()),
            (StatusCode::OK, b"false".as_slice())
        );
    }
}

#[tokio::test]
async fn an_act_of_the_operators_presents_a_refused_password_once_more() {
    let http = Fake::by_route_in_turn(vec![
        (Method::Get, "/api/v3/auth/setup/status", json("{}")),
        (Method::Post, "/api/v3/auth/login", status(401, "")),
    ]);
    let kept = kept();
    let router = kit(a_key(), Arc::new(droppedneedle_in(&http, &kept))).router();
    let mut presented = Vec::new();
    for is_the_operators in [false, false, true, false] {
        let mut asked = request("POST", PROFILES, Some(&a_key()), "{}");
        if is_the_operators {
            asked
                .headers_mut()
                .insert(ACT, HeaderValue::from_static(OPERATORS));
        }
        let Ok(response) = router.clone().oneshot(asked).await;
        assert!(!response.status().is_success());
        presented.push(
            sent(&http)
                .iter()
                .filter(|one| *one == "Post /api/v3/auth/login")
                .count(),
        );
    }
    assert_eq!(presented, [1, 1, 2, 2]);
}
