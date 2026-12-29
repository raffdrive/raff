//! A Raff where nobody gets in without the SSO, and one that is set up with environment variables.

use axkit::axum::http::StatusCode;
use raff_api::env::Sso;
use raff_db::testing::{ready, run};
use serde_json::{Value, json};

use crate::browser::{Browser, CODE, PASSWORD, owner, raff, start};
use crate::codes::{app, turn_on};
use crate::fake_sso::{FakeSso, SECRET};
use crate::sso::{come_back, leave, me, round_trip, save, with_sso};

async fn log_in(browser: &mut Browser) -> (StatusCode, Value) {
    let sam = json!({ "email": "sam@example.com", "password": PASSWORD });
    browser.send("POST", "/api/login", sam).await
}

async fn only(owner: &mut Browser, only: bool) -> StatusCode {
    owner.send("PUT", "/api/admin/sso/only", json!({ "only": only })).await.0
}

#[tokio::test]
async fn nobody_gets_in_without_it() {
    let (raff, _db, sso, mut owner, id) = with_sso().await;
    assert_eq!(only(&mut owner, true).await, StatusCode::CONFLICT, "Sam would be locked out");
    round_trip(&mut owner, &sso, &id, "connect", "sam").await;
    let (secret, ..) = turn_on(&mut owner).await;
    let mut half = Browser::new(&raff);
    assert_eq!(log_in(&mut half).await.1["needsCode"], true);
    let ida = json!({ "name": "Ida", "email": "ida@home.example", "isAdmin": false });
    let (_, answer) = owner.send("POST", "/api/admin/people", ida).await;
    let key = answer["link"].as_str().unwrap().split_once('#').unwrap().1.to_owned();

    assert_eq!(only(&mut owner, true).await, StatusCode::NO_CONTENT);
    assert_eq!(half.get("/api/start").await.1["onlySso"], true);
    let code = json!({ "code": app(&secret, 1) });
    assert_eq!(half.send("POST", "/api/login/code", code).await.0, StatusCode::FORBIDDEN);
    let mut phone = Browser::new(&raff);
    assert_eq!(log_in(&mut phone).await.0, StatusCode::FORBIDDEN);
    let password = json!({ "key": key, "password": PASSWORD });
    assert_eq!(phone.send("POST", "/api/invited", password).await.0, StatusCode::FORBIDDEN);
    assert_eq!(me(&mut phone).await, Value::Null);

    // The link still works, together with the SSO. And whoever is logged in stays.
    let with_link = json!({ "why": "logIn", "to": "/", "invitation": key });
    let (_, question) = phone.send("POST", &format!("/api/sso/{id}/start"), with_link).await;
    assert_eq!(come_back(&mut phone, &sso.log_in(&question, "ida", json!({}))).await, "/");
    assert_eq!(me(&mut phone).await["email"], "ida@home.example");
    assert_eq!(me(&mut owner).await["name"], "Sam");

    // Nobody can take the last way in away.
    let mine = format!("/api/me/sso/{id}");
    assert_eq!(owner.send("DELETE", &mine, Value::Null).await.0, StatusCode::CONFLICT);
    let all = format!("/api/admin/sso/{id}");
    assert_eq!(owner.send("DELETE", &all, Value::Null).await.0, StatusCode::CONFLICT);
    let off = json!({ "name": "Company", "issuer": sso.address, "clientId": "raff", "newPeople": true, "isOn": false });
    assert_eq!(owner.send("PUT", "/api/admin/sso", off).await.0, StatusCode::CONFLICT);
    let mut laptop = Browser::new(&raff);
    assert_eq!(round_trip(&mut laptop, &sso, &id, "logIn", "sam").await, "/photos");

    assert_eq!(only(&mut owner, false).await, StatusCode::NO_CONTENT);
    assert_eq!(log_in(&mut Browser::new(&raff)).await.0, StatusCode::OK);
}

fn from_env(sso: &FakeSso) -> Sso {
    Sso {
        address: format!("{}/", sso.address), // as people type it
        client_id: "raff".into(),
        client_secret: SECRET.into(),
        name: Some("Home".into()),
        new_people: false,
        only: Some(true),
    }
}

