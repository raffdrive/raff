use std::time::Duration;

use axkit::axum::http::StatusCode;
use raff_db::testing::run;
use raff_db::{codes, people};
use serde_json::{Value, json};
use tokio::time::sleep;
use totp_rs::{Builder, Secret};
use uuid::Uuid;

use crate::browser::{Browser, PASSWORD, owner, person, raff};

/// What the app on the phone shows. `later` counts half minutes from now.
pub fn app(secret: &str, later: u64) -> String {
    let secret = Secret::try_from_base32(secret).unwrap();
    let app = Builder::new().with_secret(secret).with_account_name("sam").build().unwrap();
    let now = time::OffsetDateTime::now_utc().unix_timestamp() as u64;
    app.generate(now + 30 * later).to_string()
}

/// Sam turns the codes on. Gives the secret, the code that is used now, and the recovery codes.
pub async fn turn_on(owner: &mut Browser) -> (String, String, Vec<String>) {
    let (_, new) = owner.send("POST", "/api/me/codes/new", Value::Null).await;
    let secret = new["secret"].as_str().unwrap().to_owned();
    let code = app(&secret, 0);
    let on = json!({ "secret": secret, "code": code });
    let (status, answer) = owner.send("PUT", "/api/me/codes", on).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    (secret, code, serde_json::from_value(answer["recoveryCodes"].clone()).unwrap())
}

async fn password(browser: &mut Browser) -> Value {
    let login = json!({ "email": "sam@example.com", "password": PASSWORD });
    let (status, answer) = browser.send("POST", "/api/login", login).await;
    assert_eq!(status, StatusCode::OK);
    answer
}

async fn code(browser: &mut Browser, code: &str) -> StatusCode {
    browser.send("POST", "/api/login/code", json!({ "code": code })).await.0
}

async fn id(browser: &mut Browser) -> Uuid {
    browser.get("/api/start").await.1["me"]["id"].as_str().unwrap().parse().unwrap()
}

async fn is_in(browser: &mut Browser) -> bool {
    browser.get("/api/devices").await.0 == StatusCode::OK
}

#[tokio::test]
async fn the_password_alone_is_not_enough() {
    let (raff, _db) = raff().await;
    let mut owner = owner(&raff).await;
    let (secret, used, _) = turn_on(&mut owner).await;

    let mut phone = Browser::new(&raff);
    assert_eq!(password(&mut phone).await, json!({ "needsCode": true }));
    assert!(!is_in(&mut phone).await);
    assert_eq!(code(&mut phone, "000000").await, StatusCode::FORBIDDEN);
    assert_eq!(code(&mut phone, &used).await, StatusCode::FORBIDDEN, "used to turn it on");
    let next = app(&secret, 1);
    let (left, right) = next.split_at(3);
    let next = format!("{left} {right}"); // how some apps show it
    assert_eq!(code(&mut phone, &next).await, StatusCode::OK);
    assert!(is_in(&mut phone).await);

    // Somebody who saw both on the screen comes a moment later.
    let mut thief = Browser::new(&raff);
    password(&mut thief).await;
    assert_eq!(code(&mut thief, &next).await, StatusCode::FORBIDDEN);
    assert!(!is_in(&mut thief).await);
}

#[tokio::test]
async fn a_recovery_code_works_once() {
    let (raff, db) = raff().await;
    let mut owner = owner(&raff).await;
    let (_, _, recovery) = turn_on(&mut owner).await;
    assert_eq!(recovery.len(), 10);

    let mut phone = Browser::new(&raff);
    password(&mut phone).await;
    assert_eq!(code(&mut phone, &recovery[3].to_uppercase()).await, StatusCode::OK);
    password(&mut phone).await;
    assert_eq!(code(&mut phone, &recovery[3]).await, StatusCode::FORBIDDEN);
    assert_eq!(owner.get("/api/me/ways").await.1["recoveryCodesLeft"], 9);

    // Without the key that opens the secrets, the recovery codes still work.
    run(&db, "update person_secrets set totp_secret = 'cannot be opened'").await;
    assert_eq!(code(&mut phone, &recovery[4]).await, StatusCode::OK);

    assert_eq!(owner.send("DELETE", "/api/me/codes", Value::Null).await.0, StatusCode::NO_CONTENT);
    assert_eq!(password(&mut phone).await, json!({ "needsCode": false }));
    let ways = owner.get("/api/me/ways").await.1;
    assert_eq!((&ways["hasCodes"], &ways["recoveryCodesLeft"]), (&json!(false), &json!(0)));
}

