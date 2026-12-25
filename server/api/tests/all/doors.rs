use axkit::axum::http::StatusCode;
use serde_json::json;

use crate::browser::{Browser, raff, person};

/// These work without a login. A new line here needs a very good reason.
const OPEN: [&str; 11] = [
    "GET /api/start",
    "POST /api/setup",
    "POST /api/invited",
    "POST /api/invited/who",
    "POST /api/login",
    "POST /api/login/code",
    "POST /api/login/passkey",
    "POST /api/login/passkey/ask",
    "POST /api/logout",
    "POST /api/sso/{id}/start",
    "GET /api/sso/callback",
];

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
            if OPEN.contains(&address.as_str()) {
                continue;
            }
            let path = path.replace("{id}", "00000000-0000-0000-0000-000000000000");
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
