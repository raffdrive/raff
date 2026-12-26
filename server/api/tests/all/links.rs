//! Public links: what a stranger with one can do, and what not.

use std::collections::BTreeMap;

use axkit::axum::Router;
use axkit::axum::body::Body;
use axkit::axum::http::StatusCode;
use raff_db::{Db, testing};
use serde_json::{Value, json};

use crate::browser::{Browser, PASSWORD};
use crate::folders::{allow, names};
use crate::sharing::three;
use crate::zips::{FORM, read};

/// Somebody without an account.
struct Stranger {
    browser: Browser,
    /// Where everything behind the link is.
    at: String,
}

impl Browser {
    async fn link(&mut self, item: &str, rules: Value) -> String {
        let link = self.must("PUT", &format!("/api/items/{item}/link"), rules).await;
        link["address"].as_str().unwrap().to_owned()
    }

    async fn open_link(&mut self, link: &str, password: Option<&str>) -> (StatusCode, Value) {
        let key = link.split_once("/s#").unwrap().1;
        self.send("POST", "/api/links/open", json!({ "key": key, "password": password })).await
    }
}

impl Stranger {
    async fn with(raff: &Router, link: &str) -> Self {
        let mut browser = Browser::new(raff);
        let (status, opened) = browser.open_link(link, None).await;
        assert_eq!(status, StatusCode::OK, "{opened}");
        let at = format!("/api/links/{}", opened["id"].as_str().unwrap());
        Self { browser, at }
    }

    async fn folder(&mut self, id: &str) -> (StatusCode, Value) {
        self.browser.get(&format!("{}/folders/{id}", self.at)).await
    }

    async fn zip(&mut self, items: &str) -> (StatusCode, BTreeMap<String, String>) {
        let (path, items) = (format!("{}/zip", self.at), Body::from(format!("item={items}")));
        let (status, _, zip) = self.browser.ask("POST", &path, &FORM, items).await;
        (status, if status == StatusCode::OK { read(&zip) } else { BTreeMap::new() })
    }

    async fn file(&mut self, id: &str) -> (StatusCode, String) {
        let path = format!("{}/files/{id}/content", self.at);
        let (status, _, body) = self.browser.ask("GET", &path, &[], Body::empty()).await;
        (status, String::from_utf8(body.to_vec()).unwrap())
    }
}

/// Ida has a folder "Trip" with files in it, and a secret next to it.
async fn trip() -> (Browser, Browser, Db, Router, [String; 5]) {
    let (_, mut ida, leo, db, raff) = three().await;
    let top = ida.top().await;
    let trip = ida.add_folder(&top, "Trip").await;
    let day = ida.add_folder(&trip, "Day 1").await;
    let files = [("Trip/Day 1/boat.jpg", "boat"), ("secret", "secret")];
    let saved = ida.upload(&top, &files).await;
    let [boat, secret] = [0, 1].map(|n| saved[n]["id"].as_str().unwrap().to_owned());
    (ida, leo, db, raff, [top, trip, day, boat, secret])
}

fn no_rules() -> Value {
    json!({})
}

