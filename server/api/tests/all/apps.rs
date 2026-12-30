use axkit::axum::Router;
use axkit::axum::body::Body;
use axkit::axum::http::StatusCode;
use base64::{Engine, prelude::BASE64_URL_SAFE_NO_PAD};
use raff_core::key;
use raff_db::testing::run;
use serde_json::{Value, json};

use crate::browser::{Browser, person, raff};

const SECRET: &str = "only the app knows this";

async fn let_in(browser: &mut Browser, name: &str) -> String {
    let secret = BASE64_URL_SAFE_NO_PAD.encode(key::fingerprint(SECRET));
    let (status, body) =
        browser.send("POST", "/api/app/let-in", json!({ "secret": secret, "name": name })).await;
    assert_eq!(status, StatusCode::OK);
    body["code"].as_str().unwrap().into()
}

async fn come_in(raff: &Router, code: &str, secret: &str) -> (StatusCode, Value) {
    let ask = json!({ "code": code, "secret": secret });
    Browser::new(raff).send("POST", "/api/app/login", ask).await
}

/// The app has no cookies, only its key.
async fn with_key(raff: &Router, key: &str, method: &str, path: &str) -> (StatusCode, Value) {
    let key = format!("Bearer {key}");
    let headers = [("authorization", key.as_str())];
    let answer = Browser::new(raff).ask(method, path, &headers, Body::empty()).await;
    (answer.0, serde_json::from_slice(&answer.2).unwrap_or(Value::Null))
}

