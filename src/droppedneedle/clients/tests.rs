use lemonfiber_fixtures::http::Fake;
use lemonfiber_ports::http::Method;
use lemonfiber_ports::service::{
    Category, ClientProbe, Credential, DownloadClient, Protocol, RegisteredClient,
};
use lemonfiber_ports::Client as _;
use serde_json::json;

use super::super::testing::{
    answering, droppedneedle_in, json, kept, posted, refusal, sent, unsupported_for,
};
use super::reached;

const SABNZBD: &str = "/api/v3/settings/download-clients/sabnzbd";

const NZBGET: &str = "/api/v3/settings/download-clients/nzbget";

const SABNZBD_TEST: &str = "/api/v3/settings/download-clients/sabnzbd/test";

const NZBGET_TEST: &str = "/api/v3/settings/download-clients/nzbget/test";

const SABNZBD_UNSET: &str = r#"{"url":"","api_key":"","category":"*","downloads_mount":"/sabnzbd-downloads","enabled":false,"priority":0}"#;

const NZBGET_UNSET: &str = r#"{"url":"","username":"nzbget","password":"","category":"","downloads_mount":"/nzbget-downloads","enabled":false}"#;

const SABNZBD_HELD: &str = r#"{"url":"http://sabnzbd:8080","api_key":"********","category":"music","downloads_mount":"/sabnzbd-downloads","enabled":true,"priority":1}"#;

const NZBGET_HELD: &str = r#"{"url":"https://nzbget.example/nzbget","username":"nzbget","password":"********","category":"","downloads_mount":"/nzbget-downloads","enabled":false}"#;

const COMPLETED: &str = "/data/downloads/complete/music";

fn sabnzbd() -> DownloadClient {
    DownloadClient {
        name: "SABnzbd".to_owned(),
        host: "sabnzbd".to_owned(),
        port: 8080,
        protocol: Protocol("sabnzbd".to_owned()),
        credential: Credential::ApiKey("the-client-key".to_owned()),
        category: Category {
            field: "musicCategory".to_owned(),
            value: "music".to_owned(),
        },
        completed: Some(COMPLETED.to_owned()),
    }
}

fn nzbget() -> DownloadClient {
    DownloadClient {
        name: "NZBGet".to_owned(),
        host: "nzbget".to_owned(),
        port: 6789,
        protocol: Protocol("nzbget".to_owned()),
        credential: Credential::UserPass {
            username: "lemonfiber".to_owned(),
            password: "the-client-password".to_owned(),
        },
        category: Category {
            field: "musicCategory".to_owned(),
            value: "music".to_owned(),
        },
        completed: Some(COMPLETED.to_owned()),
    }
}

#[tokio::test]
async fn a_sabnzbd_is_set_in_its_sabnzbd_settings_keeping_what_lemonfiber_does_not_name() {
    let (droppedneedle, http, _kept) = answering(vec![
        (Method::Get, SABNZBD, json(SABNZBD_UNSET)),
        (Method::Put, SABNZBD, json(SABNZBD_HELD)),
    ]);
    assert!(droppedneedle
        .register_download_client(&sabnzbd())
        .await
        .is_ok());
    assert_eq!(
        sent(&http),
        [format!("Get {SABNZBD}"), format!("Put {SABNZBD}")]
    );
    assert_eq!(
        posted(&http, Method::Put, SABNZBD),
        Some(json!({
            "url": "http://sabnzbd:8080",
            "api_key": "the-client-key",
            "category": "music",
            "downloads_mount": COMPLETED,
            "enabled": true,
            "priority": 0,
        }))
    );
}

#[tokio::test]
async fn an_nzbget_is_set_in_its_nzbget_settings_with_its_name_and_password() {
    let (droppedneedle, http, _kept) = answering(vec![
        (Method::Get, NZBGET, json(NZBGET_UNSET)),
        (Method::Put, NZBGET, json(NZBGET_HELD)),
    ]);
    assert!(droppedneedle
        .register_download_client(&nzbget())
        .await
        .is_ok());
    assert_eq!(
        posted(&http, Method::Put, NZBGET),
        Some(json!({
            "url": "http://nzbget:6789",
            "username": "lemonfiber",
            "password": "the-client-password",
            "category": "music",
            "downloads_mount": COMPLETED,
            "enabled": true,
        }))
    );
}

