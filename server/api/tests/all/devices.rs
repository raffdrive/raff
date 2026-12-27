use std::net::IpAddr;

use axkit::axum::body::Body;
use axkit::axum::http::StatusCode;
use raff_db::testing::run;
use serde_json::{Value, json};

use crate::browser::{Browser, raff, person};

async fn is_in(browser: &mut Browser) -> bool {
    browser.get("/api/devices").await.0 == StatusCode::OK
}

fn id_of(devices: &Value, current: bool) -> String {
    let mut devices = devices.as_array().unwrap().iter();
    devices.find(|d| d["current"] == current).unwrap()["id"].as_str().unwrap().into()
}

#[tokio::test]
async fn a_device_that_was_logged_out_is_out_with_its_next_request() {
    let (raff, db) = raff().await;
    let sam = person(&db, "sam").await;
    let (mut laptop, mut phone) =
        (Browser::logged_in(&raff, &db, sam).await, Browser::logged_in(&raff, &db, sam).await);

    let (_, devices) = laptop.get("/api/devices").await;
    assert_eq!(devices.as_array().unwrap().len(), 2);
    assert_eq!(devices[0]["name"], "Firefox on Windows");
    let path = format!("/api/devices/{}", id_of(&devices, false));
    assert_eq!(laptop.send("DELETE", &path, Value::Null).await.0, StatusCode::NO_CONTENT);

    assert!(!is_in(&mut phone).await);
    assert!(is_in(&mut laptop).await);
}

#[tokio::test]
async fn nobody_can_log_out_the_device_of_somebody_else() {
    let (raff, db) = raff().await;
    let mut sam = Browser::logged_in(&raff, &db, person(&db, "sam").await).await;
    let mut eve = Browser::logged_in(&raff, &db, person(&db, "eve").await).await;

    let (_, devices) = sam.get("/api/devices").await;
    let path = format!("/api/devices/{}", id_of(&devices, true));
    assert_eq!(eve.send("DELETE", &path, Value::Null).await.0, StatusCode::NOT_FOUND);
    assert_eq!(eve.send("DELETE", "/api/devices", Value::Null).await.0, StatusCode::NO_CONTENT);
    assert!(is_in(&mut sam).await);
}

#[tokio::test]
async fn logging_out() {
    let (raff, db) = raff().await;
    let sam = person(&db, "sam").await;
    let mut laptop = Browser::logged_in(&raff, &db, sam).await;
    let mut phone = Browser::logged_in(&raff, &db, sam).await;
    let mut tablet = Browser::logged_in(&raff, &db, sam).await;

    laptop.send("DELETE", "/api/devices", Value::Null).await;
    assert!(is_in(&mut laptop).await && !is_in(&mut phone).await && !is_in(&mut tablet).await);

    // The old cookie is worthless afterwards, even if somebody kept a copy.
    let copy = laptop.cookies.clone();
    let (_, headers, _) = laptop.ask("POST", "/api/logout", &[], Body::empty()).await;
    assert_eq!(headers["clear-site-data"], "\"cache\"");
    assert!(laptop.cookies.is_empty());
    laptop.cookies = copy;
    assert!(!is_in(&mut laptop).await);
}

#[tokio::test]
async fn another_website_can_do_nothing() {
    let (raff, db) = raff().await;
    let mut sam = Browser::logged_in(&raff, &db, person(&db, "sam").await).await;
    sam.sent_from = Some("https://other.example.com");
    assert_eq!(sam.send("POST", "/api/logout", Value::Null).await.0, StatusCode::FORBIDDEN);
    assert!(is_in(&mut sam).await);

    // A cookie that a website next door can set does not count.
    let key = sam.cookies.remove("__Host-raff").unwrap();
    sam.cookies.insert("raff".into(), key);
    assert!(!is_in(&mut sam).await);
}

#[tokio::test]
async fn a_login_ends_by_itself_only_without_use() {
    let (raff, db) = raff().await;
    let sam = person(&db, "sam").await;
    let mut laptop = Browser::logged_in(&raff, &db, sam).await;

    // Used every 59 days, for a year.
    for _ in 0..6 {
        run(&db, "update sessions set last_used_at = now() - interval '59 days', ends_at = now() + interval '1 day'").await;
        assert!(is_in(&mut laptop).await);
    }
    run(&db, "update sessions set last_used_at = now() - interval '61 days', ends_at = now() - interval '1 day'").await;
    assert!(!is_in(&mut laptop).await);
}

#[tokio::test]
async fn a_person_who_is_switched_off_is_out_at_once() {
    let (raff, db) = raff().await;
    let mut sam = Browser::logged_in(&raff, &db, person(&db, "sam").await).await;
    run(&db, "update people set disabled_at = now()").await;
    assert!(!is_in(&mut sam).await);
}

#[tokio::test]
async fn the_address_behind_a_proxy_is_only_believed_in_our_own_network() {
    let (raff, db) = raff().await;
    let mut sam = Browser::logged_in(&raff, &db, person(&db, "sam").await).await;
    let cases = [
        ("172.18.0.2", "198.51.100.4", "198.51.100.4"),
        ("127.0.0.1", "6.6.6.6, 198.51.100.4", "198.51.100.4"),
        ("::ffff:10.0.0.1", "2001:db8::5", "2001:db8::5"),
        ("203.0.113.7", "6.6.6.6", "203.0.113.7"),
        ("172.18.0.2", "nonsense", "172.18.0.2"),
        ("172.18.0.2", "\u{ff}, 198.51.100.4", "198.51.100.4"),
    ];
    for (peer, header, expected) in cases {
        run(&db, "update sessions set last_used_at = now() - interval '2 hours'").await;
        sam.peer = peer.parse::<IpAddr>().unwrap();
        sam.forwarded_for = Some(header);
        let (_, devices) = sam.get("/api/devices").await;
        assert_eq!(devices[0]["lastIp"], json!(expected), "{peer} says {header}");
    }
}
