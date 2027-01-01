use std::time::Duration;

use axkit::axum::Router;
use axkit::axum::http::StatusCode;
use raff_core::key::fingerprint;
use raff_db::testing::run;
use raff_db::{Db, login_steps, people, sessions};
use serde_json::{Value, from_value, json};
use tokio::time::sleep;
use uuid::Uuid;

use crate::browser::{Browser, PASSWORD, owner, person, raff};
use crate::fake_sso::{FakeSso, PUBLIC, SECRET};

const AWAY: &str = "/login?problem=";

/// A Raff with an SSO that brings new people, and its owner, who is logged in.
pub async fn with_sso() -> (Router, Db, FakeSso, Browser, String) {
    let (raff, db) = raff().await;
    let sso = FakeSso::start().await;
    let mut owner = owner(&raff).await;
    save(&mut owner, &sso, json!({ "clientSecret": SECRET })).await;
    let id = owner.get("/api/start").await.1["sso"][0]["id"].as_str().unwrap().to_owned();
    (raff, db, sso, owner, id)
}

pub async fn save(owner: &mut Browser, sso: &FakeSso, change: Value) {
    let mut all = json!({
        "name": "Company", "issuer": sso.address, "clientId": "raff", "newPeople": true, "isOn": true,
    });
    for (name, value) in change.as_object().unwrap() {
        all[name] = value.clone();
    }
    let (status, answer) = owner.send("PUT", "/api/admin/sso", all).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{answer}");
}

/// Goes to the SSO.
pub async fn leave(browser: &mut Browser, id: &str, why: &str) -> Value {
    let to = json!({ "why": why, "to": "/photos" });
    let (status, answer) = browser.send("POST", &format!("/api/sso/{id}/start"), to).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    answer
}

/// Comes back from the SSO and says where Raff sends them. If something is wrong, Raff also says at
/// which SSO. That one has its own test.
pub async fn come_back(browser: &mut Browser, query: &str) -> String {
    browser.location.clear();
    let (status, answer) = browser.get(&format!("/api/sso/callback?{query}")).await;
    assert_eq!(status, StatusCode::SEE_OTHER, "{answer}");
    browser.location.split("&sso=").next().unwrap().to_owned()
}

pub async fn round_trip(
    browser: &mut Browser,
    sso: &FakeSso,
    id: &str,
    why: &str,
    who: &str,
) -> String {
    let question = leave(browser, id, why).await;
    come_back(browser, &sso.log_in(&question, who, json!({}))).await
}

pub async fn me(browser: &mut Browser) -> Value {
    browser.get("/api/start").await.1["me"].clone()
}

#[tokio::test]
async fn somebody_new_gets_in_and_is_the_same_person_next_time() {
    let (raff, _db, sso, mut owner, id) = with_sso().await;
    let (mut laptop, mut phone) = (Browser::new(&raff), Browser::new(&raff));
    assert_eq!(round_trip(&mut laptop, &sso, &id, "logIn", "ida").await, "/photos");
    assert!(laptop.last_cookie.starts_with("__Host-raff="));
    let ida = me(&mut laptop).await;
    assert_eq!((&ida["name"], &ida["email"]), (&json!("ida"), &json!("ida@example.com")));
    assert_eq!(ida["isAdmin"], false);

    // Her email at the SSO changed. She stays who she is.
    let question = leave(&mut phone, &id, "logIn").await;
    let query = sso.log_in(&question, "ida", json!({ "email": "sam@example.com" }));
    assert_eq!(come_back(&mut phone, &query).await, "/photos");
    assert_eq!(me(&mut phone).await["id"], ida["id"]);
    assert_eq!(owner.get("/api/admin/sso").await.1["all"][0]["people"], 1);
}

#[tokio::test]
async fn an_sso_that_hides_the_email_is_asked_for_it() {
    let (raff, _db, sso, _owner, id) = with_sso().await;
    let mut browser = Browser::new(&raff);
    let question = leave(&mut browser, &id, "logIn").await;
    let query = sso.log_in(&question, "quiet", json!({ "email": null, "name": null }));
    assert_eq!(come_back(&mut browser, &query).await, "/photos");
    let quiet = me(&mut browser).await;
    assert_eq!((&quiet["name"], &quiet["email"]), (&json!("quiet@sso"), &json!("quiet@sso")));
}