#[tokio::test]
async fn a_link_opens_one_folder_and_nothing_else() {
    let (mut ida, _, db, raff, [top, trip, day, boat, secret]) = trip().await;
    let link = ida.link(&trip, no_rules()).await;
    assert!(link.starts_with("https://files.example.com/s#"), "{link}");
    let mut stranger = Stranger::with(&raff, &link).await;

    let (_, folder) = stranger.folder(&trip).await;
    assert_eq!(
        (names(&folder["way"]), names(&folder["items"])),
        (vec!["Trip".into()], vec!["Day 1".into()])
    );
    let (_, folder) = stranger.folder(&day).await;
    assert_eq!(names(&folder["way"]), ["Trip", "Day 1"]);
    assert_eq!(folder["items"][0]["changedBy"], Value::Null, "no names of people");
    assert_eq!(stranger.file(&boat).await, (StatusCode::OK, "boat".into()));
    let (status, zip) = stranger.zip(&day).await;
    assert_eq!((status, zip.len()), (StatusCode::OK, 2));
    assert_eq!(zip["Day 1/boat.jpg"], "boat");
    let (_, zip) = stranger.zip(&format!("{boat}&item={secret}")).await;
    assert_eq!(zip.into_keys().collect::<Vec<_>>(), ["boat.jpg"], "nothing that is beside it");
    assert_eq!(stranger.zip(&top).await.0, StatusCode::NOT_FOUND);

    assert_eq!(stranger.folder(&top).await.0, StatusCode::NOT_FOUND);
    assert_eq!(stranger.folder(&boat).await.0, StatusCode::NOT_FOUND);
    assert_eq!(stranger.file(&secret).await.0, StatusCode::NOT_FOUND);
    assert_eq!(stranger.browser.get("/api/drives").await.0, StatusCode::UNAUTHORIZED);
    let path = format!("/api/folders/{trip}");
    assert_eq!(stranger.browser.get(&path).await.0, StatusCode::UNAUTHORIZED);

    // It is always the same link, and others see that it is there.
    assert_eq!(ida.link(&trip, no_rules()).await, link);
    let (_, folder) = ida.get(&format!("/api/folders/{top}")).await;
    assert_eq!(folder["items"][0]["hasLink"], true);
    assert_eq!(names(&ida.get("/api/links").await.1), ["Trip"]);
    let opened = "select count(*) from actions where action = 'link_opened'";
    assert_eq!(testing::count(&db, opened).await, 1);

    // Whoever manages something in it sees that the door is open.
    let (_, access) = ida.get(&format!("/api/items/{boat}/access")).await;
    assert_eq!(names(&access), ["ida", "Trip"]);
    let link_line = json!({ "id": access[1]["id"], "person": null, "group": null, "name": "Trip",
        "level": "view", "isHere": false });
    assert_eq!(access[1], link_line);

    // In the trash it opens nothing. Back again, it works again.
    ida.delete(&trip).await;
    assert_eq!(stranger.file(&boat).await.0, StatusCode::NOT_FOUND);
    assert_eq!(stranger.browser.open_link(&link, None).await.0, StatusCode::NOT_FOUND);
    ida.must("POST", &format!("/api/items/{trip}/restore"), Value::Null).await;
    assert_eq!(stranger.file(&boat).await.0, StatusCode::OK);

    ida.must("DELETE", &format!("/api/items/{trip}/link"), Value::Null).await;
    assert_eq!(stranger.file(&boat).await.0, StatusCode::NOT_FOUND);
    assert_eq!(stranger.browser.open_link(&link, None).await.0, StatusCode::NOT_FOUND);
    assert_eq!(ida.get(&format!("/api/items/{trip}/link")).await, (StatusCode::OK, Value::Null));
    assert_ne!(ida.link(&trip, no_rules()).await, link, "a removed link never comes back");
}