#[tokio::test(flavor = "multi_thread")]
async fn one_password_and_two_recovery_codes_are_one_login() {
    let (raff, db) = raff().await;
    let mut owner = owner(&raff).await;
    let (_, _, recovery) = turn_on(&mut owner).await;
    let mut phone = Browser::new(&raff);
    password(&mut phone).await;
    let mut same = Browser::new(&raff);
    same.cookies = phone.cookies.clone();
    let mut tx = db.begin().await.unwrap();
    people::lock(&mut *tx, id(&mut owner).await).await.unwrap();
    let (one, two, ()) =
        tokio::join!(code(&mut phone, &recovery[0]), code(&mut same, &recovery[1]), async {
            sleep(Duration::from_millis(200)).await; // both of them wait for us now
            tx.commit().await.unwrap();
        });
    let mut both = [one, two];
    both.sort();
    assert_eq!(both, [StatusCode::OK, StatusCode::CONFLICT]);
    let left = &owner.get("/api/me/ways").await.1["recoveryCodesLeft"];
    assert_eq!(left, 9, "the other code did not help, so it is still good");
}

#[tokio::test(flavor = "multi_thread")]
async fn turning_them_on_while_somebody_logs_in() {
    let (raff, db) = raff().await;
    let mut owner = owner(&raff).await;
    let sam = id(&mut owner).await;
    let mut tx = db.begin().await.unwrap();
    people::lock(&mut *tx, sam).await.unwrap();
    let mut thief = Browser::new(&raff);
    let login = json!({ "email": "sam@example.com", "password": PASSWORD });
    let thief = tokio::spawn(async move { thief.send("POST", "/api/login", login).await.0 });
    sleep(Duration::from_millis(400)).await; // the password was right, and now they wait for us
    codes::turn_on(&mut tx, sam, b"a secret", 1, &[]).await.unwrap();
    tx.commit().await.unwrap();
    assert_eq!(thief.await.unwrap(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn guessing_codes_is_hopeless() {
    let (raff, _db) = raff().await;
    let mut owner = owner(&raff).await;
    let (secret, _, _) = turn_on(&mut owner).await;
    let mut thief = Browser::new(&raff);
    assert_eq!(code(&mut thief, "000000").await, StatusCode::CONFLICT, "without a password");
    for computer in 0..10 {
        thief.peer = [198, 51, 100, computer].into(); // from everywhere
        password(&mut thief).await;
        assert_eq!(code(&mut thief, "000000").await, StatusCode::FORBIDDEN);
    }
    let right = app(&secret, 1);
    assert_eq!(code(&mut thief, &right).await, StatusCode::TOO_MANY_REQUESTS);
}

#[tokio::test]
async fn turning_them_on_needs_a_code_that_works() {
    let (raff, db) = raff().await;
    let mut owner = owner(&raff).await;
    let (_, new) = owner.send("POST", "/api/me/codes/new", Value::Null).await;
    assert!(new["url"].as_str().unwrap().starts_with("otpauth://totp/Raff:"));
    for (secret, code) in [(new["secret"].clone(), "000000"), (json!("no secret"), "000000")] {
        let on = json!({ "secret": secret, "code": code });
        assert_eq!(owner.send("PUT", "/api/me/codes", on).await.0, StatusCode::BAD_REQUEST);
    }
    assert_eq!(password(&mut Browser::new(&raff)).await, json!({ "needsCode": false }));

    run(&db, "update sessions set confirmed_at = now() - interval '11 minutes'").await;
    for (method, body) in [("PUT", json!({ "secret": "x", "code": "x" })), ("DELETE", Value::Null)]
    {
        let (status, _) = owner.send(method, "/api/me/codes", body).await;
        assert_eq!(status, StatusCode::PRECONDITION_REQUIRED, "{method}");
    }
    // Switched off after the password and before the code.
    let (secret, _, recovery) = {
        run(&db, "update sessions set confirmed_at = now()").await;
        turn_on(&mut owner).await
    };
    let mut phone = Browser::new(&raff);
    password(&mut phone).await;
    run(&db, "update people set disabled_at = now()").await;
    assert_eq!(code(&mut phone, &app(&secret, 1)).await, StatusCode::FORBIDDEN);
    run(&db, "update people set disabled_at = null").await;
    assert!(!is_in(&mut phone).await);

    // The password was changed after the first half, so the second half is worth nothing.
    run(&db, "delete from login_steps").await;
    password(&mut phone).await;
    let change = json!({ "old": PASSWORD, "new": "a completely new one" });
    assert_eq!(owner.send("PUT", "/api/me/password", change).await.0, StatusCode::NO_CONTENT);
    assert_eq!(code(&mut phone, &recovery[0]).await, StatusCode::FORBIDDEN);
    assert!(!is_in(&mut phone).await);

    // The codes of one person say nothing about somebody else.
    let ida = person(&db, "ida").await;
    let mut ida = Browser::logged_in(&raff, &db, ida).await;
    assert_eq!(ida.get("/api/me/ways").await.1["hasCodes"], false);
}