#[tokio::test]
async fn an_email_that_nobody_checked_does_not_count() {
    let (raff, _db, sso, _owner, id) = with_sso().await;
    let mut thief = Browser::new(&raff);
    let question = leave(&mut thief, &id, "logIn").await;
    let boss = json!({ "email": "boss@example.com", "email_verified": false });
    let query = sso.log_in(&question, "thief", boss);
    assert_eq!(come_back(&mut thief, &query).await, format!("{AWAY}NoEmail"));
}

#[tokio::test]
async fn an_sso_that_only_remembers_somebody_is_not_a_proof() {
    let (raff, _db, sso, _owner, id) = with_sso().await;
    let mut ida = Browser::new(&raff);
    let now = time::OffsetDateTime::now_utc().unix_timestamp();
    for (auth_time, expected) in [
        (json!(1_700_000_000), StatusCode::PRECONDITION_REQUIRED),
        (json!(null), StatusCode::PRECONDITION_REQUIRED), // it does not say when that was
        (json!(now), StatusCode::CONFLICT),               // but there is no password
    ] {
        let question = leave(&mut ida, &id, "logIn").await;
        let query = sso.log_in(&question, "ida", json!({ "auth_time": auth_time }));
        assert_eq!(come_back(&mut ida, &query).await, "/photos");
        let remove = format!("/api/me/sso/{id}");
        assert_eq!(ida.send("DELETE", &remove, Value::Null).await.0, expected);
    }
}

#[tokio::test]
async fn lies_do_not_get_in() {
    let (raff, _db, sso, _owner, id) = with_sso().await;
    let lies = [
        ("for another program", json!({ "aud": "photos" })),
        ("for two others", json!({ "aud": ["photos", "music"], "azp": "raff" })),
        ("for another one, and we may see it", json!({ "aud": ["raff", "music"], "azp": "music" })),
        ("for two, and it does not say who asked", json!({ "aud": ["raff", "music"] })),
        ("from another SSO", json!({ "iss": "https://sso.example.com" })),
        ("from another login", json!({ "nonce": "something else" })),
        ("too old", json!({ "exp": 1_700_000_000, "iat": 1_600_000_000 })),
        ("signed by somebody else", json!({ "key": 2 })),
        ("not signed", json!({ "alg": "none" })),
        ("signed in a way it never does", json!({ "alg": "HS256" })),
    ];
    for (what, lie) in lies {
        let mut browser = Browser::new(&raff);
        let question = leave(&mut browser, &id, "logIn").await;
        let query = sso.log_in(&question, "ida", lie);
        assert_eq!(come_back(&mut browser, &query).await, format!("{AWAY}Broken"), "{what}");
        assert_eq!(me(&mut browser).await, Value::Null, "{what}");
    }
}

/// Zitadel always adds the ID of its project.
#[tokio::test]
async fn an_answer_can_be_for_others_too_if_we_asked_for_it() {
    let (raff, _db, sso, _owner, id) = with_sso().await;
    let mut ida = Browser::new(&raff);
    let question = leave(&mut ida, &id, "logIn").await;
    let both = json!({ "aud": ["raff", "123456789012345678"], "azp": "raff" });
    assert_eq!(come_back(&mut ida, &sso.log_in(&question, "ida", both)).await, "/photos");
}

/// Some SSOs give no secret to a program that uses PKCE.
#[tokio::test]
async fn an_sso_without_a_secret() {
    let (raff, _db, sso, mut owner, id) = with_sso().await;
    assert_eq!(owner.get("/api/admin/sso").await.1["all"][0]["hasSecret"], true);
    save(&mut owner, &sso, json!({ "clientId": PUBLIC, "withoutSecret": true })).await;
    let mut ida = Browser::new(&raff);
    assert_eq!(round_trip(&mut ida, &sso, &id, "logIn", "ida").await, "/photos");
    assert_eq!(owner.get("/api/admin/sso").await.1["all"][0]["hasSecret"], false);

    // An app from before does not know about this. It changes the rest, and there is still none.
    save(&mut owner, &sso, json!({ "clientId": PUBLIC })).await;
    assert_eq!(round_trip(&mut ida, &sso, &id, "logIn", "ida").await, "/photos");

    save(&mut owner, &sso, json!({ "clientSecret": SECRET })).await;
    assert_eq!(round_trip(&mut ida, &sso, &id, "logIn", "ida").await, "/photos");
}

