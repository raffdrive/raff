//! The bell: what somebody should know.

use axkit::axum::http::StatusCode;
use raff_db::testing;
use serde_json::{Value, json};

use crate::browser::{Browser, PASSWORD, owner, raff};
use crate::sharing::three;

impl Browser {
    /// What the bell shows: how many are new, and all of them.
    pub async fn bell(&mut self) -> (i64, Vec<Value>) {
        let unseen = self.get("/api/changes").await.1["unseen"].as_i64().unwrap();
        (unseen, self.get("/api/news").await.1["news"].as_array().unwrap().clone())
    }

    pub async fn id_in(&mut self, folder: &str, name: &str) -> String {
        let listing = self.get(&format!("/api/folders/{folder}")).await.1;
        let item = listing["items"].as_array().unwrap().iter().find(|it| it["name"] == name);
        item.unwrap()["id"].as_str().unwrap().into()
    }
}

#[tokio::test]
async fn somebody_shares_something_with_me() {
    let (_, mut ida, mut leo, db, _) = three().await;
    let id_leo = testing::id_of(&db, "leo").await.to_string();
    let top = ida.top().await;
    ida.upload(&top, &[("Trip/a.txt", "a"), ("list.txt", "b")]).await;
    let trip = ida.id_in(&top, "Trip").await;
    let list = ida.id_in(&top, "list.txt").await;
    for item in [&trip, &list] {
        assert_eq!(ida.give(item, "person", &id_leo, "view").await, StatusCode::NO_CONTENT);
    }
    // To change what Leo may do is no news.
    ida.give(&trip, "person", &id_leo, "edit").await;
    let (unseen, news) = leo.bell().await;
    assert_eq!((unseen, news.len()), (2, 2));
    let [list_news, trip_news] = &news[..] else { panic!("{news:?}") };
    assert_eq!(
        (&trip_news["kind"], &trip_news["by"], &trip_news["name"], &trip_news["isFolder"]),
        (&json!("shared"), &json!("ida"), &json!("Trip"), &json!(true))
    );
    assert_eq!((&trip_news["item"], &trip_news["isSeen"]), (&json!(trip), &json!(false)));
    assert_eq!(ida.bell().await.0, 0, "it is no news for Ida");

    // One after the other, and only what was on the screen counts as seen.
    let part = leo.get("/api/news?most=1").await.1;
    let next = format!("/api/news?most=1&after={}", part["next"].as_str().unwrap());
    let next = leo.get(&next).await.1;
    assert_eq!((&part["news"][0], &next["news"][0]), (list_news, trip_news));
    assert_eq!(next["next"], Value::Null);
    leo.must("POST", "/api/news/seen", json!({ "last": trip_news["id"] })).await;
    let (unseen, news) = leo.bell().await;
    assert_eq!((unseen, &news[1]["isSeen"]), (1, &json!(true)));
    // Nobody else can say that Leo saw it.
    ida.must("POST", "/api/news/seen", json!({ "last": list_news["id"] })).await;
    assert_eq!(leo.bell().await.0, 1);

    // What is closed again was never open, and what is deleted has only its old name.
    let access = ida.get(&format!("/api/items/{list}/access")).await.1;
    let access = access.as_array().unwrap().iter().find(|it| it["person"] == *id_leo).unwrap();
    let path = format!("/api/items/{list}/access/{}", access["id"].as_str().unwrap());
    ida.must("DELETE", &path, Value::Null).await;
    ida.must("DELETE", &format!("/api/items/{trip}"), Value::Null).await;
    let (unseen, news) = leo.bell().await;
    assert_eq!((unseen, news.len()), (0, 1));
    assert_eq!((&news[0]["item"], &news[0]["name"]), (&Value::Null, &json!("Trip")));
}

#[tokio::test]
async fn a_group_hears_it_too() {
    let (mut sam, mut ida, mut leo, db, _) = three().await;
    let group = sam.must("POST", "/api/admin/groups", json!({ "name": "Sales" })).await;
    let group = group["id"].as_str().unwrap().to_owned();
    for name in ["ida", "leo"] {
        let person = testing::id_of(&db, name).await;
        let path = format!("/api/admin/groups/{group}/people/{person}");
        sam.must("PUT", &path, Value::Null).await;
    }
    let top = ida.top().await;
    ida.upload(&top, &[("list.txt", "b")]).await;
    let list = ida.id_in(&top, "list.txt").await;
    ida.give(&list, "group", &group, "view").await;
    assert_eq!((ida.bell().await.0, leo.bell().await.0, sam.bell().await.0), (0, 1, 0));
    // Whoever leaves the group does not hear of it any more.
    let leo_there =
        format!("/api/admin/groups/{group}/people/{}", testing::id_of(&db, "leo").await);
    sam.must("DELETE", &leo_there, Value::Null).await;
    assert_eq!(leo.bell().await, (0, vec![]));
}

#[tokio::test]
async fn somebody_logs_in_as_me() {
    let (raff, _) = raff().await;
    let mut sam = owner(&raff).await;
    assert_eq!(sam.bell().await.0, 0, "the first login is no news");
    let login = json!({ "email": "sam@example.com", "password": PASSWORD });
    let log_in = async |ip: [u8; 4]| {
        let mut browser = Browser::new(&raff);
        browser.peer = ip.into();
        browser.must("POST", "/api/login", login.clone()).await;
        browser
    };
    log_in([203, 0, 113, 7]).await;
    assert_eq!(sam.bell().await.0, 0, "the same device from the same place");
    let mut other = log_in([198, 51, 100, 4]).await;
    let (unseen, news) = sam.bell().await;
    assert_eq!((unseen, &news[0]["kind"]), (1, &json!("newDevice")));
    assert_eq!(news[0]["ip"], "198.51.100.4");
    assert_eq!(other.bell().await, (0, vec![]), "it knows that it just logged in");
    let last = news[0]["id"].clone();
    other.must("POST", "/api/news/seen", json!({ "last": last })).await;
    assert_eq!(sam.bell().await.0, 1, "a thief cannot hide it");
    sam.must("POST", "/api/news/seen", json!({ "last": last })).await;
    assert_eq!(sam.bell().await.0, 0);
    log_in([198, 51, 100, 4]).await;
    assert_eq!(sam.bell().await.0, 0);
}
