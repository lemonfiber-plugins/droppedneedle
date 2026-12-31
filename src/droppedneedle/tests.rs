use std::os::unix::fs::PermissionsExt;
use std::sync::Arc;

use lemonfiber_adapter_kit::credential::Holding;
use lemonfiber_fixtures::http::{Answer, Fake};
use lemonfiber_fixtures::ports::Stopped;
use lemonfiber_fixtures::scratch::Scratch;
use lemonfiber_ports::http::Method;
use lemonfiber_ports::service::Failure;

use super::testing::{
    answering, droppedneedle_in, headers, json, kept, keyed, posted, refusal, sent, status, BASE,
    KEY, PASSWORD,
};
use super::{
    unsupported, DroppedNeedle, ACTING_AS, ASKS_FOR_A_CODE, KEPT_KEY, SERVICE, SIGNED_IN_ELSEWHERE,
};

struct Unheld;

impl Holding for Unheld {
    fn key(&self) -> Result<String, String> {
        Err("upstream.json is not there".to_owned())
    }
}

const SESSION: &str = r#"{"token":"session-token","user":{}}"#;

fn made() -> String {
    format!(r#"{{"token":"{KEY}","key":{{}}}}"#)
}

fn first_run(setup_status: &str, login: Vec<Answer>) -> (DroppedNeedle, Arc<Fake>, Scratch) {
    let http = Fake::by_route_in_turn(vec![
        (Method::Get, "/api/v3/auth/setup/status", json(setup_status)),
        (Method::Post, "/api/v3/auth/setup", status(201, SESSION)),
        (Method::Post, "/api/v3/auth/login", login),
        (Method::Post, "/api/v3/admin/api-keys", status(201, &made())),
        (Method::Put, "/api/v3/settings/musicbrainz", json("{}")),
        (Method::Get, "/health", json(r#"{"status":"ok"}"#)),
        (Method::Get, "/api/v3/me", json(r#"{"role":"admin"}"#)),
    ]);
    let kept = kept();
    (droppedneedle_in(&http, &kept), http, kept)
}

fn kept_key(kept: &Scratch) -> Option<String> {
    std::fs::read_to_string(kept.path().join(KEPT_KEY)).ok()
}

#[tokio::test]
async fn it_answers_while_its_health_check_passes_and_its_api_answers_the_key_kept() {
    let (droppedneedle, http, _kept) = answering(vec![
        (Method::Get, "/health", json(r#"{"status":"ok"}"#)),
        (Method::Get, "/api/v3/me", json(r#"{"role":"admin"}"#)),
    ]);
    assert!(droppedneedle.answers().await);
    assert_eq!(sent(&http), ["Get /health", "Get /api/v3/me"]);
    assert!(headers(&http, "/health").is_empty());
    assert!(headers(&http, "/api/v3/me").contains(&("X-Api-Key".to_owned(), KEY.to_owned())));
}

#[tokio::test]
async fn it_does_not_answer_while_its_health_check_fails_or_its_key_is_refused() {
    let (unhealthy, http, _kept) = answering(vec![(Method::Get, "/health", status(503, ""))]);
    assert!(!unhealthy.answers().await);
    assert_eq!(sent(&http), ["Get /health"]);
    let (refused, _, _kept) = answering(vec![
        (Method::Get, "/health", json("{}")),
        (Method::Get, "/api/v3/me", status(401, "")),
    ]);
    assert!(!refused.answers().await);
    let unkeyed = Fake::by_route_in_turn(vec![(Method::Get, "/health", json("{}"))]);
    let unmade = kept();
    assert!(!droppedneedle_in(&unkeyed, &unmade).answers().await);
    let http = Fake::silent();
    let kept = kept();
    assert!(!droppedneedle_in(&http, &kept).answers().await);
}

#[tokio::test]
async fn a_first_run_nobody_made_is_made_for_the_adapters_administrator_and_its_key_kept() {
    let (droppedneedle, http, kept) = first_run(
        r#"{"setup_required":true,"code_required":false}"#,
        json(SESSION),
    );
    assert!(droppedneedle.answers().await);
    assert_eq!(
        posted(&http, Method::Post, "/api/v3/auth/setup"),
        Some(serde_json::json!({
            "username": ACTING_AS,
            "password": PASSWORD,
            "transport": "bearer",
        }))
    );
    assert_eq!(
        posted(&http, Method::Post, "/api/v3/admin/api-keys"),
        Some(serde_json::json!({ "name": ACTING_AS, "scope": "full_access", "expiry": "never" }))
    );
    assert!(headers(&http, "/api/v3/admin/api-keys").contains(&(
        "Authorization".to_owned(),
        "Bearer session-token".to_owned()
    )));
    assert!(headers(&http, "/api/v3/me").contains(&("X-Api-Key".to_owned(), KEY.to_owned())));
    assert_eq!(kept_key(&kept), Some(format!("{{\"key\":\"{KEY}\"}}")));
    let mode = std::fs::metadata(kept.path().join(KEPT_KEY))
        .map(|held| held.permissions().mode() & 0o777)
        .ok();
    assert_eq!(mode, Some(0o600));
    assert!(!sent(&http).iter().any(|one| one.contains("/login")));
}

#[tokio::test]
async fn a_first_run_made_earlier_is_signed_into_as_the_adapters_administrator() {
    let (droppedneedle, http, kept) = first_run(
        r#"{"setup_required":false,"code_required":false}"#,
        json(SESSION),
    );
    assert!(droppedneedle.answers().await);
    assert_eq!(
        posted(&http, Method::Post, "/api/v3/auth/login"),
        Some(serde_json::json!({
            "username": ACTING_AS,
            "password": PASSWORD,
            "transport": "bearer",
        }))
    );
    assert!(!sent(&http)
        .iter()
        .any(|one| one.ends_with("/api/v3/auth/setup")));
    assert!(kept_key(&kept).is_some());
}

#[tokio::test]
async fn a_first_run_it_cannot_make_or_sign_into_is_refused_saying_why_and_nothing_kept() {
    let (asks_a_code, http, kept) = first_run(
        r#"{"setup_required":true,"code_required":true}"#,
        json(SESSION),
    );
    assert_eq!(
        refusal(asks_a_code.call(Method::Get, "/api/v3/me", None).await),
        Some(ASKS_FOR_A_CODE.to_owned())
    );
    assert!(!sent(&http).iter().any(|one| one.contains("/api-keys")));
    assert_eq!(kept_key(&kept), None);
    let (elsewhere, _, kept) = first_run(
        r#"{"setup_required":false}"#,
        status(401, r#"{"error":{"code":"UNAUTHORIZED"}}"#),
    );
    assert_eq!(
        refusal(elsewhere.call(Method::Get, "/api/v3/me", None).await),
        Some(SIGNED_IN_ELSEWHERE.to_owned())
    );
    assert_eq!(kept_key(&kept), None);
    let (unread, _, _kept) = first_run("true", json(SESSION));
    assert!(refusal(unread.call(Method::Get, "/api/v3/me", None).await).is_some());
}

#[tokio::test]
async fn a_session_or_key_it_does_not_give_is_refused() {
    let (no_session, _, _kept) = first_run(r#"{"setup_required":false}"#, json("{}"));
    assert_eq!(
        refusal(no_session.call(Method::Get, "/api/v3/me", None).await),
        Some("DroppedNeedle gave no session".to_owned())
    );
    let http = Fake::by_route_in_turn(vec![
        (Method::Get, "/api/v3/auth/setup/status", json("{}")),
        (Method::Post, "/api/v3/auth/login", json(SESSION)),
        (
            Method::Post,
            "/api/v3/admin/api-keys",
            status(201, r#"{"token":""}"#),
        ),
    ]);
    let kept = kept();
    assert_eq!(
        refusal(
            droppedneedle_in(&http, &kept)
                .call(Method::Get, "/api/v3/me", None)
                .await
        ),
        Some("DroppedNeedle made no key".to_owned())
    );
    let refused = Fake::by_route_in_turn(vec![
        (Method::Get, "/api/v3/auth/setup/status", json("{}")),
        (Method::Post, "/api/v3/auth/login", json(SESSION)),
        (Method::Post, "/api/v3/admin/api-keys", status(403, "")),
    ]);
    assert!(matches!(
        droppedneedle_in(&refused, &kept)
            .call(Method::Get, "/api/v3/me", None)
            .await,
        Err(Failure::Unauthorised { .. })
    ));
}

#[tokio::test]
async fn without_a_password_nothing_is_asked_to_make_a_first_run() {
    let http = Fake::by_route_in_turn(vec![(Method::Get, "/", json("{}"))]);
    let kept = kept();
    let droppedneedle = DroppedNeedle::new(
        http.clone(),
        BASE,
        Arc::new(Unheld),
        kept.path(),
        Stopped::at(0),
    );
    assert_eq!(
        refusal(droppedneedle.call(Method::Get, "/api/v3/me", None).await),
        Some(
            "this adapter holds no password for DroppedNeedle's administrator: upstream.json \
             is not there"
                .to_owned()
        )
    );
    assert!(sent(&http).is_empty());
}

#[tokio::test]
async fn a_key_kept_in_another_shape_or_empty_is_refused_and_none_made_over_it() {
    for written in ["not json", r#"{"key":""}"#] {
        let http = Fake::by_route_in_turn(vec![(Method::Get, "/", json("{}"))]);
        let kept = kept();
        let _ = std::fs::write(kept.path().join(KEPT_KEY), written);
        let detail = refusal(
            droppedneedle_in(&http, &kept)
                .call(Method::Get, "/api/v3/me", None)
                .await,
        );
        assert!(
            detail.as_deref().is_some_and(|detail| detail.starts_with(
                "the key DroppedNeedle made for this adapter could not be read as the adapter wrote it"
            )),
            "{detail:?}"
        );
        assert!(sent(&http).is_empty());
    }
}

#[tokio::test]
async fn a_key_that_cannot_be_kept_or_read_is_refused() {
    let (_, http, sealed) = first_run(r#"{"setup_required":false}"#, json(SESSION));
    let shut = std::fs::set_permissions(sealed.path(), std::fs::Permissions::from_mode(0o500));
    let unkept = refusal(
        droppedneedle_in(&http, &sealed)
            .call(Method::Get, "/api/v3/me", None)
            .await,
    );
    let opened = std::fs::set_permissions(sealed.path(), std::fs::Permissions::from_mode(0o700));
    assert!(shut.is_ok() && opened.is_ok());
    assert!(
        unkept.as_deref().is_some_and(|detail| detail
            .starts_with("the key DroppedNeedle made for this adapter could not be kept: ")),
        "{unkept:?}"
    );
    let unmade = Scratch::unmade("droppedneedle-unmade");
    let http = Fake::by_route_in_turn(vec![(Method::Get, "/", json("{}"))]);
    let unread = refusal(
        droppedneedle_in(&http, &unmade)
            .call(Method::Get, "/api/v3/me", None)
            .await,
    );
    assert!(
        unread.as_deref().is_some_and(|detail| detail
            .starts_with("the key DroppedNeedle made for this adapter could not be read: ")),
        "{unread:?}"
    );
    assert!(sent(&http).is_empty());
}

#[tokio::test]
async fn a_key_kept_earlier_is_presented_and_no_first_run_made() {
    let http = Fake::by_route_in_turn(vec![(Method::Get, "/api/v3/me", json("{}"))]);
    let kept = kept();
    keyed(&kept);
    let droppedneedle = droppedneedle_in(&http, &kept);
    assert!(droppedneedle
        .call(Method::Get, "/api/v3/me", None)
        .await
        .is_ok());
    assert_eq!(sent(&http), ["Get /api/v3/me"]);
}

#[tokio::test]
async fn a_write_that_does_not_succeed_is_the_refusal_its_status_amounts_to() {
    let (droppedneedle, _, _kept) = answering(vec![(
        Method::Put,
        "/x",
        status(409, r#"{"error":"stale"}"#),
    )]);
    assert!(refusal(droppedneedle.write(Method::Put, "/x", None).await).is_some());
}

#[test]
fn what_it_cannot_do_is_unsupported_and_blamed_on_it() {
    assert!(matches!(
        unsupported("why"),
        Failure::Unsupported { service, detail, .. } if service == SERVICE && detail == "why"
    ));
}

#[test]
fn the_day_is_read_from_its_clock() {
    let http = Fake::silent();
    let kept = kept();
    assert_eq!(droppedneedle_in(&http, &kept).today(), "2026-06-15");
}

#[tokio::test]
async fn a_first_run_given_a_mirror_points_droppedneedle_at_it_before_its_key_is_kept() {
    let (droppedneedle, http, kept) = first_run(
        r#"{"setup_required":true,"code_required":false}"#,
        json(SESSION),
    );
    let droppedneedle = droppedneedle.mirrored(Some("http://musicbrainz.org:80/".to_owned()));

    assert!(droppedneedle.answers().await);
    assert_eq!(
        posted(&http, Method::Put, "/api/v3/settings/musicbrainz"),
        Some(serde_json::json!({
            "source_mode": "mirror",
            "api_url": "http://musicbrainz.org:80/ws/2",
            "rate_limit": 0,
            "community_acknowledged": false,
        }))
    );
    assert!(headers(&http, "/api/v3/settings/musicbrainz").contains(&(
        "Authorization".to_owned(),
        "Bearer session-token".to_owned()
    )));
    let order = sent(&http);
    let at = |asked: &str| order.iter().position(|one| one == asked);
    assert!(at("Post /api/v3/admin/api-keys") < at("Put /api/v3/settings/musicbrainz"));
    assert!(at("Put /api/v3/settings/musicbrainz") < at("Get /api/v3/me"));
    assert!(kept_key(&kept).is_some());
}

#[tokio::test]
async fn a_mirror_droppedneedle_refuses_keeps_no_key_and_one_never_given_is_never_set() {
    let http = Fake::by_route_in_turn(vec![
        (
            Method::Get,
            "/api/v3/auth/setup/status",
            json(r#"{"setup_required":true,"code_required":false}"#),
        ),
        (Method::Post, "/api/v3/auth/setup", status(201, SESSION)),
        (Method::Post, "/api/v3/admin/api-keys", status(201, &made())),
        (Method::Put, "/api/v3/settings/musicbrainz", status(422, "")),
        (Method::Get, "/health", json(r#"{"status":"ok"}"#)),
    ]);
    let refused_kept = kept();
    let refused =
        droppedneedle_in(&http, &refused_kept).mirrored(Some("http://mirror:80".to_owned()));

    assert!(!refused.answers().await);
    assert_eq!(kept_key(&refused_kept), None);

    let (unmirrored, http, _kept) = first_run(
        r#"{"setup_required":true,"code_required":false}"#,
        json(SESSION),
    );
    let unmirrored = unmirrored.mirrored(Some(String::new()));
    assert!(unmirrored.answers().await);
    assert!(!sent(&http).iter().any(|one| one.contains("/settings/")));
}
