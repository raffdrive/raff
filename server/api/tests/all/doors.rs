use axkit::axum::http::StatusCode;

use crate::browser::{Browser, raff};

/// These work without a login. A new line here needs a very good reason.
const OPEN: [&str; 4] =
    ["GET /api/start", "POST /api/setup", "POST /api/login", "POST /api/logout"];

/// Goes through the description of the API, so a forgotten login on a new address is noticed.
#[tokio::test]
async fn every_address_is_closed_without_a_login() {
    let (raff, _db) = raff().await;
    let mut stranger = Browser::new(&raff);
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
            let (status, _) =
                stranger.send(&method.to_uppercase(), &path, serde_json::json!({})).await;
            assert_eq!(status, StatusCode::UNAUTHORIZED, "{address}");
        }
    }
}