#[tokio::test]
async fn a_link_can_have_a_password_and_an_end() {
    let (mut ida, _, db, raff, [_, trip, _, boat, secret]) = trip().await;
    let link = ida.link(&trip, json!({ "password": PASSWORD })).await;
    let mut browser = Browser::new(&raff);
    let (_, answer) = browser.open_link(&link, None).await;
    let nothing = json!({ "needsPassword": true, "id": null, "item": null, "createdBy": null });
    assert_eq!(answer, nothing, "not even its name");
    assert_eq!(browser.open_link(&link, Some("wrong")).await.0, StatusCode::FORBIDDEN);
    assert!(browser.cookies.is_empty());
    let (status, opened) = browser.open_link(&link, Some(PASSWORD)).await;
    assert_eq!((status, &opened["item"]["name"]), (StatusCode::OK, &json!("Trip")));
    let at = format!("/api/links/{}", opened["id"].as_str().unwrap());
    let mut stranger = Stranger { browser, at };
    assert_eq!(stranger.file(&boat).await.0, StatusCode::OK);
    let (_, again) = stranger.browser.open_link(&link, None).await;
    assert_eq!(again["needsPassword"], false, "not twice on the same day");

    // Knowing the ID is not enough, and neither is the cookie of another link.
    let other = ida.link(&secret, no_rules()).await;
    let mut other = Stranger::with(&raff, &other).await;
    let cookie = other.browser.cookies.values().next().unwrap().clone();
    let name = stranger.browser.cookies.keys().next().unwrap().clone();
    other.browser.cookies.insert(name, cookie);
    other.at = stranger.at.clone();
    assert_eq!(other.file(&boat).await.0, StatusCode::NOT_FOUND);

    // Another end does not touch the password, but another password closes it for everybody.
    let rule = json!({ "expiresAt": "2099-01-01T00:00:00Z" });
    assert_eq!(ida.link(&trip, rule.clone()).await, link);
    assert_eq!(stranger.file(&boat).await.0, StatusCode::OK);
    ida.link(&trip, json!({ "password": "another password" })).await;
    assert_eq!(stranger.file(&boat).await.0, StatusCode::NOT_FOUND);
    let (_, still) = ida.get(&format!("/api/items/{trip}/link")).await;
    assert_eq!(still["expiresAt"], rule["expiresAt"], "a new password does not touch the end");
    ida.link(&trip, json!({ "password": "", "expiresAt": null })).await;
    let mut stranger = Stranger::with(&raff, &link).await;
    assert_eq!(stranger.file(&boat).await.0, StatusCode::OK);

    testing::run(&db, "update links set expires_at = now() where expires_at is null").await;
    assert_eq!(stranger.file(&boat).await.0, StatusCode::NOT_FOUND);
    assert_eq!(stranger.browser.open_link(&link, None).await.0, StatusCode::NOT_FOUND);
    let (_, mine) = ida.get("/api/links").await;
    let wanted = [&mine[1]["hasLink"], &mine[1]["link"]["hasPassword"]];
    assert_eq!(
        (&mine[1]["name"], wanted),
        (&json!("Trip"), [false, false].map(Value::from).each_ref())
    );
    assert!(mine[1]["link"]["expiresAt"].is_string());
    let (_, still) = ida.get(&format!("/api/items/{trip}/link")).await;
    assert_eq!(still["address"], json!(link), "she can see that it is over, and make it longer");
    ida.link(&trip, rule).await;
    assert_eq!(stranger.file(&boat).await.0, StatusCode::OK);

    let short = json!({ "password": "12345" });
    let (status, _) = ida.send("PUT", &format!("/api/items/{trip}/link"), short).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn two_who_make_a_link_at_once_get_the_same_one() {
    let (mut ida, mut leo, db, _, [_, trip, day, ..]) = trip().await;
    allow(&db, "leo", &trip, 30).await;
    for item in [&trip, &day] {
        let (one, other) = tokio::join!(ida.link(item, no_rules()), leo.link(item, no_rules()));
        assert_eq!(one, other);
    }
}

#[tokio::test]
async fn nobody_can_try_many_passwords() {
    let (mut ida, _, _, raff, [_, trip, ..]) = trip().await;
    let link = ida.link(&trip, json!({ "password": PASSWORD })).await;
    let mut browser = Browser::new(&raff);
    for _ in 0..10 {
        assert_eq!(browser.open_link(&link, Some("wrong")).await.0, StatusCode::FORBIDDEN);
    }
    let (status, _) = browser.open_link(&link, Some(PASSWORD)).await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
}

/// A link never opens more than the person who made it may share.
#[tokio::test]
async fn whoever_leaves_does_not_leave_a_door_open() {
    let (mut ida, mut leo, db, raff, [top, trip, _, boat, _]) = trip().await;
    let of_trip = format!("/api/items/{trip}/link");
    allow(&db, "leo", &trip, 20).await;
    assert_eq!(leo.send("PUT", &of_trip, no_rules()).await.0, StatusCode::FORBIDDEN);
    assert_eq!(leo.get(&of_trip).await.0, StatusCode::FORBIDDEN);
    assert_eq!(leo.send("DELETE", &of_trip, Value::Null).await.0, StatusCode::FORBIDDEN);
    allow(&db, "leo", &trip, 30).await;
    let link = leo.link(&trip, no_rules()).await;
    let mut stranger = Stranger::with(&raff, &link).await;
    assert_eq!(stranger.file(&boat).await.0, StatusCode::OK);

    allow(&db, "leo", &trip, 20).await;
    assert_eq!(stranger.file(&boat).await.0, StatusCode::NOT_FOUND);
    let (_, folder) = ida.get(&format!("/api/folders/{top}")).await;
    assert_eq!(folder["items"][0]["hasLink"], false);
    assert_eq!(ida.get(&of_trip).await.1, Value::Null);
    let new = ida.link(&trip, no_rules()).await;
    assert_ne!(new, link);
    assert_eq!(stranger.browser.open_link(&link, None).await.0, StatusCode::NOT_FOUND);

    let mut stranger = Stranger::with(&raff, &new).await;
    testing::run(&db, "update people set disabled_at = now() where name = 'ida'").await;
    assert_eq!(stranger.file(&boat).await.0, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn a_whole_drive_has_no_link() {
    let (mut ida, _, _, raff, [top, ..]) = trip().await;
    let (status, _) = ida.send("PUT", &format!("/api/items/{top}/link"), no_rules()).await;
    assert_eq!(status, StatusCode::CONFLICT);
    let mut stranger = Browser::new(&raff);
    let (status, _) = stranger.open_link("https://files.example.com/s#nothing", None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}
