//! What every test of the client builds on: a DroppedNeedle answering by route, the key it
//! made kept beside the adapter, and what it was sent.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use lemonfiber_fixtures::http::{Answer, Fake};
use lemonfiber_fixtures::ports::Stopped;
use lemonfiber_fixtures::scratch::Scratch;
use lemonfiber_ports::http::{Method, Request};
use lemonfiber_ports::service::Failure;

use super::{made_with, DroppedNeedle, KEPT_KEY};

pub const BASE: &str = "http://droppedneedle:8688";

/// The password lemonfiber minted for the adapter's administrator.
pub const PASSWORD: &str = "fedcba9876543210fedcba9876543210";

/// The key DroppedNeedle made for it.
pub const KEY: &str = "dnk_0123456789abcdef0123456789abcdef0123456789ab";

/// What DroppedNeedle calls that key by.
pub const KEY_ID: &str = "key-1";

/// 2026-06-15, the day the tests' clock is stopped on.
pub const TODAY: u64 = 1_781_481_600;

pub const OK_COMPUTER: &str = "b1392450-e666-3926-a536-22c65f834433";

pub const RADIOHEAD: &str = "a74b1b7f-71a5-4011-9441-d0b5e4122711";

/// A directory of its own for each test.
pub fn kept() -> Scratch {
    static TAKEN: AtomicUsize = AtomicUsize::new(0);
    Scratch::new(&format!(
        "droppedneedle-{}",
        TAKEN.fetch_add(1, Ordering::Relaxed)
    ))
}

/// A DroppedNeedle at [`BASE`] asked over `http`, its key kept in `kept`.
pub fn droppedneedle_in(http: &Arc<Fake>, kept: &Scratch) -> DroppedNeedle {
    DroppedNeedle::new(
        http.clone(),
        BASE,
        Arc::new(PASSWORD.to_owned()),
        kept.path(),
        Stopped::at(TODAY),
    )
}

/// What the adapter keeps of `key`, made with [`PASSWORD`].
pub fn written(key: &str) -> String {
    serde_json::json!({ "key": key, "made_with": made_with(key, PASSWORD) }).to_string()
}

/// Keep [`KEY`] in `kept`, as a first run made earlier left it.
pub fn keyed(kept: &Scratch) {
    let _ = std::fs::write(kept.path().join(KEPT_KEY), written(KEY));
}

/// A DroppedNeedle that made its key earlier, answering by method and what the URL
/// contains, each route's answers in turn.
pub fn answering(
    routes: Vec<(Method, &'static str, Vec<Answer>)>,
) -> (DroppedNeedle, Arc<Fake>, Scratch) {
    let http = Fake::by_route_in_turn(routes);
    let kept = kept();
    keyed(&kept);
    (droppedneedle_in(&http, &kept), http, kept)
}

/// A JSON answer.
pub fn json(body: &str) -> Vec<Answer> {
    vec![Answer::reply(200, body.to_owned())]
}

/// An answer of `status` with `body`.
pub fn status(status: u16, body: &str) -> Vec<Answer> {
    vec![Answer::reply(status, body.to_owned())]
}

/// Each request `http` was sent, as its method and its path beneath [`BASE`].
pub fn sent(http: &Fake) -> Vec<String> {
    http.requests()
        .into_iter()
        .map(|one| format!("{:?} {}", one.method, one.url.trim_start_matches(BASE)))
        .collect()
}

/// The body of the request `http` was sent whose method is `method` and URL contains
/// `fragment`, read as JSON.
pub fn posted(http: &Fake, method: Method, fragment: &str) -> Option<serde_json::Value> {
    http.requests()
        .into_iter()
        .find(|one: &Request| one.method == method && one.url.contains(fragment))
        .and_then(|one| one.body)
        .and_then(|body| serde_json::from_str(&body).ok())
}

/// The headers of the first request `http` was sent whose URL contains `fragment`.
pub fn headers(http: &Fake, fragment: &str) -> Vec<(String, String)> {
    http.requests()
        .into_iter()
        .find(|one| one.url.contains(fragment))
        .map(|one| one.headers)
        .unwrap_or_default()
}

/// What DroppedNeedle was refused for, where `answer` is a refusal.
pub fn refusal<T>(answer: Result<T, Failure>) -> Option<String> {
    match answer {
        Err(Failure::Refused { detail, .. }) => Some(detail),
        _ => None,
    }
}

/// Why it was answered unsupported, where `answer` is.
pub fn unsupported_for<T>(answer: Result<T, Failure>) -> Option<String> {
    match answer {
        Err(Failure::Unsupported { detail, .. }) => Some(detail),
        _ => None,
    }
}