#[tokio::test]
async fn a_new_raff_is_set_up_with_the_sso_of_the_environment() {
    let (sso, db) = (FakeSso::start().await, ready().await);
    let raff = start(&db, &from_env(&sso)).await;
    let mut sam = Browser::new(&raff);
    let (_, new) = sam.get("/api/start").await;
    assert_eq!((&new["isSetUp"], &new["onlySso"]), (&json!(false), &json!(true)));
    let id = new["sso"][0]["id"].as_str().unwrap();
    let go = format!("/api/sso/{id}/start");

    let wrong = json!({ "why": "setUp", "to": "/", "code": "00000-00000" });
    assert_eq!(sam.send("POST", &go, wrong).await.0, StatusCode::FORBIDDEN);
    let (status, _) = sam.send("POST", "/api/setup", crate::browser::sam(CODE)).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "not with a password");

    let right = json!({ "why": "setUp", "to": "/", "code": CODE });
    let mut late = Browser::new(&raff);
    let (_, late_question) = late.send("POST", &go, right.clone()).await;
    let (_, question) = sam.send("POST", &go, right).await;
    let hidden = sso.log_in(&question, "sam", json!({ "email_verified": false }));
    assert_eq!(come_back(&mut sam, &hidden).await, "/setup?problem=NoEmail");
    let (_, question) =
        sam.send("POST", &go, json!({ "why": "setUp", "to": "/", "code": CODE })).await;
    assert_eq!(come_back(&mut sam, &sso.log_in(&question, "sam", json!({}))).await, "/");
    let me_now = me(&mut sam).await;
    assert_eq!((&me_now["name"], &me_now["isAdmin"]), (&json!("sam"), &json!(true)));

    let second = come_back(&mut late, &sso.log_in(&late_question, "leo", json!({}))).await;
    assert_eq!(second, "/setup?problem=TooLate", "there is one first person");
    assert_eq!(round_trip(&mut late, &sso, id, "logIn", "sam").await, "/photos");
}

#[tokio::test]
async fn the_environment_decides_as_long_as_it_says_something() {
    let sso = FakeSso::start().await;
    let (_, db) = raff().await;
    let mut env = from_env(&sso);
    env.only = Some(false);
    let raff = start(&db, &env).await;
    let mut owner = owner(&raff).await;
    let (_, now) = owner.get("/api/admin/sso").await;
    let id = now["all"][0]["id"].as_str().unwrap();
    assert_eq!((&now["fixed"], &now["onlyIsFixed"]), (&json!(id), &json!(true)));
    assert_eq!(now["all"][0]["issuer"], sso.address, "the exact address, without the slash");

    let change = json!({ "name": "Mine", "issuer": sso.address, "clientId": "x", "newPeople": true, "isOn": false });
    assert_eq!(owner.send("PUT", "/api/admin/sso", change).await.0, StatusCode::CONFLICT);
    let away = format!("/api/admin/sso/{id}");
    assert_eq!(owner.send("DELETE", &away, Value::Null).await.0, StatusCode::CONFLICT);
    assert_eq!(only(&mut owner, true).await, StatusCode::CONFLICT);

    // Changed there, and started again while the SSO is down.
    run(&db, "update sso_providers set issuer = 'http://127.0.0.1:1'").await;
    (env.address, env.name) = ("http://127.0.0.1:1/".into(), Some("Family".into()));
    let mut owner = again(&db, &env, &owner).await;
    assert_eq!(owner.get("/api/admin/sso").await.1["all"][0]["name"], "Family");

    // Nothing there any more: what it said stays, and admins can change it here again.
    let mut owner = again(&db, &Sso::default(), &owner).await;
    let (_, now) = owner.get("/api/admin/sso").await;
    assert_eq!((&now["fixed"], &now["onlyIsFixed"]), (&Value::Null, &json!(false)));
    assert_eq!(now["all"][0]["name"], "Family");
    run(&db, "update sso_providers set disabled_at = now()").await;
    save(&mut owner, &sso, json!({ "clientSecret": SECRET })).await;
    let new = owner.get("/api/start").await.1["sso"][0]["id"].as_str().unwrap().to_owned();
    let question = leave(&mut owner, &new, "connect").await;
    come_back(&mut owner, &sso.log_in(&question, "sam", json!({}))).await;
    assert_eq!(only(&mut owner, true).await, StatusCode::NO_CONTENT);
}

async fn again(db: &raff_db::Db, env: &Sso, before: &Browser) -> Browser {
    let mut browser = Browser::new(&start(db, env).await);
    browser.cookies.clone_from(&before.cookies);
    browser
}

#[tokio::test]
async fn half_an_sso_is_a_mistake() {
    let (_, db) = raff().await;
    let half = Sso { address: "https://sso.example.com".into(), ..Sso::default() };
    assert!(half.start(&db).await.unwrap_err().contains("RAFF__SSO__CLIENT_ID"));
}