#[tokio::test]
async fn a_torrent_client_and_a_credential_its_client_does_not_take_are_refused_unasked() {
    let http = Fake::silent();
    let kept = kept();
    let droppedneedle = droppedneedle_in(&http, &kept);
    let torrent = DownloadClient {
        protocol: Protocol("qbittorrent".to_owned()),
        ..sabnzbd()
    };
    assert_eq!(
        unsupported_for(droppedneedle.register_download_client(&torrent).await).as_deref(),
        Some(
            "DroppedNeedle downloads from Usenet alone, through SABnzbd or NZBGet, so not through qbittorrent"
        )
    );
    let keyed_nzbget = DownloadClient {
        credential: Credential::ApiKey("key".to_owned()),
        ..nzbget()
    };
    assert_eq!(
        unsupported_for(droppedneedle.register_download_client(&keyed_nzbget).await).as_deref(),
        Some("DroppedNeedle signs in to NZBGet with a username and password alone")
    );
    let signed_sabnzbd = DownloadClient {
        credential: nzbget().credential,
        ..sabnzbd()
    };
    assert_eq!(
        unsupported_for(
            droppedneedle
                .register_download_client(&signed_sabnzbd)
                .await
        )
        .as_deref(),
        Some("DroppedNeedle signs in to SABnzbd with an API key alone")
    );
    assert!(http.requests().is_empty());
}

#[tokio::test]
async fn a_client_handed_no_completed_folder_is_refused_naming_the_lemonfiber_that_hands_one() {
    let http = Fake::silent();
    let kept = kept();
    let droppedneedle = droppedneedle_in(&http, &kept);
    for unfoldered in [None, Some(String::new())] {
        let client = DownloadClient {
            completed: unfoldered,
            ..sabnzbd()
        };
        assert_eq!(
            unsupported_for(droppedneedle.register_download_client(&client).await).as_deref(),
            Some(
                "DroppedNeedle imports what SABnzbd finished from the folder its downloads complete into, which a newer lemonfiber hands it"
            )
        );
        assert!(unsupported_for(
            droppedneedle
                .update_download_client("sabnzbd", &client)
                .await
        )
        .is_some());
    }
    assert!(http.requests().is_empty());
}

