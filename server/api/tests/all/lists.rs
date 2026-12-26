//! Shared with me, starred, opened last, and the search.

use axkit::axum::http::StatusCode;
use raff_db::testing;
use serde_json::{Value, json};

use crate::browser::{Browser, person};
use crate::folders::{allow, ida, names};
use crate::sharing::three;

impl Browser {
    async fn list(&mut self, which: &str) -> Vec<String> {
        let (status, list) = self.get(&format!("/api/{which}")).await;
        assert_eq!(status, StatusCode::OK, "{list}");
        names(&list)
    }

    /// Stars it, or says that I opened it.
    async fn mark(&mut self, method: &str, item: &str, how: &str) -> StatusCode {
        self.send(method, &format!("/api/items/{item}/{how}"), Value::Null).await.0
    }
}

#[tokio::test]
async fn what_others_share_with_me() {
    let (mut sam, mut ida, mut leo, db, _) = three().await;
    let top = ida.top().await;
    assert_eq!(leo.list("shared").await, [""; 0]);
    let trip = ida.add_folder(&top, "Trip").await;
    let photos = ida.add_folder(&trip, "Photos").await;
    let secret = ida.add_folder(&top, "Secret").await;
    let file = ida.upload(&secret, &[("plan", "plan")]).await[0]["id"].clone();
    let file = file.as_str().unwrap();
    allow(&db, "leo", &trip, 10).await;
    let leo_id = testing::id_of(&db, "leo").await;
    ida.give(file, "person", &leo_id.to_string(), "edit").await;

    let (_, shared) = leo.get("/api/shared").await;
    assert_eq!(names(&shared), ["plan", "Trip"], "the newest first");
    let plan = &shared[0];
    let seen = [&plan["level"], &plan["folder"], &plan["changedBy"], &plan["sharedWith"]];
    assert_eq!(seen, [&json!("edit"), &json!(null), &json!("ida"), &json!(1)], "not where it is");
    assert_eq!((&plan["sharedBy"], &plan["link"]), (&json!("ida"), &json!(null)));
    assert_eq!(leo.list("shared").await.len(), 2);

    // What came with a group too, but only once.
    let group = sam.must("POST", "/api/admin/groups", json!({ "name": "Friends" })).await;
    let group = group["id"].as_str().unwrap();
    sam.must("PUT", &format!("/api/admin/groups/{group}/people/{leo_id}"), Value::Null).await;
    ida.give(&trip, "group", group, "edit").await;
    ida.give(&photos, "group", group, "edit").await;
    assert_eq!(leo.get("/api/shared").await.1[0]["sharedBy"], "ida", "through the group");
    assert_eq!(leo.list("shared").await, ["Photos", "Trip", "plan"]);

    // A shared drive is a drive, and what is in my own drive is mine, whoever may open it.
    let (_, drive) = sam.add_drive("Family", None).await;
    sam.give(&drive, "person", &leo_id.to_string(), "edit").await;
    allow(&db, "ida", &trip, 10).await;
    assert_eq!(leo.list("shared").await.len(), 3);
    assert_eq!(ida.list("shared").await, [""; 0]);

    ida.delete(&trip).await;
    assert_eq!(leo.list("shared").await, ["plan"]);
}

#[tokio::test]
async fn stars_and_what_was_opened_last() {
    let (mut ida, db) = ida().await;
    let leo = person(&db, "leo").await;
    let mut leo = Browser::logged_in(&ida.raff(), &db, leo).await;
    let top = ida.top().await;
    let saved = ida.upload(&top, &[("a", "a"), ("b", "b")]).await;
    let [a, b] = [0, 1].map(|n| saved[n]["id"].as_str().unwrap().to_owned());

    for (method, how) in [("PUT", "star"), ("DELETE", "star"), ("PUT", "opened")] {
        assert_eq!(leo.mark(method, &a, how).await, StatusCode::NOT_FOUND);
    }
    for file in [&a, &b, &a] {
        ida.mark("PUT", file, "star").await;
        ida.mark("PUT", file, "opened").await;
    }
    assert_eq!(ida.list("starred").await, ["b", "a"], "a second star changes nothing");
    assert_eq!(ida.list("recent").await, ["a", "b"]);
    assert!(ida.get("/api/recent").await.1[0]["openedAt"].is_string());
    let (_, folder) = ida.get(&format!("/api/folders/{top}")).await;
    assert_eq!(folder["items"][0]["isStarred"], true);

    // Everybody has their own.
    allow(&db, "leo", &top, 10).await;
    let (_, folder) = leo.get(&format!("/api/folders/{top}")).await;
    assert_eq!(folder["items"][0]["isStarred"], false);
    assert_eq!((leo.list("starred").await, leo.list("recent").await), (vec![], vec![]));

    ida.mark("DELETE", &a, "star").await;
    ida.delete(&b).await;
    assert_eq!(ida.list("starred").await, [""; 0]);
    assert_eq!(ida.list("recent").await, ["a"]);
    testing::run(&db, "update person_nodes set opened_at = now() - interval '91 days'").await;
    raff_db::keep_house(&db).await.unwrap();
    assert_eq!(testing::count(&db, "select count(*) from person_nodes").await, 1, "b has a star");
}

