//! Small changes to a picture or a text become its newest version.

use std::thread::available_parallelism;
use std::time::Duration;

use axkit::axum::body::Body;
use axkit::axum::http::StatusCode;
use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use raff_db::testing;
use serde_json::{Value, json};
use tokio::time::{sleep, timeout};

use crate::bundles::all_good;
use crate::folders::allow;
use crate::looking::{Lit, PHOTO, lit};

/// Red on the left and blue on the right, two pixels in all.
const TWO: &str = "iVBORw0KGgoAAAANSUhEUgAAAAIAAAABCAIAAAB7QOjdAAAADUlEQVR42mM4wQAEJwAFfwGREaNFMQAAAABJRU5ErkJggg==";

/// Width and height stand at the beginning of a PNG.
fn size(png: &[u8]) -> (u8, u8) {
    assert_eq!(&png[1..4], b"PNG");
    (png[19], png[23])
}

impl Lit {
    async fn edit(&mut self, item: &Value, how: Value) -> (StatusCode, Value) {
        let mut all = json!({ "version": item["version"], "isMirrored": false, "turns": 0 });
        all.as_object_mut().unwrap().extend(how.as_object().unwrap().clone());
        self.ida
            .send("POST", &format!("/api/files/{}/edit", item["id"].as_str().unwrap()), all)
            .await
    }

    async fn write(&mut self, item: &Value, bytes: impl Into<Body>) -> (StatusCode, Value) {
        let [id, version] = ["id", "version"].map(|key| item[key].as_str().unwrap());
        let path = format!("/api/files/{id}/content?version={version}");
        let (status, _, answer) = self.ida.ask("PUT", &path, &[], bytes.into()).await;
        (status, serde_json::from_slice(&answer).unwrap_or(Value::Null))
    }

    async fn bytes(&mut self, item: &Value, more: &str) -> Vec<u8> {
        let path = format!("/api/files/{}/content{more}", item["id"].as_str().unwrap());
        let (status, _, bytes) = self.ida.ask("GET", &path, &[], Body::empty()).await;
        assert_eq!(status, StatusCode::OK);
        bytes.to_vec()
    }

    pub async fn unused(&self) -> i64 {
        testing::count(&self.db, "select count(*) from stored_files where saved_at is null").await
    }
}

#[tokio::test]
async fn a_turned_picture_is_a_new_version() {
    let mut lit = lit().await;
    let two = BASE64_STANDARD.decode(TWO).unwrap();
    lit.ida.upload_bytes(&lit.top.clone(), "two.png", &two).await;
    let old = lit.item("two.png").await;
    let (status, edited) = lit.edit(&old, json!({ "turns": 1 })).await;
    assert_eq!((status, &edited["id"]), (StatusCode::OK, &old["id"]));
    let new = lit.item("two.png").await;
    assert_ne!(new["version"], old["version"]);
    let bytes = lit.bytes(&new, "").await;
    assert_eq!((size(&two), size(&bytes)), ((2, 1), (1, 2)));
    assert_eq!(new["bytes"], bytes.len());

    // The old one is still there.
    let before = format!("?version={}", old["version"].as_str().unwrap());
    assert_eq!(lit.bytes(&new, &before).await, two);
    let path = format!("/api/files/{}/versions", old["id"].as_str().unwrap());
    assert_eq!(lit.ida.get(&path).await.1.as_array().unwrap().len(), 2);

    // Somebody may still have the old one open. What they see is what they change.
    let half = json!({ "left": 0, "top": 0, "width": 0.5, "height": 1 });
    assert_eq!(lit.edit(&old, json!({ "crop": half })).await.0, StatusCode::OK);
    assert_eq!(size(&lit.bytes(&new, "").await), (1, 1));

    // Twice around, and the drive has these bytes already.
    let now = lit.item("two.png").await;
    assert_eq!(lit.edit(&now, json!({})).await.0, StatusCode::OK);
    assert_eq!(lit.unused().await, 0);
    lit.looked().await;
    all_good(&lit.db).await;
}

