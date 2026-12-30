//! Messages for a device that does not have Raff open, with a push service that only writes down
//! what it gets.

use std::sync::{Arc, Mutex};

use axkit::axum::Router;
use axkit::axum::body::Bytes;
use axkit::axum::extract::{Path, State};
use axkit::axum::http::{HeaderMap, StatusCode};
use axkit::axum::routing::post;
use base64::Engine;
use base64::prelude::BASE64_URL_SAFE_NO_PAD;
use raff_api::push::{Push, Rules};
use raff_core::vault::Vault;
use raff_db::{Db, testing};
use serde_json::{Value, json};
use web_push_native::p256::SecretKey;
use web_push_native::p256::elliptic_curve::Generate;
use web_push_native::p256::elliptic_curve::sec1::ToSec1Point;

use crate::browser::Browser;
use crate::sharing::three;

/// For which device, with what, and what came.
type Came = Arc<Mutex<Vec<(String, HeaderMap, Vec<u8>)>>>;

/// A push service, and the browser that gets the messages.
struct Fake {
    address: String,
    key: SecretKey,
    came: Came,
    /// What it answers.
    says: Arc<Mutex<StatusCode>>,
}

impl Fake {
    async fn start() -> Self {
        let (came, says) = (Came::default(), Arc::new(Mutex::new(StatusCode::CREATED)));
        let take = async |State((came, says)): State<(Came, Arc<Mutex<StatusCode>>)>,
                          Path(to),
                          headers,
                          body: Bytes| {
            let status = *says.lock().unwrap();
            if status.is_success() {
                came.lock().unwrap().push((to, headers, body.to_vec()));
            }
            status
        };
        let app = Router::new()
            .route("/{to}", post(take))
            .with_state((Arc::clone(&came), Arc::clone(&says)));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axkit::axum::serve(listener, app).await });
        Self { address, key: SecretKey::generate(), came, says }
    }

    /// What a browser sends after somebody said yes.
    fn place(&self, name: &str) -> Value {
        let key = self.key.public_key().to_sec1_point(false);
        json!({
            "endpoint": format!("{}/{name}", self.address),
            "key": BASE64_URL_SAFE_NO_PAD.encode(key.as_bytes()),
            "auth": BASE64_URL_SAFE_NO_PAD.encode([7; 16]),
        })
    }

    /// What came since the last time: for which device, and the message.
    fn take(&self) -> Vec<(String, Value)> {
        let came = std::mem::take(&mut *self.came.lock().unwrap());
        let open = |(to, _, body)| {
            let open = web_push_native::decrypt(body, &self.key, &[7; 16]).unwrap();
            (to, serde_json::from_slice(&open).unwrap())
        };
        came.into_iter().map(open).collect()
    }
}

/// Everything that is new, as if it were half a minute old.
async fn send(db: &Db) {
    testing::run(db, "update news set at = at - interval '30 seconds'").await;
    let vault = Vault::open(env!("CARGO_TARGET_TMPDIR").as_ref()).unwrap();
    Push::new(vault, Rules { local: true }).unwrap().all(db).await.unwrap();
}

