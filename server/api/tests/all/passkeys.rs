use axkit::axum::http::StatusCode;
use raff_db::testing::run;
use serde_json::{Value, json};
use webauthn_authenticator_rs::{WebauthnAuthenticator, prelude::Url, softpasskey::SoftPasskey};
use webauthn_rs_proto::{CreationChallengeResponse, RequestChallengeResponse};

use crate::browser::{Browser, raff, owner, person};

/// The finger, the face or the security key of somebody.
struct Finger {
    device: SoftPasskey,
    /// What a real one remembers: the passkey and whose it is.
    knows: Option<(Value, Value)>,
}

impl Finger {
    fn new() -> Self {
        Self { device: SoftPasskey::new(true), knows: None }
    }

    fn make(&mut self, website: &str, mut options: Value) -> Value {
        let wish = &mut options["publicKey"]["authenticatorSelection"];
        assert_eq!(
            (&wish["residentKey"], &wish["userVerification"]),
            (&json!("required"), &json!("required"))
        );
        wish["requireResidentKey"] = false.into(); // we remember it here, in its place
        let person = options["publicKey"]["user"]["id"].clone();
        let options: CreationChallengeResponse = serde_json::from_value(options).unwrap();
        let made = self.device.do_registration(Url::parse(website).unwrap(), options).unwrap();
        let made = serde_json::to_value(made).unwrap();
        self.knows = Some((made["rawId"].clone(), person));
        made
    }

    fn show(&mut self, website: &str, mut options: Value) -> Value {
        let (id, person) = self.knows.clone().unwrap();
        assert_eq!(options["publicKey"]["allowCredentials"], json!([]));
        options["publicKey"]["allowCredentials"] = json!([{ "type": "public-key", "id": id }]);
        let options: RequestChallengeResponse = serde_json::from_value(options).unwrap();
        let shown = self.device.do_authentication(Url::parse(website).unwrap(), options).unwrap();
        let mut shown = serde_json::to_value(shown).unwrap();
        shown["response"]["userHandle"] = person;
        shown
    }
}

async fn add(browser: &mut Browser, finger: &mut Finger) -> StatusCode {
    let (status, options) = browser.send("POST", "/api/me/passkeys/new", Value::Null).await;
    if status != StatusCode::OK {
        return status;
    }
    let made = finger.make(browser.origin, options);
    browser.send("POST", "/api/me/passkeys", made).await.0
}

async fn ask(browser: &mut Browser) -> Value {
    let (status, options) = browser.send("POST", "/api/login/passkey/ask", Value::Null).await;
    assert_eq!(status, StatusCode::OK, "{options}");
    options
}

async fn log_in(browser: &mut Browser, finger: &mut Finger) -> StatusCode {
    let options = ask(browser).await;
    let shown = finger.show(browser.origin, options);
    browser.send("POST", "/api/login/passkey", shown).await.0
}

#[tokio::test]
async fn a_finger_logs_in_without_a_password() {
    let (raff, db) = raff().await;
    let (mut owner, mut finger) = (owner(&raff).await, Finger::new());
    assert_eq!(add(&mut owner, &mut finger).await, StatusCode::OK);

    let mut phone = Browser::new(&raff);
    assert_eq!(log_in(&mut phone, &mut finger).await, StatusCode::OK);
    assert_eq!(phone.get("/api/start").await.1["me"]["name"], "Sam");
    let passkeys = owner.get("/api/me/ways").await.1["passkeys"].clone();
    assert_eq!(passkeys[0]["name"], "Firefox on Linux");
    assert!(passkeys[0]["lastUsedAt"].is_string());

    // It also proves again who Sam is.
    run(&db, "update sessions set confirmed_at = now() - interval '11 minutes'").await;
    let remove = format!("/api/me/passkeys/{}", passkeys[0]["id"].as_str().unwrap());
    let (status, _) = owner.send("DELETE", &remove, Value::Null).await;
    assert_eq!(status, StatusCode::PRECONDITION_REQUIRED);
    let options = ask(&mut owner).await;
    let shown = finger.show(owner.origin, options);
    assert_eq!(owner.send("POST", "/api/confirm/passkey", shown).await.0, StatusCode::OK);

    assert_eq!(owner.send("DELETE", &remove, Value::Null).await.0, StatusCode::NO_CONTENT);
    assert_eq!(log_in(&mut phone, &mut finger).await, StatusCode::FORBIDDEN, "removed");
}