#[tokio::test]
async fn it_says_who_did_not_answer_and_who_was_not_understood() {
    let (raff, db, sso, mut owner, id) = with_sso().await;
    save(&mut owner, &sso, json!({ "clientSecret": "a wrong one" })).await;
    let mut ida = Browser::new(&raff);
    round_trip(&mut ida, &sso, &id, "logIn", "ida").await;
    assert_eq!(ida.location, format!("{AWAY}Broken&sso={id}"));

    let question = leave(&mut ida, &id, "logIn").await;
    run(&db, "update sso_providers set issuer = 'http://127.0.0.1:1'").await;
    come_back(&mut ida, &sso.log_in(&question, "ida", json!({}))).await;
    assert_eq!(ida.location, format!("{AWAY}Silent&sso={id}"));
}

#[tokio::test]
async fn a_login_works_once_in_the_same_browser_and_in_time() {
    let (raff, db, sso, _owner, id) = with_sso().await;
    let (mut ida, mut thief) = (Browser::new(&raff), Browser::new(&raff));

    // A thief sends Ida the link that would log her in to the account of the thief.
    let question = leave(&mut thief, &id, "logIn").await;
    let query = sso.log_in(&question, "thief", json!({}));
    assert_eq!(come_back(&mut ida, &query).await, format!("{AWAY}TooLate"));
    leave(&mut ida, &id, "logIn").await; // now with a cookie, but of another login
    assert_eq!(come_back(&mut ida, &query).await, format!("{AWAY}TooLate"));

    let question = leave(&mut ida, &id, "logIn").await;
    let query = sso.log_in(&question, "ida", json!({}));
    let cookies = ida.cookies.clone();
    assert_eq!(come_back(&mut ida, &query).await, "/photos");
    ida.cookies = cookies;
    assert_eq!(come_back(&mut ida, &query).await, format!("{AWAY}TooLate"), "a second time");

    login_steps::start(&db, &fingerprint("old"), json!({ "never": "read" })).await.unwrap();
    run(&db, "update login_steps set expires_at = now()").await;
    let old = login_steps::take::<Value>(&db, &fingerprint("old")).await.unwrap();
    assert_eq!(old, None);
    raff_db::keep_house(&db).await.unwrap();
}

#[tokio::test]
async fn the_sso_says_no() {
    let (raff, _db, sso, _owner, id) = with_sso().await;
    let mut browser = Browser::new(&raff);
    let question = leave(&mut browser, &id, "logIn").await;
    let query = sso.log_in(&question, "ida", json!({}));
    let state = query.split('&').next().unwrap();
    let no = come_back(&mut browser, &format!("{state}&error=access_denied")).await;
    assert_eq!(no, format!("{AWAY}Refused"));

    let question = leave(&mut browser, &id, "logIn").await;
    let query = sso.log_in(&question, "ida", json!({}));
    let from_another = come_back(&mut browser, &format!("{query}&iss=https://evil.example")).await;
    assert_eq!(from_another, format!("{AWAY}Refused"));
}