#[tokio::test]
async fn a_slot_holding_no_completed_folder_answers_none() {
    let (droppedneedle, _, _kept) = answering(vec![
        (
            Method::Get,
            SABNZBD,
            json(r#"{"url":"http://sabnzbd:8080","category":"music","downloads_mount":""}"#),
        ),
        (Method::Get, NZBGET, json(NZBGET_UNSET)),
    ]);
    let held = droppedneedle.download_clients().await.ok();
    assert_eq!(
        held.as_deref().map(|held| held
            .iter()
            .map(|one| one.completed.clone())
            .collect::<Vec<_>>()),
        Some(vec![None])
    );
}

#[tokio::test]
async fn its_clients_are_each_set_slot_by_the_host_and_port_its_address_reaches() {
    let (droppedneedle, http, _kept) = answering(vec![
        (Method::Get, SABNZBD, json(SABNZBD_HELD)),
        (Method::Get, NZBGET, json(NZBGET_HELD)),
    ]);
    assert_eq!(
        droppedneedle.download_clients().await.ok(),
        Some(vec![
            RegisteredClient {
                id: "sabnzbd".to_owned(),
                host: "sabnzbd".to_owned(),
                port: 8080,
                category: Some(Category {
                    field: "category".to_owned(),
                    value: "music".to_owned(),
                }),
                completed: Some("/sabnzbd-downloads".to_owned()),
            },
            RegisteredClient {
                id: "nzbget".to_owned(),
                host: "nzbget.example".to_owned(),
                port: 443,
                category: Some(Category {
                    field: "category".to_owned(),
                    value: String::new(),
                }),
                completed: Some("/nzbget-downloads".to_owned()),
            },
        ])
    );
    assert_eq!(
        sent(&http),
        [format!("Get {SABNZBD}"), format!("Get {NZBGET}")]
    );
}

#[tokio::test]
async fn a_slot_with_no_address_or_one_that_reaches_no_host_holds_no_client() {
    let (droppedneedle, _, _kept) = answering(vec![
        (Method::Get, SABNZBD, json(SABNZBD_UNSET)),
        (
            Method::Get,
            NZBGET,
            json(r#"{"url":"http://nzbget:port","category":""}"#),
        ),
    ]);
    assert_eq!(
        droppedneedle.download_clients().await.ok(),
        Some(Vec::new())
    );
}

#[test]
fn an_address_reaches_its_host_on_its_port_or_its_scheme_s() {
    assert_eq!(
        reached("http://sabnzbd:8080/sabnzbd?x#y"),
        Some(("sabnzbd".to_owned(), 8080))
    );
    assert_eq!(reached("https://nzbget"), Some(("nzbget".to_owned(), 443)));
    assert_eq!(reached("http://[::1]"), Some(("[::1]".to_owned(), 80)));
    assert_eq!(
        reached("http://[::1]:6789"),
        Some(("[::1]".to_owned(), 6789))
    );
    assert_eq!(reached("sabnzbd:8080"), None);
    assert_eq!(reached("http://:8080"), None);
    assert_eq!(reached("http://sabnzbd:none"), None);
}

#[tokio::test]
async fn a_client_is_updated_in_the_slot_its_id_names_and_no_other() {
    let (droppedneedle, http, _kept) = answering(vec![
        (Method::Get, SABNZBD, json(SABNZBD_HELD)),
        (Method::Put, SABNZBD, json(SABNZBD_HELD)),
    ]);
    assert!(droppedneedle
        .update_download_client("sabnzbd", &sabnzbd())
        .await
        .is_ok());
    assert_eq!(
        sent(&http),
        [format!("Get {SABNZBD}"), format!("Put {SABNZBD}")]
    );
    assert_eq!(
        refusal(
            droppedneedle
                .update_download_client("nzbget", &sabnzbd())
                .await
        )
        .as_deref(),
        Some("DroppedNeedle holds its SABnzbd client as sabnzbd, not as nzbget")
    );
    assert_eq!(
        refusal(droppedneedle.update_download_client("1", &sabnzbd()).await).as_deref(),
        Some("DroppedNeedle holds no download client called 1")
    );
    assert_eq!(sent(&http).len(), 2);
}

#[tokio::test]
async fn its_category_is_set_alone_and_put_back_to_its_own_where_it_held_none() {
    let (droppedneedle, http, _kept) = answering(vec![
        (Method::Get, SABNZBD, json(SABNZBD_HELD)),
        (Method::Put, SABNZBD, json(SABNZBD_HELD)),
    ]);
    assert!(droppedneedle
        .set_client_field("sabnzbd", "musicCategory", Some("songs"))
        .await
        .is_ok());
    assert_eq!(
        posted(&http, Method::Put, SABNZBD),
        Some(json!({
            "url": "http://sabnzbd:8080",
            "api_key": "********",
            "category": "songs",
            "downloads_mount": "/sabnzbd-downloads",
            "enabled": true,
            "priority": 1,
        }))
    );
    let (droppedneedle, http, _kept) = answering(vec![
        (Method::Get, NZBGET, json(NZBGET_HELD)),
        (Method::Put, NZBGET, json(NZBGET_HELD)),
    ]);
    assert!(droppedneedle
        .set_client_field("nzbget", "category", None)
        .await
        .is_ok());
    assert_eq!(
        posted(&http, Method::Put, NZBGET).and_then(|put| put.get("category").cloned()),
        Some(json!(""))
    );
    let (droppedneedle, http, _kept) = answering(vec![
        (Method::Get, SABNZBD, json(SABNZBD_HELD)),
        (Method::Put, SABNZBD, json(SABNZBD_HELD)),
    ]);
    assert!(droppedneedle
        .set_client_field("sabnzbd", "category", None)
        .await
        .is_ok());
    assert_eq!(
        posted(&http, Method::Put, SABNZBD).and_then(|put| put.get("category").cloned()),
        Some(json!("*"))
    );
}

#[tokio::test]
async fn no_other_field_and_no_client_it_does_not_hold_is_set() {
    let (droppedneedle, http, _kept) = answering(vec![(Method::Get, SABNZBD, json(SABNZBD_UNSET))]);
    assert_eq!(
        unsupported_for(
            droppedneedle
                .set_client_field("sabnzbd", "host", None)
                .await
        )
        .as_deref(),
        Some("DroppedNeedle sets only the category of a download client, not its host")
    );
    assert_eq!(
        refusal(droppedneedle.set_client_field("0", "category", None).await).as_deref(),
        Some("DroppedNeedle holds no download client called 0")
    );
    assert!(http.requests().is_empty());
    assert_eq!(
        refusal(
            droppedneedle
                .set_client_field("sabnzbd", "category", Some("music"))
                .await
        )
        .as_deref(),
        Some("DroppedNeedle holds no SABnzbd to set the category of")
    );
    assert_eq!(sent(&http), [format!("Get {SABNZBD}")]);
}

#[tokio::test]
async fn forgetting_a_client_empties_its_slot_and_one_it_never_held_is_already_gone() {
    let (droppedneedle, http, _kept) = answering(vec![
        (Method::Get, NZBGET, json(NZBGET_HELD)),
        (Method::Put, NZBGET, json(NZBGET_UNSET)),
    ]);
    assert!(droppedneedle.forget_download_client("nzbget").await.is_ok());
    assert_eq!(
        posted(&http, Method::Put, NZBGET),
        Some(json!({
            "url": "",
            "username": "nzbget",
            "password": "",
            "category": "",
            "downloads_mount": "/nzbget-downloads",
            "enabled": false,
        }))
    );
    assert!(droppedneedle.forget_download_client("0").await.is_ok());
    assert_eq!(sent(&http).len(), 2);
}

#[tokio::test]
async fn each_held_client_is_tested_as_it_is_held_and_says_why_it_failed() {
    let (droppedneedle, http, _kept) = answering(vec![
        (
            Method::Post,
            SABNZBD_TEST,
            json(r#"{"valid":true,"message":"SABnzbd 4.5.1","categories":["*"]}"#),
        ),
        (
            Method::Post,
            NZBGET_TEST,
            json(
                r#"{"valid":false,"message":" refused at https://lemonfiber:secret@nzbget.example ","categories":[]}"#,
            ),
        ),
        (Method::Get, SABNZBD, json(SABNZBD_HELD)),
        (Method::Get, NZBGET, json(NZBGET_HELD)),
    ]);
    let probes = droppedneedle.test_download_clients().await.ok();
    assert_eq!(
        probes.as_ref().map(|probes| probes
            .iter()
            .map(|probe| (probe.id.as_str(), probe.reachable))
            .collect::<Vec<_>>()),
        Some(vec![("sabnzbd", true), ("nzbget", false)])
    );
    let detail = probes
        .and_then(|probes| probes.into_iter().nth(1))
        .and_then(|probe| probe.detail)
        .unwrap_or_default();
    assert!(detail.starts_with("refused at"));
    assert!(!detail.contains("secret"));
    assert_eq!(
        posted(&http, Method::Post, SABNZBD_TEST).and_then(|body| body.get("api_key").cloned()),
        Some(json!("********"))
    );
    assert_eq!(
        sent(&http),
        [
            format!("Get {SABNZBD}"),
            format!("Post {SABNZBD_TEST}"),
            format!("Get {NZBGET}"),
            format!("Post {NZBGET_TEST}"),
        ]
    );
}

#[tokio::test]
async fn a_failed_test_that_says_nothing_carries_no_detail_and_no_client_is_no_test() {
    let (droppedneedle, _, _kept) = answering(vec![
        (
            Method::Post,
            SABNZBD_TEST,
            json(r#"{"valid":false,"message":" ","categories":[]}"#),
        ),
        (Method::Get, SABNZBD, json(SABNZBD_HELD)),
        (Method::Get, NZBGET, json(NZBGET_UNSET)),
    ]);
    assert_eq!(
        droppedneedle.test_download_clients().await.ok(),
        Some(vec![ClientProbe {
            id: "sabnzbd".to_owned(),
            reachable: false,
            detail: None,
        }])
    );
    let (droppedneedle, http, _kept) = answering(vec![
        (Method::Get, SABNZBD, json(SABNZBD_UNSET)),
        (Method::Get, NZBGET, json(NZBGET_UNSET)),
    ]);
    assert_eq!(
        droppedneedle.test_download_clients().await.ok(),
        Some(Vec::new())
    );
    assert_eq!(sent(&http).len(), 2);
}
