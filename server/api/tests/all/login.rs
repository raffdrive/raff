use std::net::Ipv6Addr;
use std::time::Duration;

use axkit::axum::http::StatusCode;
use serde_json::{Value, json};
use tokio::{task::JoinSet, time::sleep};

use crate::browser::{Browser, CODE, PASSWORD, raff, owner, sam};

async fn log_in(browser: &mut Browser, email: &str, password: &str) -> (StatusCode, Value) {
    browser.send("POST", "/api/login", json!({ "email": email, "password": password })).await
}

async fn me(browser: &mut Browser) -> Value {
    browser.get("/api/start").await.1["me"]["name"].clone()
}

#[tokio::test(flavor = "multi_thread")]
async fn the_first_person_needs_the_code_and_is_the_only_one() {
    let (raff, _db) = raff().await;
    let mut owner = Browser::new(&raff);
    let new = json!({
        "api": 1, "isSetUp": false, "me": null, "sso": [], "onlySso": false, "scansFiles": false
    });
    assert_eq!(owner.get("/api/start").await.1, new);
    let (status, _) = owner.send("POST", "/api/setup", sam("12345-abcdf")).await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // Typed without the dash. And two at the same moment: only one of them wins.
    let mut other = Browser::new(&raff);
    let (one, two) = tokio::join!(
        owner.send("POST", "/api/setup", sam("12345 ABCDE")),
        other.send("POST", "/api/setup", sam(CODE)),
    );
    let mut answers = [one.0, two.0];
    answers.sort();
    assert_eq!(answers, [StatusCode::OK, StatusCode::CONFLICT]);

    let mut late = Browser::new(&raff);
    assert_eq!(late.get("/api/start").await.1["isSetUp"], true);
    assert_eq!(late.send("POST", "/api/setup", sam(CODE)).await.0, StatusCode::CONFLICT);
}

#[tokio::test]
async fn setup_refuses_what_would_not_work_later() {
    let (raff, _db) = raff().await;
    let mut owner = Browser::new(&raff);
    for (field, value) in [("password", "short"), ("email", "sam"), ("name", " ")] {
        let mut setup = sam(CODE);
        setup[field] = value.into();
        let (status, _) = owner.send("POST", "/api/setup", setup).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{field}");
    }
}

#[tokio::test]
async fn logging_in() {
    let (raff, _db) = raff().await;
    Browser::new(&raff).send("POST", "/api/setup", sam(CODE)).await;

    let mut browser = Browser::new(&raff);
    let wrong_password = log_in(&mut browser, "sam@example.com", "wrong password").await;
    let nobody = log_in(&mut browser, "nobody@example.com", PASSWORD).await;
    assert_eq!(wrong_password.0, StatusCode::FORBIDDEN);
    assert_eq!(wrong_password, nobody, "a stranger must not learn which emails exist");
    assert_eq!(me(&mut browser).await, Value::Null);

    assert_eq!(log_in(&mut browser, " sam@EXAMPLE.com ", PASSWORD).await.0, StatusCode::OK);
    assert_eq!(me(&mut browser).await, "Sam");

    // Logging in again in the same browser does not leave the old login behind.
    log_in(&mut browser, "sam@example.com", PASSWORD).await;
    assert_eq!(browser.get("/api/devices").await.1.as_array().unwrap().len(), 2);
}

#[tokio::test]
async fn the_cookie_is_safe_with_https_and_still_works_without() {
    let (raff, _db) = raff().await;
    let mut browser = Browser::new(&raff);
    browser.send("POST", "/api/setup", sam(CODE)).await;
    assert!(browser.last_cookie.starts_with("__Host-raff="));
    assert!(browser.last_cookie.contains("; Secure"));

    let mut at_home = Browser::new(&raff);
    at_home.origin = "http://192.168.1.5:8480";
    log_in(&mut at_home, "sam@example.com", PASSWORD).await;
    assert!(at_home.last_cookie.starts_with("raff="));
    assert!(!at_home.last_cookie.contains("Secure"));
    assert_eq!(me(&mut at_home).await, "Sam");

    for cookie in [browser.last_cookie, at_home.last_cookie] {
        assert!(cookie.contains("; HttpOnly; SameSite=Lax") && cookie.contains("; Path=/"));
    }
}