#[tokio::test]
async fn what_no_browser_shows_stays_and_gets_a_jpeg_beside_it() {
    let mut lit = lit().await;
    lit.ida.upload_bytes(&lit.top.clone(), "phone.heic", PHOTO).await;
    let old = lit.item("phone.heic").await;
    let (status, new) = lit.edit(&old, json!({ "turns": 2 })).await;
    assert_eq!(status, StatusCode::OK, "{new}");
    assert_eq!(lit.edit(&old, json!({ "turns": 3 })).await.0, StatusCode::OK);
    assert_eq!(lit.item("phone.heic").await["version"], old["version"]);
    assert_eq!(lit.item("phone.jpg").await["id"], new["id"]);
    assert_eq!(&lit.bytes(&new, "").await[..2], b"\xff\xd8");
    assert_ne!(lit.item("phone (2).jpg").await["id"], new["id"]);
    all_good(&lit.db).await;
}

#[tokio::test]
async fn what_cannot_be_changed_stays_as_it_is() {
    let mut lit = lit().await;
    lit.ida.upload(&lit.top.clone(), &[("words.png", "only words")]).await;
    let words = lit.item("words.png").await;
    let (status, why) = lit.edit(&words, json!({ "turns": 1 })).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{why}");
    assert_eq!(lit.item("words.png").await["version"], words["version"]);
    assert_eq!(lit.unused().await, 0, "nothing stays on the disk");
    let missing = json!({ "id": words["id"], "version": words["id"] });
    assert_eq!(lit.edit(&missing, json!({})).await.0, StatusCode::NOT_FOUND);
}

/// Whoever goes away does not leave a long line of work that everybody else has to wait for.
#[tokio::test(flavor = "multi_thread")]
async fn who_gives_up_leaves_the_line() {
    let mut lit = lit().await;
    let two = BASE64_STANDARD.decode(TWO).unwrap();
    lit.ida.upload_bytes(&lit.top.clone(), "two.png", &two).await;
    let item = lit.item("two.png").await;
    lit.looked().await;
    let how = json!({ "version": item["version"], "isMirrored": false, "turns": 1 });
    let path = format!("/api/files/{}/edit", item["id"].as_str().unwrap());
    let many = (0..40).map(|_| {
        let (mut ida, path, how) = (lit.ida.again(), path.clone(), how.clone());
        tokio::spawn(async move {
            timeout(Duration::from_millis(100), ida.send("POST", &path, how)).await.is_ok()
        })
    });
    let mut done = 0;
    for one in many.collect::<Vec<_>>() {
        done += usize::from(one.await.unwrap());
    }
    sleep(Duration::from_secs(2)).await;
    let (_, versions) =
        lit.ida.get(&format!("/api/files/{}/versions", item["id"].as_str().unwrap())).await;
    let made = versions.as_array().unwrap().len() - 1;
    let at_once = (available_parallelism().unwrap().get() / 4).max(2);
    assert!(made <= done + at_once, "{made} are made, and only {done} people waited for theirs");
}

/// It is enough to be allowed to change this one file. Looking is not.
#[tokio::test]
async fn only_who_may_change_the_file() {
    let mut lit = lit().await;
    let two = BASE64_STANDARD.decode(TWO).unwrap();
    lit.ida.upload_bytes(&lit.top.clone(), "two.png", &two).await;
    lit.ida.upload_bytes(&lit.top.clone(), "phone.heic", PHOTO).await;
    let (two, phone) = (lit.item("two.png").await, lit.item("phone.heic").await);
    let max = crate::browser::person(&lit.db, "max").await;
    let max = crate::browser::Browser::logged_in(&lit.ida.raff(), &lit.db, max).await;
    lit.ida = max;
    let turn = json!({ "turns": 1 });
    assert_eq!(lit.edit(&two, turn.clone()).await.0, StatusCode::NOT_FOUND);
    for (item, level, expected) in [
        (&two, 10, StatusCode::FORBIDDEN),
        (&two, 20, StatusCode::OK),
        (&phone, 20, StatusCode::NOT_FOUND), // nothing may be added to a folder they cannot see
    ] {
        allow(&lit.db, "max", item["id"].as_str().unwrap(), level).await;
        assert_eq!(lit.edit(item, turn.clone()).await.0, expected, "{level}");
    }
    assert_eq!(lit.unused().await, 0);
}

