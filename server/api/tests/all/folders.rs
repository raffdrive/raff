//! Folders: looking around, making, renaming and moving them.

use axkit::axum::http::StatusCode;
use raff_db::{Db, testing};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::browser::{Browser, person, raff};

/// Ida and her browser, with an own drive.
pub async fn ida() -> (Browser, Db) {
    let (raff, db) = raff().await;
    let ida = person(&db, "ida").await;
    (Browser::logged_in(&raff, &db, ida).await, db)
}

impl Browser {
    /// The top folder of my own drive.
    pub async fn top(&mut self) -> String {
        let (status, drives) = self.get("/api/drives").await;
        assert_eq!(status, StatusCode::OK, "{drives}");
        assert_eq!(drives[0]["isMine"], true);
        drives[0]["folder"].as_str().unwrap().into()
    }

    pub async fn add_folder(&mut self, folder: &str, name: &str) -> String {
        let path = format!("/api/folders/{folder}/folders");
        let (status, new) = self.send("POST", &path, json!({ "name": name })).await;
        assert_eq!(status, StatusCode::OK, "{new}");
        new["id"].as_str().unwrap().into()
    }

    /// Adds a folder where that is not possible.
    async fn cannot_add(&mut self, folder: &str, name: &str) -> StatusCode {
        let path = format!("/api/folders/{folder}/folders");
        self.send("POST", &path, json!({ "name": name })).await.0
    }

    pub async fn change(&mut self, item: &str, new: Value) -> StatusCode {
        self.send("PATCH", &format!("/api/items/{item}"), new).await.0
    }

    /// The names of everything in a folder, and an error as its number.
    pub async fn names(&mut self, folder: &str) -> Vec<String> {
        let (status, folder) = self.get(&format!("/api/folders/{folder}")).await;
        if status != StatusCode::OK {
            return vec![status.as_u16().to_string()];
        }
        names(&folder["items"])
    }
}

pub fn names(items: &Value) -> Vec<String> {
    let items = items.as_array().unwrap().iter();
    items.map(|item| item["name"].as_str().unwrap().to_owned()).collect()
}