#[tokio::test]
async fn many_tries_are_slowed_down_but_nobody_else_is_locked_out() {
    let (raff, _db) = raff().await;
    Browser::new(&raff).send("POST", "/api/setup", sam(CODE)).await;

    let mut thief = Browser::new(&raff);
    for _ in 0..10 {
        let (status, _) = log_in(&mut thief, "sam@example.com", "a wrong password").await;
        assert_eq!(status, StatusCode::FORBIDDEN);
    }
    let (status, _) = log_in(&mut thief, "SAM@example.com", PASSWORD).await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);

    let mut owner = Browser::new(&raff);
    owner.peer = [198, 51, 100, 9].into();
    assert_eq!(log_in(&mut owner, "sam@example.com", PASSWORD).await.0, StatusCode::OK);

    // All networks of one IPv6 connection are one address.
    for (net, expected) in [(1, StatusCode::FORBIDDEN), (2, StatusCode::TOO_MANY_REQUESTS)] {
        thief.peer = Ipv6Addr::new(0x2001, 0xdb8, 0, net, 0, 0, 0, 1).into();
        for _ in 0..10 {
            let (status, _) = log_in(&mut thief, "sam@example.com", "a wrong password").await;
            assert_eq!(status, expected);
        }
    }
}

/// Checking a password takes a moment, and the thief sends theirs right before it changes.
#[tokio::test(flavor = "multi_thread")]
async fn a_login_with_the_old_password_does_not_survive_its_change() {
    let (raff, _db) = raff().await;
    let mut sam = owner(&raff).await;
    let (mut old, mut new) = (PASSWORD, "a whole new password");
    for round in 0..8 {
        let mut thieves = JoinSet::new();
        for number in 0..6 {
            let mut thief = Browser::new(&raff);
            thief.peer = [198, 51, round, number].into();
            thieves.spawn(async move {
                sleep(Duration::from_millis(12 * u64::from(number))).await;
                log_in(&mut thief, "sam@example.com", old).await;
                thief
            });
        }
        sam.peer = [203, 0, 113, round].into();
        let change = json!({ "old": old, "new": new });
        let (status, _) = sam.send("PUT", "/api/me/password", change).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        for mut thief in thieves.join_all().await {
            assert_eq!(me(&mut thief).await, Value::Null, "round {round}");
        }
        (old, new) = (new, old);
    }
}

#[tokio::test]
async fn a_new_password_logs_out_all_other_devices() {
    let (raff, _db) = raff().await;
    let (mut laptop, mut phone) = (Browser::new(&raff), Browser::new(&raff));
    laptop.send("POST", "/api/setup", sam(CODE)).await;
    log_in(&mut phone, "sam@example.com", PASSWORD).await;

    let change = |old: &str| json!({ "old": old, "new": "a completely new one" });
    let (status, _) = laptop.send("PUT", "/api/me/password", change("not it")).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = laptop.send("PUT", "/api/me/password", change(PASSWORD)).await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    assert_eq!(me(&mut laptop).await, "Sam");
    assert_eq!(me(&mut phone).await, Value::Null);
    let (status, _) = log_in(&mut phone, "sam@example.com", PASSWORD).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = log_in(&mut phone, "sam@example.com", "a completely new one").await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test(flavor = "multi_thread")]
async fn of_two_password_changes_at_once_only_one_works() {
    let (raff, _db) = raff().await;
    let (mut owner, mut thief) = (Browser::new(&raff), Browser::new(&raff));
    owner.send("POST", "/api/setup", sam(CODE)).await;
    log_in(&mut thief, "sam@example.com", PASSWORD).await;

    let (one, two) = tokio::join!(
        owner.send("PUT", "/api/me/password", json!({ "old": PASSWORD, "new": "from the owner" })),
        thief.send("PUT", "/api/me/password", json!({ "old": PASSWORD, "new": "from the thief" })),
    );
    // How far the slower one gets decides what it hears. It never hears a yes.
    let (slower, new) = match one.0 {
        StatusCode::NO_CONTENT => (two.0, "from the owner"),
        slower => (slower, "from the thief"),
    };
    assert!([one.0, two.0].contains(&StatusCode::NO_CONTENT));
    assert!(slower.is_client_error(), "{slower}");
    let mut phone = Browser::new(&raff);
    assert_eq!(log_in(&mut phone, "sam@example.com", new).await.0, StatusCode::OK);
}

#[tokio::test]
async fn strange_input_is_refused_and_never_an_error_of_the_server() {
    let (raff, _db) = raff().await;
    let mut browser = Browser::new(&raff);
    for (email, password) in [("a\0b@c", "x"), ("", ""), ("a@b", &"x".repeat(100_000))] {
        assert_eq!(log_in(&mut browser, email, password).await.0, StatusCode::FORBIDDEN);
    }
    let mut setup = sam(CODE);
    setup["name"] = "Sam\0".into();
    let (status, _) = browser.send("POST", "/api/setup", setup).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}