#[tokio::test]
async fn a_written_text_is_a_new_version() {
    let mut lit = lit().await;
    lit.ida.upload(&lit.top.clone(), &[("list.txt", "bread")]).await;
    let old = lit.item("list.txt").await;
    let (status, new) = lit.write(&old, "bread, milk").await;
    assert_eq!(status, StatusCode::OK, "{new}");
    let now = lit.item("list.txt").await;
    assert_eq!((&now["version"], &now["bytes"]), (&new["version"], &json!(11)));
    assert_eq!(lit.bytes(&now, "").await, b"bread, milk");
    let before = format!("?version={}", old["version"].as_str().unwrap());
    assert_eq!(lit.bytes(&now, &before).await, b"bread");
    // As if the answer had not come, and the browser sent it once more.
    assert_eq!(lit.write(&old, "bread, milk").await, (StatusCode::OK, new));
    assert_eq!(lit.write(&old, "milk").await.0, StatusCode::CONFLICT);
    // The same as before, or nothing at all, is a text too.
    for text in ["bread", ""] {
        let now = lit.item("list.txt").await;
        assert_eq!(lit.write(&now, text).await.0, StatusCode::OK);
        assert_eq!(lit.bytes(&now, "").await, text.as_bytes());
    }
    assert_eq!(lit.unused().await, 0);
    all_good(&lit.db).await;
}

/// Two people have the same text open. The second one learns it, and loses nothing.
#[tokio::test(flavor = "multi_thread")]
async fn nobody_writes_over_what_they_never_saw() {
    let mut lit = lit().await;
    lit.ida.upload(&lit.top.clone(), &[("list.txt", "bread")]).await;
    let item = lit.item("list.txt").await;
    let [id, version] = ["id", "version"].map(|key| item[key].as_str().unwrap());
    let path = format!("/api/files/{id}/content?version={version}");
    let all = (0..12).map(|n| {
        let (mut ida, path) = (lit.ida.again(), path.clone());
        tokio::spawn(async move { ida.ask("PUT", &path, &[], format!("{n}").into()).await.0 })
    });
    let mut saved = 0;
    for one in all.collect::<Vec<_>>() {
        match one.await.unwrap() {
            StatusCode::OK => saved += 1,
            other => assert_eq!(other, StatusCode::CONFLICT),
        }
    }
    assert_eq!(saved, 1);
    let (_, versions) = lit.ida.get(&format!("/api/files/{id}/versions")).await;
    assert_eq!(versions.as_array().unwrap().len(), 2);
    assert_eq!(lit.unused().await, 0, "nothing stays on the disk");

    let now = lit.item("list.txt").await;
    let many = vec![b'a'; 5_000_001];
    assert_eq!(lit.write(&now, many).await.0, StatusCode::PAYLOAD_TOO_LARGE);
    let max = crate::browser::person(&lit.db, "max").await;
    lit.ida = crate::browser::Browser::logged_in(&lit.ida.raff(), &lit.db, max).await;
    assert_eq!(lit.write(&now, "mine").await.0, StatusCode::NOT_FOUND);
    allow(&lit.db, "max", id, 10).await;
    assert_eq!(lit.write(&now, "mine").await.0, StatusCode::FORBIDDEN);
    allow(&lit.db, "max", id, 20).await;
    assert_eq!(lit.write(&now, "mine").await.0, StatusCode::OK);
}