pub async fn allow(db: &Db, who: &str, node: &str, level: i16) {
    let allow = "insert into access (node_id, person_id, level)
                 select $1, id, $3 from people where name = $2
                 on conflict (node_id, person_id, group_id) do update set level = excluded.level";
    testing::run_with(db, allow, node.parse().unwrap(), who, level).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn everybody_has_one_drive() {
    let (mut ida, db) = ida().await;
    let (_, drives) = ida.get("/api/drives").await;
    let mine = &drives[0];
    assert_eq!((&mine["level"], &mine["usedBytes"]), (&json!("owner"), &json!(0)), "{drives}");
    assert_eq!(ida.get("/api/drives").await.1, drives, "it is only made once");

    // Two windows open at the same time.
    let person = person(&db, "leo").await;
    let both = [1, 2].map(|_| raff_db::drives::of_person(&db, person));
    let [one, two] = both.map(|ask| async { ask.await.unwrap()[0].id });
    let (one, two) = tokio::join!(one, two);
    assert_eq!(one, two);
}

#[tokio::test]
async fn folders_first_and_numbers_like_people_count() {
    let (mut ida, _) = ida().await;
    let top = ida.top().await;
    for name in ["Photo 10", "b", "Photo 2", "A"] {
        ida.add_folder(&top, name).await;
    }
    assert_eq!(ida.names(&top).await, ["A", "b", "Photo 2", "Photo 10"]);

    // In parts, for folders with thousands of files.
    let (mut after, mut all) = (String::new(), Vec::new());
    loop {
        let (_, part) = ida.get(&format!("/api/folders/{top}?most=3{after}")).await;
        all.extend(names(&part["items"]));
        let Some(next) = part["next"].as_str() else { break };
        after = format!("&after={next}");
        // Somebody changes the last one of this part right now.
        let last = part["items"][2]["id"].as_str().unwrap();
        assert_eq!(ida.change(last, json!({ "name": "Zoo" })).await, StatusCode::NO_CONTENT);
    }
    assert_eq!(all, ["A", "b", "Photo 2", "Photo 10", "Zoo"]);
    let wrong = ida.get(&format!("/api/folders/{top}?after=x")).await.0;
    assert_eq!(wrong, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn a_name_is_there_only_once() {
    let (mut ida, _) = ida().await;
    let top = ida.top().await;
    let trip = ida.add_folder(&top, "Trip").await;
    assert_eq!(ida.cannot_add(&top, "Trip").await, StatusCode::CONFLICT);
    // A big and a small letter are two names, but two ways to write "é" are one.
    ida.add_folder(&top, "trip").await;
    ida.add_folder(&top, "caf\u{e9}").await;
    assert_eq!(ida.cannot_add(&top, "cafe\u{301}").await, StatusCode::CONFLICT);
    assert_eq!(ida.cannot_add(&top, "a/b").await, StatusCode::BAD_REQUEST);

    assert_eq!(ida.change(&trip, json!({ "name": "trip" })).await, StatusCode::CONFLICT);
    assert_eq!(ida.change(&trip, json!({ "name": ".." })).await, StatusCode::BAD_REQUEST);
    assert_eq!(ida.change(&trip, json!({ "name": "Oslo" })).await, StatusCode::NO_CONTENT);
    assert_eq!(ida.names(&top).await, ["café", "Oslo", "trip"]);
}

#[tokio::test]
async fn a_folder_moves_with_everything_in_it() {
    let (mut ida, db) = ida().await;
    let top = ida.top().await;
    let trip = ida.add_folder(&top, "Trip").await;
    let day = ida.add_folder(&trip, "Day 1").await;
    let old = ida.add_folder(&top, "Old").await;
    let here = |folder: &str| json!({ "folder": folder });

    assert_eq!(ida.change(&trip, here(&old)).await, StatusCode::NO_CONTENT);
    assert_eq!(ida.names(&top).await, ["Old"]);
    let (_, folder) = ida.get(&format!("/api/folders/{day}")).await;
    assert_eq!(names(&folder["way"]), ["", "Old", "Trip", "Day 1"]);

    for inside in [&trip, &day] {
        assert_eq!(ida.change(&trip, here(inside)).await, StatusCode::CONFLICT, "into itself");
    }
    assert_eq!(ida.change(&top, here(&day)).await, StatusCode::CONFLICT);
    let nowhere = Uuid::now_v7().to_string();
    assert_eq!(ida.change(&trip, here(&nowhere)).await, StatusCode::NOT_FOUND);

    let changes = testing::count(&db, "select count(*) from changes").await;
    assert_eq!(changes, 4, "three new folders and one move, and nothing for what was refused");
}

#[tokio::test]
async fn folders_are_not_deeper_than_a_hundred() {
    let (mut ida, _) = ida().await;
    let top = ida.top().await;
    let short = ida.add_folder(&top, "short").await;
    ida.add_folder(&short, "below").await;
    let mut deepest = top;
    for _ in 0..100 {
        deepest = ida.add_folder(&deepest, "x").await;
    }
    assert_eq!(ida.names(&deepest).await, [""; 0]);
    assert_eq!(ida.cannot_add(&deepest, "x").await, StatusCode::CONFLICT);
    let too_deep = json!({ "folder": deepest });
    assert_eq!(ida.change(&short, too_deep).await, StatusCode::CONFLICT);
}

/// Two people drag two folders into each other at the same moment. Both would vanish.
#[tokio::test(flavor = "multi_thread")]
async fn two_folders_never_end_up_inside_each_other() {
    let (mut ida, db) = ida().await;
    let top = ida.top().await;
    let raff = ida.raff();
    for round in 0..20 {
        let a = ida.add_folder(&top, &format!("a{round}")).await;
        let b = ida.add_folder(&top, &format!("b{round}")).await;
        let person = testing::id_of(&db, "ida").await;
        let mut one = Browser::logged_in(&raff, &db, person).await;
        let mut two = Browser::logged_in(&raff, &db, person).await;
        let (into_b, into_a) = (json!({ "folder": b }), json!({ "folder": a }));
        let (one, two) = tokio::join!(one.change(&a, into_b), two.change(&b, into_a));
        let done = [one, two].iter().filter(|done| done.is_success()).count();
        assert_eq!(done, 1, "{one} {two}");
    }
    assert_eq!(ida.names(&top).await.len(), 20);
}

#[tokio::test]
async fn only_whoever_may_can_open_or_change_it() {
    let (mut ida, db) = ida().await;
    let leo = person(&db, "leo").await;
    let mut leo = Browser::logged_in(&ida.raff(), &db, leo).await;
    let top = ida.top().await;
    let trip = ida.add_folder(&top, "Trip").await;
    let day = ida.add_folder(&trip, "Day 1").await;

    // He is not even told that it exists.
    assert_eq!(leo.names(&trip).await, ["404"]);
    assert_eq!(leo.change(&trip, json!({ "name": "x" })).await, StatusCode::NOT_FOUND);
    assert_eq!(leo.cannot_add(&trip, "x").await, StatusCode::NOT_FOUND);

    allow(&db, "leo", &trip, 10).await;
    let (_, folder) = leo.get(&format!("/api/folders/{day}")).await;
    assert_eq!(names(&folder["way"]), ["Trip", "Day 1"], "not what is above it");
    assert_eq!(folder["level"], "view");
    let itself = &folder["itself"];
    assert_eq!((&itself["name"], &itself["folder"]["id"]), (&json!("Day 1"), &json!(trip)));
    let (_, folder) = leo.get(&format!("/api/folders/{trip}")).await;
    assert_eq!(folder["itself"]["folder"], Value::Null, "nobody tells him where it is");
    let (_, folder) = ida.get(&format!("/api/folders/{top}")).await;
    assert_eq!(folder["itself"], Value::Null, "all of a drive is not a folder in a list");
    assert_eq!(leo.names(&top).await, ["404"]);
    assert_eq!(leo.change(&day, json!({ "name": "x" })).await, StatusCode::FORBIDDEN);
    assert_eq!(leo.cannot_add(&trip, "x").await, StatusCode::FORBIDDEN);

    allow(&db, "leo", &trip, 20).await;
    let night = leo.add_folder(&trip, "Night").await;
    assert_eq!(leo.change(&day, json!({ "folder": night })).await, StatusCode::NO_CONTENT);
    // Not into his own drive, and not out of the folder it was given to him in.
    let mine = leo.top().await;
    assert_eq!(leo.change(&day, json!({ "folder": mine })).await, StatusCode::FORBIDDEN);
    assert_eq!(leo.change(&trip, json!({ "folder": mine })).await, StatusCode::FORBIDDEN);
}