#[tokio::test]
async fn the_search_finds_only_what_i_may_open() {
    let (mut ida, db) = ida().await;
    let leo = person(&db, "leo").await;
    let mut leo = Browser::logged_in(&ida.raff(), &db, leo).await;
    let top = ida.top().await;
    let files = [
        ("Boats/Summer trip.jpg", "1"),
        ("Boats/old boat.jpg", "2"),
        ("Boat plan.pdf", "3"),
        ("Boats/100%_sure.txt", "4"),
        ("Secret/boat.key", "5"),
        ("Caf\u{e9}.txt", "6"),
    ];
    ida.upload(&top, &files).await;
    let find = |text: &str| format!("search?text={}", text.replace('%', "%25").replace(' ', "+"));

    let found = ida.list(&find("boat")).await;
    assert_eq!(found.len(), 4);
    assert!(found[..3].iter().all(|name| name.to_lowercase().starts_with("boat")), "{found:?}");
    assert_eq!(ida.list(&find("jpg trip SUM")).await, ["Summer trip.jpg"], "in any order");
    assert_eq!(ida.list(&find("bo")).await.len(), 3, "two letters: only how it begins");
    assert_eq!(ida.list(&find("100%_s")).await, ["100%_sure.txt"]);
    assert_eq!(ida.list(&find("%")).await, [""; 0]);
    assert_eq!(ida.list(&find("cafe\u{301}")).await, ["Café.txt"]);
    for nothing in ["", "+", "%00", "nowhere"] {
        assert_eq!(ida.list(&format!("search?text={nothing}")).await, [""; 0]);
    }
    let (_, found) = ida.get(&format!("/api/{}", find("summer"))).await;
    assert_eq!(found[0]["folder"]["name"], "Boats");

    assert_eq!(leo.list(&find("boat")).await, [""; 0]);
    let (_, folder) = ida.get(&format!("/api/folders/{top}")).await;
    let boats = folder["items"][0]["id"].as_str().unwrap();
    allow(&db, "leo", boats, 10).await;
    assert_eq!(leo.list(&find("boat")).await, ["Boats", "old boat.jpg"]);
    ida.delete(boats).await;
    assert_eq!(leo.list(&find("boat")).await, [""; 0]);
    assert_eq!(ida.list(&find("jpg")).await, [""; 0], "its folder is in the trash");
}

/// Leo may open one small folder in a drive with very many files that fit.
#[tokio::test]
async fn the_search_finds_the_few_among_very_many() {
    let (mut ida, db) = ida().await;
    let leo = person(&db, "leo").await;
    let mut leo = Browser::logged_in(&ida.raff(), &db, leo).await;
    let top = ida.top().await;
    ida.add_folder(&top, "Many").await;
    let many = "insert into nodes (drive_id, parent_id, kind, name)
        select drive_id, id, 'folder', 'Photo ' || n from nodes, generate_series(1, 10001) n
        where name = 'Many'";
    testing::run(&db, many).await;
    let few = ida.add_folder(&top, "Few").await;
    ida.upload(&few, &[("Day 1/photo.jpg", "sea")]).await;
    allow(&db, "leo", &few, 10).await;
    assert_eq!(leo.list("search?text=photo").await, ["photo.jpg"]);
}
