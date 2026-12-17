use lemonfiber_ports::http::Method;
use lemonfiber_ports::service::{AggregatorAt, KnownAggregator, Protocol, PullsIndexers as _};
use serde_json::json;

use super::super::testing::{answering, json, posted, sent, unsupported_for};

const CONNECTION: &str = "/api/v3/settings/prowlarr/config";

const BACKEND: &str = "/api/v3/settings/indexers/search-backend";

const INDEXERS: &str = "/api/v3/settings/indexers";

const SAVED: &str = r#"{"id":"saved"}"#;

const THE_OPERATORS: &str = r#"{"id":"a1","name":"Mine","url":"https://nzb.example","api_key":"********","categories":[3000],"enabled":true,"priority":1}"#;

const OURS: &str = r#"{"id":"h1","name":"NZBHydra2 (lemonfiber)","url":"http://nzbhydra2:5076","api_key":"********","categories":[3000,3010,3040],"enabled":false,"priority":1}"#;

fn aggregator(protocol: &str, name: &str, url: &str) -> AggregatorAt {
    AggregatorAt {
        name: name.to_owned(),
        url: url.to_owned(),
        protocol: Protocol(protocol.to_owned()),
        key: "the-aggregator-key".to_owned(),
    }
}

fn prowlarr() -> AggregatorAt {
    aggregator("servarr", "Prowlarr", "http://prowlarr:9696")
}

fn hydra() -> AggregatorAt {
    aggregator("nzbhydra2", "NZBHydra2", "http://nzbhydra2:5076")
}

#[tokio::test]
async fn a_prowlarr_is_its_connection_and_the_backend_it_searches() {
    let (droppedneedle, http, _kept) = answering(vec![
        (Method::Put, CONNECTION, json("{}")),
        (Method::Put, BACKEND, json(r#"{"backend":"prowlarr"}"#)),
    ]);

    assert!(droppedneedle.add_aggregator(&prowlarr()).await.is_ok());

    assert_eq!(
        sent(&http),
        [format!("Put {CONNECTION}"), format!("Put {BACKEND}")]
    );
    assert_eq!(
        posted(&http, Method::Put, CONNECTION),
        Some(json!({
            "enabled": true,
            "url": "http://prowlarr:9696",
            "api_key": "the-aggregator-key",
        }))
    );
    assert_eq!(
        posted(&http, Method::Put, BACKEND),
        Some(json!({ "backend": "prowlarr" }))
    );
}

#[tokio::test]
async fn an_nzbhydra2_is_a_newznab_indexer_of_its_own_and_the_operators_are_left_alone() {
    let (droppedneedle, http, _kept) = answering(vec![
        (Method::Get, INDEXERS, json(&format!("[{THE_OPERATORS}]"))),
        (Method::Post, INDEXERS, json(SAVED)),
    ]);

    assert!(droppedneedle.add_aggregator(&hydra()).await.is_ok());

    assert_eq!(
        sent(&http),
        [format!("Get {INDEXERS}"), format!("Post {INDEXERS}")]
    );
    assert_eq!(
        posted(&http, Method::Post, INDEXERS),
        Some(json!({
            "id": "",
            "name": "NZBHydra2 (lemonfiber)",
            "url": "http://nzbhydra2:5076",
            "api_key": "the-aggregator-key",
            "categories": [3000, 3010, 3040],
            "enabled": true,
            "priority": 1,
        }))
    );
}

#[tokio::test]
async fn an_nzbhydra2_it_added_before_is_saved_over_in_place() {
    let (droppedneedle, http, _kept) = answering(vec![
        (
            Method::Get,
            INDEXERS,
            json(&format!("[{THE_OPERATORS},{OURS}]")),
        ),
        (Method::Put, "/api/v3/settings/indexers/h1", json(SAVED)),
    ]);

    assert!(droppedneedle.add_aggregator(&hydra()).await.is_ok());

    assert_eq!(
        sent(&http),
        [format!("Get {INDEXERS}"), format!("Put {INDEXERS}/h1")]
    );
    assert_eq!(
        posted(&http, Method::Put, "/indexers/h1").and_then(|body| body.get("id").cloned()),
        Some(json!("h1"))
    );
}

#[tokio::test]
async fn its_aggregators_are_the_prowlarr_it_searches_and_its_own_indexers() {
    let (droppedneedle, _http, _kept) = answering(vec![
        (
            Method::Get,
            CONNECTION,
            json(r#"{"enabled":true,"url":"http://prowlarr:9696","api_key":"********"}"#),
        ),
        (Method::Get, BACKEND, json(r#"{"backend":"prowlarr"}"#)),
        (
            Method::Get,
            INDEXERS,
            json(&format!("[{THE_OPERATORS},{OURS}]")),
        ),
    ]);

    assert_eq!(
        droppedneedle.aggregators().await.ok(),
        Some(vec![
            KnownAggregator {
                id: "prowlarr".to_owned(),
                url: "http://prowlarr:9696".to_owned(),
                keyed: true,
            },
            KnownAggregator {
                id: "h1".to_owned(),
                url: "http://nzbhydra2:5076".to_owned(),
                keyed: true,
            },
        ])
    );
}

#[tokio::test]
async fn a_prowlarr_connection_switched_off_or_not_searched_is_not_one_it_reads() {
    for (connection, backend) in [
        (
            r#"{"enabled":false,"url":"http://prowlarr:9696","api_key":"********"}"#,
            r#"{"backend":"prowlarr"}"#,
        ),
        (
            r#"{"enabled":true,"url":"http://prowlarr:9696","api_key":""}"#,
            r#"{"backend":"indexers"}"#,
        ),
        (
            r#"{"enabled":true,"url":"","api_key":""}"#,
            r#"{"backend":"prowlarr"}"#,
        ),
    ] {
        let (droppedneedle, _http, _kept) = answering(vec![
            (Method::Get, CONNECTION, json(connection)),
            (Method::Get, BACKEND, json(backend)),
            (Method::Get, INDEXERS, json("[]")),
        ]);
        assert_eq!(
            droppedneedle.aggregators().await.ok(),
            Some(Vec::new()),
            "{connection} {backend}"
        );
    }
}

#[tokio::test]
async fn reading_again_asks_nothing_and_another_api_is_unsupported() {
    let (droppedneedle, http, _kept) = answering(Vec::new());
    assert!(droppedneedle.pull().await.is_ok());
    assert!(unsupported_for(
        droppedneedle
            .add_aggregator(&aggregator("jackett", "Jackett", "http://jackett:9117"))
            .await
    )
    .is_some());
    assert!(http.requests().is_empty());
}