#[tokio::test]
async fn a_passkey_works_only_for_its_owner_its_website_and_once() {
    let (raff, db) = raff().await;
    let (mut owner, mut finger) = (owner(&raff).await, Finger::new());
    add(&mut owner, &mut finger).await;
    let ida = person(&db, "ida").await;
    let mut ida = Browser::logged_in(&raff, &db, ida).await;

    let mut phone = Browser::new(&raff);
    let options = ask(&mut phone).await;
    let shown = finger.show(phone.origin, options);
    let cookies = phone.cookies.clone();
    assert_eq!(phone.send("POST", "/api/login/passkey", shown.clone()).await.0, StatusCode::OK);
    phone.cookies = cookies;
    let again = phone.send("POST", "/api/login/passkey", shown.clone()).await.0;
    assert_eq!(again, StatusCode::CONFLICT, "a second time");
    ask(&mut phone).await;
    let old = phone.send("POST", "/api/login/passkey", shown).await.0;
    assert_eq!(old, StatusCode::FORBIDDEN, "the answer to an earlier question");

    // It says that it belongs to Ida.
    let options = ask(&mut phone).await;
    let mut shown = finger.show(phone.origin, options);
    let id = ida.get("/api/start").await.1["me"]["id"].as_str().unwrap().to_owned();
    let id: uuid::Uuid = id.parse().unwrap();
    shown["response"]["userHandle"] =
        base64::Engine::encode(&base64::prelude::BASE64_URL_SAFE_NO_PAD, id.as_bytes()).into();
    let lie = phone.send("POST", "/api/login/passkey", shown).await.0;
    assert_eq!(lie, StatusCode::FORBIDDEN);

    // Ida is at a computer where Sam's finger is still on the reader.
    let options = ask(&mut ida).await;
    let shown = finger.show(ida.origin, options);
    assert_eq!(ida.send("POST", "/api/confirm/passkey", shown).await.0, StatusCode::FORBIDDEN);
    let strange = ida.send("POST", "/api/login/passkey", json!({ "id": 1 })).await.0;
    assert_eq!(strange, StatusCode::CONFLICT);
    ask(&mut ida).await;
    let strange = ida.send("POST", "/api/login/passkey", json!({ "id": 1 })).await.0;
    assert_eq!(strange, StatusCode::FORBIDDEN);

    run(&db, "update people set disabled_at = now() where name = 'Sam'").await;
    assert_eq!(log_in(&mut phone, &mut finger).await, StatusCode::FORBIDDEN, "switched off");
}

#[tokio::test]
async fn passkeys_belong_to_the_address_of_raff() {
    let (raff, db) = raff().await;
    let mut owner = owner(&raff).await;
    owner.origin = "https://files.example.com:8443";
    let (status, answer) = owner.send("POST", "/api/me/passkeys/new", Value::Null).await;
    assert_eq!(status, StatusCode::CONFLICT);
    let why = "Passkeys only work at https://files.example.com, with https.";
    assert_eq!(answer["message"], why);
    let mut stranger = Browser::new(&raff);
    stranger.origin = "https://evil.example";
    let (status, _) = stranger.send("POST", "/api/login/passkey/ask", Value::Null).await;
    assert_eq!(status, StatusCode::CONFLICT);

    // Without a name, passkeys cannot work at all.
    owner.origin = "https://192.0.2.1";
    assert_eq!(
        owner.send("PUT", "/api/admin/address", Value::Null).await.0,
        StatusCode::NO_CONTENT
    );
    let (status, _) = owner.send("POST", "/api/me/passkeys/new", Value::Null).await;
    assert_eq!(status, StatusCode::CONFLICT);

    // Without https a browser would not even ask for one.
    raff_db::settings::set(&db, "address", "http://files.example.com").await.unwrap();
    let mut phone = Browser::new(&raff);
    phone.origin = "http://files.example.com";
    let (status, _) = phone.send("POST", "/api/login/passkey/ask", Value::Null).await;
    assert_eq!(status, StatusCode::CONFLICT);
}

#[tokio::test]
async fn nobody_removes_their_only_way_in() {
    let (raff, db) = raff().await;
    let (mut owner, mut finger) = (owner(&raff).await, Finger::new());
    add(&mut owner, &mut finger).await;
    let passkeys = owner.get("/api/me/ways").await.1["passkeys"].clone();
    let remove = format!("/api/me/passkeys/{}", passkeys[0]["id"].as_str().unwrap());
    run(&db, "update person_secrets set password_hash = null").await;
    assert_eq!(owner.send("DELETE", &remove, Value::Null).await.0, StatusCode::CONFLICT);
    let mut phone = Browser::new(&raff);
    assert_eq!(log_in(&mut phone, &mut finger).await, StatusCode::OK, "it is still there");
}

#[tokio::test(flavor = "multi_thread")]
async fn two_ways_in_that_go_at_the_same_moment() {
    let (raff, db) = raff().await;
    let sam = person(&db, "sam").await;
    let mut laptop = Browser::logged_in(&raff, &db, sam).await;
    let mut phone = Browser::logged_in(&raff, &db, sam).await;
    run(&db, "insert into sso_providers (name, issuer, client_id, client_secret) values ('x', 'x', 'x', '')").await;
    for _ in 0..10 {
        for both in [
            "insert into passkeys (person_id, credential_id, data, name)
               select id, 'x', '{}', 'x' from people on conflict do nothing",
            "insert into sso_identities (provider_id, subject, person_id)
               select s.id, 'sam', p.id from sso_providers s, people p on conflict do nothing",
        ] {
            run(&db, both).await;
        }
        let ways = laptop.get("/api/me/ways").await.1;
        let passkey = format!("/api/me/passkeys/{}", ways["passkeys"][0]["id"].as_str().unwrap());
        let sso = format!("/api/me/sso/{}", ways["sso"][0].as_str().unwrap());
        let (one, two) = tokio::join!(
            laptop.send("DELETE", &passkey, Value::Null),
            phone.send("DELETE", &sso, Value::Null)
        );
        let mut answers = [one.0, two.0];
        answers.sort();
        assert_eq!(answers, [StatusCode::NO_CONTENT, StatusCode::CONFLICT], "one has to stay");
    }
}