#[tokio::test]
async fn the_email_never_decides_who_somebody_is() {
    let (raff, db, sso, mut owner, id) = with_sso().await;
    let mut thief = Browser::new(&raff);
    let question = leave(&mut thief, &id, "logIn").await;
    let query = sso.log_in(&question, "thief", json!({ "email": "SAM@example.com" }));
    assert_eq!(come_back(&mut thief, &query).await, format!("{AWAY}EmailTaken"));

    // Sam is logged in and connects it. From then on it works.
    assert_eq!(round_trip(&mut owner, &sso, &id, "connect", "sam").await, "/photos");
    let mut phone = Browser::new(&raff);
    assert_eq!(round_trip(&mut phone, &sso, &id, "logIn", "sam").await, "/photos");
    assert_eq!(me(&mut phone).await["id"], me(&mut owner).await["id"]);
    assert_eq!(owner.get("/api/me/ways").await.1["sso"], json!([id]));

    // Somebody else cannot connect the same account.
    let ida = person(&db, "ida").await;
    let mut ida = Browser::logged_in(&raff, &db, ida).await;
    let taken = round_trip(&mut ida, &sso, &id, "connect", "sam").await;
    assert_eq!(taken, "/settings?problem=OtherPerson");

    let (status, _) = owner.send("DELETE", &format!("/api/me/sso/{id}"), Value::Null).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let sam = me(&mut owner).await["id"].as_str().unwrap().parse().unwrap();
    let lines = raff_db::actions::of_person(&db, sam).await.unwrap();
    assert_eq!((&*lines[0].what, &lines[0].detail["sso"]), ("sso_disconnected", &json!("Company")));
    let taken = round_trip(&mut phone, &sso, &id, "logIn", "sam").await;
    assert_eq!(taken, format!("{AWAY}EmailTaken"));
}

#[tokio::test]
async fn only_invited_people_if_the_admin_wants_that() {
    let (raff, db, sso, mut owner, id) = with_sso().await;
    let mut ida = Browser::new(&raff);
    assert_eq!(round_trip(&mut ida, &sso, &id, "logIn", "ida").await, "/photos");
    save(&mut owner, &sso, json!({ "newPeople": false })).await; // the secret stays
    assert_eq!(round_trip(&mut ida, &sso, &id, "logIn", "ida").await, "/photos");
    let mut leo = Browser::new(&raff);
    let no = round_trip(&mut leo, &sso, &id, "logIn", "leo").await;
    assert_eq!(no, format!("{AWAY}NotInvited"));

    run(&db, "update people set disabled_at = now() where name = 'ida'").await;
    assert_eq!(me(&mut ida).await, Value::Null);
    let no = round_trip(&mut ida, &sso, &id, "logIn", "ida").await;
    assert_eq!(no, format!("{AWAY}Refused"), "switched off");

    // Not as somebody new either, with another account at the SSO but the same email.
    save(&mut owner, &sso, json!({})).await;
    let question = leave(&mut leo, &id, "logIn").await;
    let query = sso.log_in(&question, "ida at work", json!({ "email": "IDA@example.com" }));
    assert_eq!(come_back(&mut leo, &query).await, format!("{AWAY}Refused"));
}

#[tokio::test]
async fn a_link_and_the_sso_together() {
    let (raff, _db, sso, mut owner, id) = with_sso().await;
    save(&mut owner, &sso, json!({ "newPeople": false })).await;
    let ida = json!({ "name": "Ida", "email": "ida@home.example", "isAdmin": false });
    let (_, answer) = owner.send("POST", "/api/admin/people", ida).await;
    let key = answer["link"].as_str().unwrap().split_once('#').unwrap().1.to_owned();

    let with_link = json!({ "why": "logIn", "to": "/", "invitation": key });
    let start = format!("/api/sso/{id}/start");
    let mut ida = Browser::new(&raff);
    let (_, question) = ida.send("POST", &start, with_link.clone()).await;
    assert_eq!(come_back(&mut ida, &sso.log_in(&question, "ida", json!({}))).await, "/");
    assert_eq!(me(&mut ida).await["email"], "ida@home.example", "not the email of the SSO");
    assert_eq!(round_trip(&mut ida, &sso, &id, "logIn", "ida").await, "/photos");

    // Ida lost her phone and comes back with a new link: the phone is out.
    let person = me(&mut ida).await["id"].as_str().unwrap().to_owned();
    let again = format!("/api/admin/people/{person}/link");
    let (_, answer) = owner.send("POST", &again, Value::Null).await;
    let key = answer["link"].as_str().unwrap().split_once('#').unwrap().1;
    let with_new = json!({ "why": "logIn", "to": "/", "invitation": key });
    let mut laptop = Browser::new(&raff);
    let (_, question) = laptop.send("POST", &start, with_new).await;
    assert_eq!(come_back(&mut laptop, &sso.log_in(&question, "ida", json!({}))).await, "/");
    assert_eq!(me(&mut laptop).await["email"], "ida@home.example");
    assert_eq!(me(&mut ida).await, Value::Null, "the lost phone");

    let mut leo = Browser::new(&raff);
    let (_, question) = leo.send("POST", &start, with_link).await;
    let late = come_back(&mut leo, &sso.log_in(&question, "leo", json!({}))).await;
    assert_eq!(late, format!("{AWAY}TooLate"), "the link was used");
}

