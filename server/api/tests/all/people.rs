use axkit::axum::http::StatusCode;
use raff_db::testing::run;
use serde_json::{Value, json};

use crate::browser::{Browser, PASSWORD, owner, person, raff};

/// Sam invites somebody. Gives the key in the link.
async fn invite(owner: &mut Browser, name: &str) -> String {
    let email = format!("{name}@example.com");
    let new = json!({ "name": name, "email": email, "isAdmin": false });
    let (status, answer) = owner.send("POST", "/api/admin/people", new).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    key(&answer)
}

fn key(answer: &Value) -> String {
    let link = answer["link"].as_str().unwrap();
    link.strip_prefix("https://files.example.com/invited#").unwrap().into()
}

async fn find(owner: &mut Browser, text: &str) -> Vec<Value> {
    let (status, people) = owner.get(&format!("/api/admin/people?text={text}")).await;
    assert_eq!(status, StatusCode::OK);
    people.as_array().unwrap().clone()
}

async fn accept(browser: &mut Browser, key: &str, password: &str) -> StatusCode {
    browser.send("POST", "/api/invited", json!({ "key": key, "password": password })).await.0
}

async fn is_in(browser: &mut Browser) -> bool {
    browser.get("/api/devices").await.0 == StatusCode::OK
}

#[tokio::test(flavor = "multi_thread")]
async fn a_link_lets_one_person_in_once() {
    let (raff, db) = raff().await;
    let mut owner = owner(&raff).await;
    let ticket = invite(&mut owner, "ida").await;
    assert!(find(&mut owner, "ida").await[0]["invitedUntil"].is_string());

    let mut ida = Browser::new(&raff);
    let (_, who) = ida.send("POST", "/api/invited/who", json!({ "key": ticket })).await;
    assert_eq!(who, json!({ "name": "ida", "email": "ida@example.com" }));
    assert_eq!(accept(&mut ida, &ticket, "short").await, StatusCode::BAD_REQUEST);
    let mut thief = Browser::new(&raff);
    let (one, two) = tokio::join!(
        accept(&mut ida, &ticket, PASSWORD),
        accept(&mut thief, &ticket, "from the thief")
    );
    let mut answers = [one, two];
    answers.sort();
    assert_eq!(answers, [StatusCode::OK, StatusCode::NOT_FOUND]);
    assert_eq!(accept(&mut ida, &ticket, PASSWORD).await, StatusCode::NOT_FOUND);
    let line = &find(&mut owner, "ida").await[0];
    assert!(line["invitedUntil"].is_null() && line["lastSeenAt"].is_string());

    // A second link replaces the first, and both end after a week.
    let first = invite(&mut owner, "leo").await;
    let id = find(&mut owner, "leo").await[0]["id"].as_str().unwrap().to_owned();
    let again = format!("/api/admin/people/{id}/link");
    let (_, second) = owner.send("POST", &again, Value::Null).await;
    assert_eq!(accept(&mut thief, &first, PASSWORD).await, StatusCode::NOT_FOUND);
    run(&db, "update invitations set expires_at = now()").await;
    raff_db::keep_house(&db).await.unwrap();
    let old = key(&second);
    assert_eq!(accept(&mut thief, &old, PASSWORD).await, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_new_link_ends_every_way_in_from_before() {
    let (raff, db) = raff().await;
    let mut owner = owner(&raff).await;
    let ida = person(&db, "ida").await;
    let mut old_phone = Browser::logged_in(&raff, &db, ida).await;
    for way in [
        "insert into person_secrets (person_id, password_hash, totp_secret)
           select id, 'x', 'x' from people where name = 'ida'",
        "insert into passkeys (person_id, credential_id, data, name)
           select id, id::text::bytea, '{}', 'a thief' from people",
        "insert into sso_providers (name, issuer, client_id, client_secret) values ('x', 'x', 'x', '')",
        "insert into sso_identities (provider_id, subject, person_id)
           select s.id, p.id, p.id from sso_providers s, people p",
    ] {
        run(&db, way).await;
    }

    let again = format!("/api/admin/people/{ida}/link");
    let (_, link) = owner.send("POST", &again, Value::Null).await;
    let mut laptop = Browser::new(&raff);
    assert_eq!(accept(&mut laptop, &key(&link), PASSWORD).await, StatusCode::OK);
    assert!(is_in(&mut laptop).await);
    assert!(!is_in(&mut old_phone).await, "the lost phone is out");
    let ways = json!({ "hasPassword": true, "hasCodes": false, "recoveryCodesLeft": 0, "passkeys": [], "sso": [] });
    assert_eq!(laptop.get("/api/me/ways").await.1, ways, "only the new password");
    let sams = owner.get("/api/me/ways").await.1;
    assert_eq!(sams["passkeys"].as_array().unwrap().len(), 1, "nobody else loses anything");
}

#[tokio::test]
async fn two_admins_change_the_same_person() {
    let (raff, db) = raff().await;
    let mut owner = owner(&raff).await;
    let address = format!("/api/admin/people/{}", person(&db, "ida").await);
    // One of them takes everything away, the other has the old dialog open and corrects the name.
    for change in [json!({ "isAdmin": true }), json!({ "isOff": true }), json!({ "name": "Ida" })] {
        assert_eq!(owner.send("PUT", &address, change).await.0, StatusCode::NO_CONTENT);
    }
    let ida = &find(&mut owner, "ida").await[0];
    let now = (&ida["name"], &ida["email"], &ida["isAdmin"], &ida["isOff"]);
    assert_eq!(now, (&json!("Ida"), &json!("ida@example.com"), &json!(true), &json!(true)));
}

#[tokio::test]
async fn switched_off_means_out() {
    let (raff, db) = raff().await;
    let mut owner = owner(&raff).await;
    let ida = person(&db, "ida").await;
    let mut phone = Browser::logged_in(&raff, &db, ida).await;
    let change = |is_off| json!({ "isOff": is_off });
    let address = format!("/api/admin/people/{ida}");
    let open = {
        let again = format!("{address}/link");
        key(&owner.send("POST", &again, Value::Null).await.1)
    };
    assert_eq!(owner.send("PUT", &address, change(true)).await.0, StatusCode::NO_CONTENT);
    assert!(!is_in(&mut phone).await);
    let mut stranger = Browser::new(&raff);
    assert_eq!(accept(&mut stranger, &open, PASSWORD).await, StatusCode::NOT_FOUND);
    let (status, _) = owner.send("POST", &format!("{address}/link"), Value::Null).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(owner.send("PUT", &address, change(false)).await.0, StatusCode::NO_CONTENT);
    assert!(!is_in(&mut phone).await, "on again, but not logged in again by itself");

    // Somebody else got the email in the meantime.
    owner.send("PUT", &address, change(true)).await;
    invite(&mut owner, "ida").await;
    assert_eq!(owner.send("PUT", &address, change(false)).await.0, StatusCode::CONFLICT);
}

#[tokio::test(flavor = "multi_thread")]
async fn using_a_link_while_an_admin_switches_the_person_off() {
    let (raff, db) = raff().await;
    let mut owner = owner(&raff).await;
    let ida = person(&db, "ida").await;
    let address = format!("/api/admin/people/{ida}");
    let change = |is_off| json!({ "isOff": is_off });
    let mut phone = Browser::logged_in(&raff, &db, ida).await;
    for _ in 0..10 {
        let link = key(&owner.send("POST", &format!("{address}/link"), Value::Null).await.1);
        let (used, off) = tokio::join!(
            accept(&mut phone, &link, PASSWORD),
            owner.send("PUT", &address, change(true))
        );
        assert!([200, 403, 404].contains(&used.as_u16()), "{used}");
        assert_eq!(off.0, StatusCode::NO_CONTENT);
        assert_eq!(owner.send("PUT", &address, change(false)).await.0, StatusCode::NO_CONTENT);
        assert!(!is_in(&mut phone).await, "whoever came first, the phone is out");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn there_is_always_an_admin() {
    let (raff, db) = raff().await;
    let mut sam = owner(&raff).await;
    let sam_id = sam.get("/api/start").await.1["me"]["id"].as_str().unwrap().to_owned();
    let ida_id = person(&db, "ida").await;
    let mut ida = Browser::logged_in(&raff, &db, ida_id).await;
    let admin = |is_admin| json!({ "isAdmin": is_admin });
    let (sams, idas) =
        (format!("/api/admin/people/{sam_id}"), format!("/api/admin/people/{ida_id}"));

    assert_eq!(sam.send("PUT", &sams, admin(false)).await.0, StatusCode::CONFLICT);
    assert_eq!(sam.send("PUT", &idas, admin(true)).await.0, StatusCode::NO_CONTENT);

    // Each throws the other out at the same moment.
    let (one, two) =
        tokio::join!(sam.send("PUT", &idas, admin(false)), ida.send("PUT", &sams, admin(false)));
    let mut answers = [one.0, two.0];
    answers.sort();
    assert_eq!(answers, [StatusCode::NO_CONTENT, StatusCode::FORBIDDEN]);
}

#[tokio::test]
async fn searching_people() {
    let (raff, db) = raff().await;
    let mut owner = owner(&raff).await;
    for name in ["ida_lund", "idaxlund", "لينا"] {
        person(&db, name).await;
    }
    assert_eq!(find(&mut owner, "").await.len(), 4);
    assert_eq!(find(&mut owner, "a_l").await.len(), 1, "not any letter in the middle");
    assert_eq!(find(&mut owner, "LUND@ex").await.len(), 2);
    assert_eq!(find(&mut owner, "%D9%84%D9%8A").await.len(), 1);
    for nothing in ["%25", "%5C", "%00", "100%25"] {
        assert_eq!(find(&mut owner, nothing).await.len(), 0, "{nothing}");
    }
    let same = json!({ "name": "Ida", "email": "SAM@example.com", "isAdmin": false });
    let (status, _) = owner.send("POST", "/api/admin/people", same).await;
    assert_eq!(status, StatusCode::CONFLICT);
}
