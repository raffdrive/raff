use axkit::axum::http::StatusCode;
use serde_json::json;

use crate::browser::{Browser, raff, person};

/// These work without a login. A new line here needs a very good reason.
const OPEN: [&str; 25] = [
    "GET /api/start",
    "POST /api/setup",
    "POST /api/invited",
    "POST /api/invited/who",
    "POST /api/login",
    "POST /api/login/code",
    "POST /api/login/passkey",
    "POST /api/login/passkey/ask",
    "POST /api/logout",
    // Wants the code that somebody who is logged in just got.
    "POST /api/app/login",
    "POST /api/sso/{id}/start",
    "GET /api/sso/callback",
    // Every page can break. Only a few of these are written down.
    "POST /api/broken",
    // For a public link. All but the first want the cookie that the first one gives.
    "POST /api/links/open",
    "GET /api/links/{link}/folders/{id}",
    "POST /api/links/{link}/zip",
    "GET /api/links/{link}/files/{id}/content",
    "GET /api/links/{link}/files/{id}/film",
    "GET /api/links/{link}/files/{id}/picture",
    "GET /api/links/{link}/files/{id}/scenes",
    "GET /api/links/{link}/files/{id}/pdf",
    "GET /api/links/{link}/files/{id}/table",
    "GET /api/links/{link}/files/{id}/inside",
    "GET /api/links/{link}/files/{id}/inside/files/{entry}/content",
    "POST /api/links/{link}/files/{id}/inside/zip",
];

const NOBODY: &str = "00000000-0000-0000-0000-000000000000";

/// Goes through the description of the API, so a forgotten login on a new address is noticed.
#[tokio::test]
async fn every_address_is_closed_without_a_login() {
    let (raff, db) = raff().await;
    let mut stranger = Browser::new(&raff);
    let mut ida = Browser::logged_in(&raff, &db, person(&db, "ida").await).await;
    let (_, api) = stranger.get("/api/openapi.json").await;
    let addresses = api["paths"].as_object().unwrap();
    assert!(addresses.len() >= 3, "the description is empty");
    for (path, methods) in addresses {
        for method in methods.as_object().unwrap().keys() {
            let address = format!("{} {path}", method.to_uppercase());
            let path = path.replace("{id}", NOBODY).replace("{link}", NOBODY);
            if path.starts_with(&format!("/api/links/{NOBODY}")) {
                let (status, _) = stranger.send(&method.to_uppercase(), &path, json!({})).await;
                assert_eq!(status, StatusCode::NOT_FOUND, "{address}");
            }
            if OPEN.contains(&address.as_str()) {
                continue;
            }
            let method = method.to_uppercase();
            let (status, _) = stranger.send(&method, &path, json!({})).await;
            assert_eq!(status, StatusCode::UNAUTHORIZED, "{address}");
            if path.starts_with("/api/admin/") {
                let (status, _) = ida.send(&method, &path, json!({})).await;
                assert_eq!(
                    status,
                    StatusCode::FORBIDDEN,
                    "{address}, for somebody who is no admin"
                );
            }
        }
    }
}

#[tokio::test]
async fn a_few_broken_pages_are_written_down() {
    let mut stranger = Browser::new(&raff().await.0);
    let mut tell = async |why: &str| {
        stranger.send("POST", "/api/broken", json!({ "page": "/", "why": why })).await.0
    };
    assert_eq!(tell(&"x".repeat(5000)).await, StatusCode::PAYLOAD_TOO_LARGE);
    for _ in 0..20 {
        assert_eq!(tell("it is broken\nERROR not a line of its own").await, StatusCode::NO_CONTENT);
    }
    assert_eq!(tell("again").await, StatusCode::TOO_MANY_REQUESTS);
}