#[tokio::test]
async fn a_browser_lets_the_app_in_and_both_stay() {
    let (raff, db) = raff().await;
    let mut chrome = Browser::logged_in(&raff, &db, person(&db, "sam").await).await;
    let code = let_in(&mut chrome, " Sam's\nphone ").await;
    let (status, answer) = come_in(&raff, &code, SECRET).await;
    assert_eq!(status, StatusCode::OK);
    let key = answer["key"].as_str().unwrap();

    let (_, start) = with_key(&raff, key, "GET", "/api/start").await;
    assert_eq!(start["me"]["name"], "sam");
    let (_, devices) = with_key(&raff, key, "GET", "/api/devices").await;
    let phone = devices.as_array().unwrap().iter().find(|it| it["current"] == true).unwrap();
    assert_eq!(phone["name"], "Sam'sphone");
    assert_eq!((&phone["kind"], &phone["method"]), (&json!("android"), &json!("password")));

    // What protects the account stays in the browser.
    let (status, _) = with_key(&raff, key, "DELETE", "/api/me/codes").await;
    assert_eq!(status, StatusCode::PRECONDITION_REQUIRED);

    assert_eq!(with_key(&raff, key, "POST", "/api/logout").await.0, StatusCode::OK);
    assert_eq!(with_key(&raff, key, "GET", "/api/devices").await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(chrome.get("/api/devices").await.0, StatusCode::OK);
}

#[tokio::test]
async fn an_iphone_is_listed_as_one() {
    let (raff, db) = raff().await;
    let mut chrome = Browser::logged_in(&raff, &db, person(&db, "sam").await).await;
    let code = let_in(&mut chrome, "").await;
    let ask = Body::from(json!({ "code": code, "secret": SECRET }).to_string());
    let headers =
        [("user-agent", "Raff/1.0 (iPhone; iOS 18)"), ("content-type", "application/json")];
    let answer = Browser::new(&raff).ask("POST", "/api/app/login", &headers, ask).await;
    assert_eq!(answer.0, StatusCode::OK);
    let (_, devices) = chrome.get("/api/devices").await;
    let kinds: Vec<_> = devices.as_array().unwrap().iter().map(|it| it["kind"].clone()).collect();
    assert!(kinds.contains(&json!("iphone")), "{kinds:?}");
}

#[tokio::test]
async fn a_code_works_once_and_only_for_the_app_that_asked() {
    let (raff, db) = raff().await;
    let mut chrome = Browser::logged_in(&raff, &db, person(&db, "sam").await).await;

    // Another app caught the code. It gets nothing, and the code is gone.
    let code = let_in(&mut chrome, "phone").await;
    assert_eq!(come_in(&raff, &code, "a guess").await.0, StatusCode::CONFLICT);
    assert_eq!(come_in(&raff, &code, SECRET).await.0, StatusCode::CONFLICT);

    // Two at the same moment.
    let code = let_in(&mut chrome, "phone").await;
    let (one, two) = tokio::join!(come_in(&raff, &code, SECRET), come_in(&raff, &code, SECRET));
    let mut answers = [one.0, two.0];
    answers.sort();
    assert_eq!(answers, [StatusCode::OK, StatusCode::CONFLICT]);

    // Later than ten minutes.
    let code = let_in(&mut chrome, "phone").await;
    run(&db, "update login_steps set expires_at = now()").await;
    assert_eq!(come_in(&raff, &code, SECRET).await.0, StatusCode::CONFLICT);

    let nonsense = json!({ "secret": "short", "name": "phone" });
    let (status, _) = chrome.send("POST", "/api/app/let-in", nonsense).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn whoever_was_logged_out_lets_nobody_in() {
    let (raff, db) = raff().await;
    let sam = person(&db, "sam").await;
    let mut chrome = Browser::logged_in(&raff, &db, sam).await;
    let code = let_in(&mut chrome, "phone").await;
    chrome.send("POST", "/api/logout", Value::Null).await;
    assert_eq!(come_in(&raff, &code, SECRET).await.0, StatusCode::CONFLICT);

    let mut chrome = Browser::logged_in(&raff, &db, sam).await;
    let code = let_in(&mut chrome, "phone").await;
    run(&db, "update people set disabled_at = now()").await;
    assert_eq!(come_in(&raff, &code, SECRET).await.0, StatusCode::CONFLICT);
}

#[tokio::test]
async fn the_browser_proves_for_the_app_who_it_is() {
    let (raff, db) = raff().await;
    let sam = person(&db, "sam").await;
    let mut chrome = Browser::logged_in(&raff, &db, sam).await;
    let code = let_in(&mut chrome, "phone").await;
    let key = come_in(&raff, &code, SECRET).await.1["key"].as_str().unwrap().to_owned();
    let secret = json!({ "secret": BASE64_URL_SAFE_NO_PAD.encode(key::fingerprint(SECRET)) });
    let proved = async |key: &str, code: &str, secret: &str| {
        let body = Body::from(json!({ "code": code, "secret": secret }).to_string());
        let key = format!("Bearer {key}");
        let headers = [("authorization", key.as_str()), ("content-type", "application/json")];
        Browser::new(&raff).ask("POST", "/api/app/proved", &headers, body).await.0
    };

    // The code of a login proves nothing.
    let login = let_in(&mut chrome, "phone").await;
    assert_eq!(proved(&key, &login, SECRET).await, StatusCode::CONFLICT);
    let code = chrome.send("POST", "/api/app/prove", secret.clone()).await.1;
    let code = code["code"].as_str().unwrap().to_owned();
    // And the proof of the browser lets nobody in.
    assert_eq!(come_in(&raff, &code, SECRET).await.0, StatusCode::CONFLICT);

    let code = async |browser: &mut Browser| {
        let (status, body) = browser.send("POST", "/api/app/prove", secret.clone()).await;
        assert_eq!(status, StatusCode::OK);
        body["code"].as_str().unwrap().to_owned()
    };
    let caught = code(&mut chrome).await;
    assert_eq!(proved(&key, &caught, "a guess").await, StatusCode::CONFLICT);
    let mut other = Browser::logged_in(&raff, &db, person(&db, "leo").await).await;
    let others = code(&mut other).await;
    assert_eq!(proved(&key, &others, SECRET).await, StatusCode::FORBIDDEN);
    let (status, _) = with_key(&raff, &key, "DELETE", "/api/me/codes").await;
    assert_eq!(status, StatusCode::PRECONDITION_REQUIRED);

    let mine = code(&mut chrome).await;
    assert_eq!(proved(&key, &mine, SECRET).await, StatusCode::NO_CONTENT);
    let (status, _) = with_key(&raff, &key, "DELETE", "/api/me/codes").await;
    assert_eq!(status, StatusCode::NO_CONTENT);

    // The proof is as old as in the browser, so nobody makes it younger by going around in circles.
    run(&db, "update sessions set confirmed_at = now() - interval '9 minutes'").await;
    let old = code(&mut chrome).await;
    run(&db, "update sessions set confirmed_at = now() - interval '11 minutes'").await;
    assert_eq!(proved(&key, &old, SECRET).await, StatusCode::NO_CONTENT);
    let (status, _) = with_key(&raff, &key, "DELETE", "/api/me/codes").await;
    assert_eq!(status, StatusCode::PRECONDITION_REQUIRED);
    // And a browser that is logged out proves nothing any more.
    run(&db, "update sessions set confirmed_at = now()").await;
    let gone = code(&mut chrome).await;
    run(&db, "update sessions set ends_at = now() where kind = 'web'").await;
    assert_eq!(proved(&key, &gone, SECRET).await, StatusCode::CONFLICT);
    run(&db, "update sessions set ends_at = now() + interval '1 day'").await;

    // A browser where somebody only happens to be logged in is not enough.
    run(&db, "update sessions set confirmed_at = now() - interval '1 hour'").await;
    let (status, _) = chrome.send("POST", "/api/app/prove", secret.clone()).await;
    assert_eq!(status, StatusCode::PRECONDITION_REQUIRED);
}

#[tokio::test]
async fn an_unknown_key_opens_nothing() {
    let (raff, db) = raff().await;
    let mut sam = Browser::logged_in(&raff, &db, person(&db, "sam").await).await;
    for header in ["Bearer nonsense", "Basic c2FtOnNhbQ==", ""] {
        // Even next to a good cookie: whoever shows a key means that one.
        let headers = [("authorization", header)];
        let (status, ..) = sam.ask("GET", "/api/devices", &headers, Body::empty()).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{header}");
    }
}

#[tokio::test]
async fn an_app_that_is_too_old_hears_it() {
    let (raff, _db) = raff().await;
    let status = async |app: &str| {
        let headers = [("raff-app", app)];
        let answer = Browser::new(&raff).ask("GET", "/api/start", &headers, Body::empty()).await;
        (answer.0, String::from_utf8(answer.2.to_vec()).unwrap())
    };
    let (old, says) = status("0").await;
    assert_eq!(old, StatusCode::UPGRADE_REQUIRED);
    assert!(says.contains("update the app"), "{says}");
    // A newer one decides for itself whether this server is enough.
    let (new, start) = status("9999").await;
    assert_eq!(new, StatusCode::OK);
    assert!(serde_json::from_str::<Value>(&start).unwrap()["api"].as_u64() > Some(0));
}