#[tokio::test]
async fn another_account_at_the_same_sso() {
    let (raff, _db, _sso, _owner, id) = with_sso().await;
    let mut ida = Browser::new(&raff);
    let question = leave(&mut ida, &id, "logIn").await;
    assert!(!question["url"].as_str().unwrap().contains("prompt="), "it may still know her");
    let how = json!({ "why": "logIn", "to": "/", "another": true });
    let (_, question) = ida.send("POST", &format!("/api/sso/{id}/start"), how).await;
    assert!(question["url"].as_str().unwrap().contains("prompt=login"));
}

#[tokio::test]
async fn proving_again_who_i_am() {
    let (_raff, db, sso, mut owner, id) = with_sso().await;
    round_trip(&mut owner, &sso, &id, "connect", "sam").await;
    let forget = "update sessions set confirmed_at = now() - interval '11 minutes'";
    run(&db, forget).await;
    let address = "/api/admin/address";
    let refused = StatusCode::PRECONDITION_REQUIRED;
    assert_eq!(owner.send("PUT", address, Value::Null).await.0, refused);

    // With somebody else's account, or if the SSO did not really ask again.
    round_trip(&mut owner, &sso, &id, "confirm", "leo").await;
    let question = leave(&mut owner, &id, "confirm").await;
    for wish in ["prompt=login", "max_age=0"] {
        assert!(question["url"].as_str().unwrap().contains(wish));
    }
    let query = sso.log_in(&question, "sam", json!({ "auth_time": 1_700_000_000 }));
    assert_eq!(come_back(&mut owner, &query).await, "/settings?problem=Refused");
    assert_eq!(owner.send("PUT", address, Value::Null).await.0, refused);

    assert_eq!(round_trip(&mut owner, &sso, &id, "confirm", "sam").await, "/photos");
    assert_eq!(owner.send("PUT", address, Value::Null).await.0, StatusCode::NO_CONTENT);

    run(&db, forget).await;
    let password = |password| json!({ "password": password });
    let wrong = owner.send("POST", "/api/confirm", password("not it")).await.0;
    assert_eq!(wrong, StatusCode::FORBIDDEN);
    assert_eq!(owner.send("PUT", address, Value::Null).await.0, refused);
    let right = owner.send("POST", "/api/confirm", password(PASSWORD)).await.0;
    assert_eq!(right, StatusCode::NO_CONTENT);
    assert_eq!(owner.send("PUT", address, Value::Null).await.0, StatusCode::NO_CONTENT);
}

#[tokio::test]
async fn people_only_go_to_our_own_pages_afterwards() {
    let (raff, _db, sso, _owner, id) = with_sso().await;
    for to in ["//evil.example", "https://evil.example", "/\\evil.example", "/\t/evil.example", ""]
    {
        let mut browser = Browser::new(&raff);
        let leave = json!({ "why": "logIn", "to": to });
        let (_, question) = browser.send("POST", &format!("/api/sso/{id}/start"), leave).await;
        let query = sso.log_in(&question, "ida", json!({}));
        assert_eq!(come_back(&mut browser, &query).await, "/", "{to:?}");
    }
    let mut browser = Browser::new(&raff);
    browser.origin = "http://192.168.1.10:8480";
    let there = leave(&mut browser, &id, "logIn").await;
    assert_eq!(there["url"], "https://files.example.com/login");
}