#[tokio::test]
async fn a_device_hears_what_is_new() {
    let (_, mut ida, mut leo, db, _) = three().await;
    let fake = Fake::start().await;
    let path = "/api/news/push";
    let before = leo.get(path).await.1;
    assert_eq!(before["endpoint"], Value::Null);
    assert_eq!(leo.get(path).await.1["key"], before["key"], "always the same");
    leo.must("PUT", path, fake.place("leo")).await;
    assert_eq!(leo.get(path).await.1["endpoint"], fake.place("leo")["endpoint"]);

    let id_leo = testing::id_of(&db, "leo").await.to_string();
    let top = ida.top().await;
    ida.upload(
        &top,
        &[
            ("a", "a"),
            ("b", "b"),
            ("c", "c"),
            ("d", "d"),
            ("e", "e"),
            ("f", "f"),
            ("g", "g"),
            ("h", "h"),
        ],
    )
    .await;
    let share = async |ida: &mut Browser, name: &str| {
        let item = ida.id_in(&top, name).await;
        assert_eq!(ida.give(&item, "person", &id_leo, "view").await, StatusCode::NO_CONTENT);
        item
    };

    // All that belongs together is one message, and it comes once.
    let a = share(&mut ida, "a").await;
    share(&mut ida, "b").await;
    send(&db).await;
    let headers = fake.came.lock().unwrap()[0].1.clone();
    let signed = headers["authorization"].to_str().unwrap();
    assert!(signed.ends_with(&format!("k={}", before["key"].as_str().unwrap())), "{signed}");
    assert_eq!(headers["ttl"], "86400");
    assert_eq!(headers["urgency"], "high");
    let about = BASE64_URL_SAFE_NO_PAD.decode(signed.split('.').nth(1).unwrap()).unwrap();
    let about: Value = serde_json::from_slice(&about).unwrap();
    assert_eq!(about["sub"], "https://push.raffdrive.app", "not which Raff it is");
    assert_eq!(fake.came.lock().unwrap()[0].2.len(), 1024 + 103, "all have the same length");
    let [(to, message)] = &fake.take()[..] else { panic!("not one message") };
    assert_eq!((&**to, &message["kind"], &message["by"]), ("leo", &json!("shared"), &json!("ida")));
    assert_eq!((&message["item"], &message["others"]), (&json!(a), &json!(1)));
    send(&db).await;
    assert_eq!(fake.take(), []);

    // What they may not see any more does not hold up the rest.
    testing::run(
        &db,
        "insert into news (person_id, kind, at)
         select id, 'shared', now() - interval '1 minute' from people, generate_series(1, 150) where name = 'leo'",
    )
    .await;
    share(&mut ida, "h").await;
    send(&db).await;
    assert_eq!(fake.take()[0].1["name"], json!("h"));

    // Not if they saw it already.
    share(&mut ida, "c").await;
    let last = leo.bell().await.1[0]["id"].clone();
    leo.must("POST", "/api/news/seen", json!({ "last": last })).await;
    send(&db).await;
    assert_eq!(fake.take(), []);

    // If the push service has a problem, it comes later.
    *fake.says.lock().unwrap() = StatusCode::SERVICE_UNAVAILABLE;
    share(&mut ida, "d").await;
    send(&db).await;
    *fake.says.lock().unwrap() = StatusCode::CREATED;
    send(&db).await;
    assert_eq!(fake.take(), [], "it waits a minute");
    testing::run(&db, "update pushes set paused_until = now()").await;
    send(&db).await;
    assert_eq!(fake.take()[0].1["name"], json!("d"));

    // One that it never takes does not hold up the next one.
    *fake.says.lock().unwrap() = StatusCode::PAYLOAD_TOO_LARGE;
    share(&mut ida, "e").await;
    send(&db).await;
    *fake.says.lock().unwrap() = StatusCode::CREATED;
    share(&mut ida, "f").await;
    send(&db).await;
    let [(_, message)] = &fake.take()[..] else { panic!("not only the new one") };
    assert_eq!(message["name"], json!("f"));

    // Whoever does not want it any more is forgotten.
    *fake.says.lock().unwrap() = StatusCode::GONE;
    share(&mut ida, "g").await;
    send(&db).await;
    assert_eq!(leo.get(path).await.1["endpoint"], Value::Null);
}

#[tokio::test]
async fn only_who_is_logged_in_there_hears_it() {
    let (_, mut ida, mut leo, db, _) = three().await;
    let fake = Fake::start().await;
    let path = "/api/news/push";
    ida.must("PUT", path, fake.place("same")).await;
    // Leo logs in with the same browser later.
    leo.must("PUT", path, fake.place("same")).await;
    assert_eq!(ida.get(path).await.1["endpoint"], Value::Null);
    // But whoever only knows the place cannot take it over.
    let another = Fake::start().await.place("")["key"].clone();
    for (what, wrong) in [("key", another), ("auth", json!(BASE64_URL_SAFE_NO_PAD.encode([8; 16])))]
    {
        let mut other = fake.place("same");
        other[what] = wrong;
        assert_eq!(ida.send("PUT", path, other).await.0, StatusCode::BAD_REQUEST, "{what}");
    }
    assert_eq!(leo.get(path).await.1["endpoint"], fake.place("same")["endpoint"]);
    let id_leo = testing::id_of(&db, "leo").await.to_string();
    let top = ida.top().await;
    ida.upload(&top, &[("a", "a"), ("b", "b")]).await;
    let a = ida.id_in(&top, "a").await;
    ida.give(&a, "person", &id_leo, "view").await;
    leo.must("DELETE", path, Value::Null).await;
    send(&db).await;
    assert_eq!(fake.take(), []);

    leo.must("PUT", path, fake.place("same")).await;
    leo.must("POST", "/api/logout", Value::Null).await;
    let b = ida.id_in(&top, "b").await;
    ida.give(&b, "person", &id_leo, "view").await;
    send(&db).await;
    assert_eq!(fake.take(), [], "logged out");

    // Nonsense is not taken.
    for (what, wrong) in [("key", "abc"), ("auth", "abc"), ("endpoint", "nothing")] {
        let mut place = fake.place("ida");
        place[what] = json!(wrong);
        assert_eq!(ida.send("PUT", path, place).await.0, StatusCode::BAD_REQUEST, "{what}");
    }
}