#[tokio::test]
async fn admins_look_after_it() {
    let (raff, db, sso, mut owner, id) = with_sso().await;
    let two = FakeSso::start().await;
    for address in ["http://127.0.0.1:1", "company", &two.address] {
        let new = json!({ "name": "Two", "issuer": address, "clientId": "raff", "newPeople": true, "isOn": true });
        let (status, _) = owner.send("PUT", "/api/admin/sso", new).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{address}: no SSO there, or no secret");
    }
    // Copied in another way, but the same SSO.
    for end in ["/", "/.well-known/openid-configuration"] {
        save(&mut owner, &sso, json!({ "issuer": format!("{}{end}", sso.address) })).await;
    }
    let (_, all) = owner.get("/api/admin/sso").await;
    assert_eq!(all["all"].as_array().unwrap().len(), 1);
    let all = all.to_string().replace("hasSecret", "");
    assert!(!all.to_lowercase().contains("secret"));

    // Switched off, nobody can log in with it. Whoever is logged in stays.
    let mut ida = Browser::new(&raff);
    round_trip(&mut ida, &sso, &id, "logIn", "ida").await;
    save(&mut owner, &sso, json!({ "isOn": false })).await;
    let start = format!("/api/sso/{id}/start");
    let (status, _) = ida.send("POST", &start, json!({ "why": "logIn", "to": "/" })).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(ida.get("/api/start").await.1["sso"], json!([]));
    save(&mut owner, &sso, json!({ "clientSecret": " " })).await; // on again, the secret stays
    let question = leave(&mut ida, &id, "logIn").await;
    save(&mut owner, &sso, json!({ "isOn": false })).await;
    let query = sso.log_in(&question, "ida", json!({}));
    assert_eq!(come_back(&mut ida, &query).await, format!("{AWAY}Refused"));
    assert_eq!(me(&mut ida).await["name"], "ida");

    let away = format!("/api/admin/sso/{id}");
    assert_eq!(owner.send("DELETE", &away, Value::Null).await.0, StatusCode::NO_CONTENT);
    assert_eq!(owner.send("DELETE", &away, Value::Null).await.0, StatusCode::NOT_FOUND);
    assert_eq!(me(&mut ida).await["name"], "ida");
    let ida = me(&mut ida).await["id"].as_str().unwrap().parse::<Uuid>().unwrap();
    assert_eq!(sessions::list(&db, ida, ida).await.unwrap().len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_sso_changes_while_somebody_is_on_the_way_back() {
    let (raff, _db, sso, mut owner, id) = with_sso().await;
    for (change, problem) in [("newPeople", "NotInvited"), ("isOn", "Refused")] {
        let mut ida = Browser::new(&raff);
        let question = leave(&mut ida, &id, "logIn").await;
        let query = sso.log_in(&question, "ida", json!({}));
        let slow = sso.slow.lock().await;
        let ida = tokio::spawn(async move { come_back(&mut ida, &query).await });
        sleep(Duration::from_millis(200)).await; // now Raff waits for the SSO
        save(&mut owner, &sso, json!({ change: false })).await;
        drop(slow);
        assert_eq!(ida.await.unwrap(), format!("{AWAY}{problem}"));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn whoever_is_no_admin_any_more_saves_nothing() {
    let (raff, db, sso, ..) = with_sso().await;
    let ida = person(&db, "ida").await;
    run(&db, "update people set is_admin = true").await;
    let mut phone = Browser::logged_in(&raff, &db, ida).await;
    let mut tx = db.begin().await.unwrap();
    people::lock(&mut *tx, ida).await.unwrap();
    let change = json!({ "name": "Mine", "issuer": sso.address, "clientId": "me", "newPeople": true, "isOn": true });
    let phone = tokio::spawn(async move { phone.send("PUT", "/api/admin/sso", change).await.0 });
    sleep(Duration::from_millis(200)).await; // Raff asked the SSO, and now it waits for us
    people::change(&mut *tx, ida, &from_value(json!({ "isAdmin": false })).unwrap()).await.unwrap();
    tx.commit().await.unwrap();
    assert_eq!(phone.await.unwrap(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn a_silent_sso_disturbs_nobody() {
    let (raff, db, _sso, mut owner, id) = with_sso().await;
    run(&db, "update sso_providers set issuer = 'http://127.0.0.1:1'").await;
    let mut ida = Browser::new(&raff);
    let start = format!("/api/sso/{id}/start");
    let (status, answer) = ida.send("POST", &start, json!({ "why": "logIn", "to": "/" })).await;
    assert_eq!(status, StatusCode::BAD_GATEWAY);
    assert_eq!(answer["message"], "Company does not answer.");
    assert_eq!(me(&mut owner).await["name"], "Sam");
}
