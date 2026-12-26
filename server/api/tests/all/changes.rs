//! Nobody misses a change, and nobody hears about what is not for them.

use std::collections::HashSet;

use axkit::axum::http::StatusCode;
use raff_db::changes::{self, Kind};
use raff_db::{Db, testing};
use serde_json::{Value, json};
use uuid::Uuid;

use crate::browser::{Browser, raff, owner, person};
use crate::cleaning::clean;
use crate::folders::ida;
use crate::sharing::three;

impl Browser {
    /// Everything that is new after this place, and the next place.
    async fn news(&mut self, after: &str) -> (Vec<(String, String)>, String) {
        let mut all = Vec::new();
        let mut after = after.to_owned();
        loop {
            let (status, news) = self.get(&format!("/api/changes?after={after}")).await;
            assert_eq!((status, &news["startAgain"]), (StatusCode::OK, &json!(false)));
            let text = |value: &Value| value.as_str().unwrap().to_owned();
            let changes = news["changes"].as_array().unwrap();
            all.extend(changes.iter().map(|change| (text(&change["kind"]), text(&change["item"]))));
            after = text(&news["next"]);
            if news["hasMore"] == false {
                return (all, after);
            }
        }
    }

    async fn place(&mut self) -> String {
        self.get("/api/changes").await.1["next"].as_str().unwrap().into()
    }

    /// Waits for what the others did, and then nothing that this device knows may count any more.
    async fn has_to_start_again(&mut self, db: &Db, after: &str) -> String {
        testing::settle(db).await;
        let (_, news) = self.get(&format!("/api/changes?after={after}")).await;
        assert_eq!((&news["startAgain"], &news["changes"]), (&json!(true), &json!([])));
        news["next"].as_str().unwrap().into()
    }
}

#[tokio::test]
async fn everybody_hears_about_what_they_can_open() {
    let (raff, db) = raff().await;
    let mut sam = owner(&raff).await;
    let id_leo = person(&db, "leo").await;
    let mut leo = Browser::logged_in(&raff, &db, id_leo).await;
    let id_leo = id_leo.to_string();
    let top = sam.top().await;
    let (trip, other) = (sam.add_folder(&top, "Trip").await, sam.add_folder(&top, "Other").await);
    leo.top().await;
    testing::settle(&db).await;
    let (start_sam, start_leo) = (sam.place().await, leo.place().await);
    assert_eq!(sam.news(&start_sam).await.0, []);

    let one = |kind: &str, item: &str| (kind.to_owned(), item.to_owned());
    sam.give(&trip, "person", &id_leo, "view").await;
    let day = sam.add_folder(&trip, "Day 1").await;
    let secret = sam.add_folder(&other, "Secret").await;
    testing::settle(&db).await;
    let (news, next) = leo.news(&start_leo).await;
    assert_eq!(news, [one("shared", &trip), one("saved", &day)], "not about the secret");
    let (news, _) = sam.news(&start_sam).await;
    assert_eq!(news, [one("shared", &trip), one("saved", &day), one("saved", &secret)]);

    sam.change(&day, json!({ "name": "Day 2" })).await;
    sam.delete(&day).await;
    testing::settle(&db).await;
    let (news, next) = leo.news(&next).await;
    assert_eq!(news, [one("moved", &day), one("trashed", &day)], "it is gone before he asks");
    sam.must("POST", &format!("/api/items/{day}/restore"), Value::Null).await;
    testing::settle(&db).await;
    assert_eq!(leo.news(&next).await.0, [one("restored", &day)]);
}

/// Leo hears when something goes to where he may not look, but not where that is.
#[tokio::test]
async fn what_leaves_a_shared_folder() {
    let (mut ida, db) = ida().await;
    let id_leo = person(&db, "leo").await;
    let mut leo = Browser::logged_in(&ida.raff(), &db, id_leo).await;
    let top = ida.top().await;
    let trip = ida.add_folder(&top, "Trip").await;
    let secret = ida.add_folder(&top, "Secret").await;
    let files = [("Trip/a", "a"), ("Trip/b", "b"), ("Secret/c", "c"), ("Secret/d", "d")];
    let saved = ida.upload(&top, &files).await;
    let [a, b, c, d] = [0, 1, 2, 3].map(|n| saved[n]["id"].as_str().unwrap().to_owned());
    ida.give(&trip, "person", &id_leo.to_string(), "view").await;
    testing::settle(&db).await;
    let start = leo.place().await;

    ida.change(&a, json!({ "folder": secret })).await;
    ida.delete(&b).await;
    ida.must("DELETE", &format!("/api/trash/{b}"), Value::Null).await;
    clean(&db).await; // it is not even in the database any more
    ida.delete(&c).await; // this was never for him
    ida.change(&d, json!({ "folder": trip })).await;
    ida.change(&a, json!({ "name": "not for him any more" })).await;
    testing::settle(&db).await;
    let (_, news) = leo.get(&format!("/api/changes?after={start}")).await;
    let items = news["items"].clone();
    let news = news["changes"].as_array().unwrap().iter();
    let news: Vec<_> = news.map(|c| [&c["kind"], &c["item"], &c["from"], &c["folder"]]).collect();
    let null = &Value::Null;
    // Only what he can open now, and how it is now.
    assert_eq!(crate::folders::names(&items), ["d"]);
    let expected = [
        [&json!("moved"), &json!(a), &json!(trip), null],
        [&json!("trashed"), &json!(b), &json!(trip), null],
        [&json!("moved"), &json!(d), null, &json!(trip)],
    ];
    assert_eq!(news, expected);
}

/// Whatever closes something, a phone that was away must not keep showing it.
#[tokio::test]
async fn whoever_lost_something_starts_again() {
    let (mut sam, mut ida, mut leo, db, _) = three().await;
    let id_leo = testing::id_of(&db, "leo").await.to_string();
    let top = ida.top().await;
    leo.top().await;
    let above = ida.add_folder(&top, "Trips").await;
    let trip = ida.add_folder(&above, "Trip").await;
    testing::settle(&db).await;
    let next = leo.place().await;

    // Somebody took it from him.
    ida.give(&trip, "person", &id_leo, "view").await;
    let access = ida.get(&format!("/api/items/{trip}/access")).await.1;
    let line = access.as_array().unwrap().iter().find(|line| line["name"] == "leo").unwrap();
    let line = format!("/api/items/{trip}/access/{}", line["id"].as_str().unwrap());
    ida.must("DELETE", &line, Value::Null).await;
    let next = leo.has_to_start_again(&db, &next).await;
    assert_eq!(leo.news(&next).await.0, [], "only once");

    // Into a group, out of it, and the whole group is gone.
    let group = sam.must("POST", "/api/admin/groups", json!({ "name": "Sales" })).await;
    let group = format!("/api/admin/groups/{}", group["id"].as_str().unwrap());
    let member = format!("{group}/people/{id_leo}");
    sam.must("PUT", &member, Value::Null).await;
    let next = leo.has_to_start_again(&db, &next).await;
    sam.must("DELETE", &member, Value::Null).await;
    let next = leo.has_to_start_again(&db, &next).await;
    sam.must("PUT", &member, Value::Null).await;
    sam.must("DELETE", &group, Value::Null).await;
    let next = leo.has_to_start_again(&db, &next).await;

    // The folder above goes, and he does not even know that there is one.
    ida.give(&trip, "person", &id_leo, "view").await;
    testing::settle(&db).await;
    let (news, next) = leo.news(&next).await;
    assert_eq!(news.len(), 1);
    ida.delete(&above).await;
    let next = leo.has_to_start_again(&db, &next).await;
    ida.must("POST", &format!("/api/items/{above}/restore"), Value::Null).await;
    let next = leo.has_to_start_again(&db, &next).await;

    // It is deleted for ever before he comes back.
    ida.delete(&above).await;
    ida.must("DELETE", &format!("/api/trash/{above}"), Value::Null).await;
    clean(&db).await;
    let next = leo.has_to_start_again(&db, &next).await;
    assert_eq!(leo.news(&next).await.0, []);
    let place = ida.place().await;
    assert_eq!(ida.news(&place).await.0, [], "nothing closed for her");
}

/// A save that began first can finish last. Whoever asks in between must not jump over it.
#[tokio::test(flavor = "multi_thread")]
async fn a_slow_save_is_not_forgotten() {
    let (mut ida, db) = ida().await;
    let (_, drives) = ida.get("/api/drives").await;
    let drive: Uuid = drives[0]["id"].as_str().unwrap().parse().unwrap();
    testing::settle(&db).await;
    let start = ida.place().await;
    let (slow, fast) = (Uuid::now_v7(), Uuid::now_v7());
    let mut tx = db.begin().await.unwrap();
    changes::add(&mut *tx, drive, &[slow], Kind::Saved).await.unwrap();
    changes::add(&db, drive, &[fast], Kind::Saved).await.unwrap();
    let (news, next) = ida.news(&start).await;
    assert_eq!(news, [], "it has to wait for the slow one");
    tx.commit().await.unwrap();
    testing::settle(&db).await;
    let news: Vec<_> = ida.news(&next).await.0.into_iter().map(|(_, item)| item).collect();
    assert_eq!(news, [slow.to_string(), fast.to_string()]);
}

/// Many save at the same moment, and somebody asks all the time.
#[tokio::test(flavor = "multi_thread")]
async fn nobody_misses_anything() {
    let (mut ida, db) = ida().await;
    let top = ida.top().await;
    let mut next = ida.place().await;
    let writers = (0..8).map(|writer| {
        let (mut ida, top) = (ida.again(), top.clone());
        tokio::spawn(async move {
            for round in 0..15 {
                let names: Vec<_> = (0..20).map(|n| format!("{writer}/{round}/{n}")).collect();
                let files: Vec<_> = names.iter().map(|name| (name.as_str(), "x")).collect();
                ida.upload(&top, &files).await;
            }
        })
    });
    let writers: Vec<_> = writers.collect();
    let mut heard = HashSet::new();
    loop {
        let is_last = writers.iter().all(|writer| writer.is_finished());
        if is_last {
            testing::settle(&db).await;
        }
        let (news, after) = ida.news(&next).await;
        for (_, item) in news {
            assert!(heard.insert(item), "twice");
        }
        next = after;
        if is_last {
            break;
        }
    }
    let all = testing::ids(&db, "select id from nodes where parent_id is not null").await;
    assert_eq!(heard.len(), 8 * (1 + 15 + 15 * 20));
    assert!(all.iter().all(|id| heard.contains(&id.to_string())));
}

#[tokio::test]
async fn whoever_was_away_too_long_starts_again() {
    let (mut ida, db) = ida().await;
    let next = ida.place().await;
    let parts: Vec<i64> = next.split('.').map(|part| part.parse().unwrap()).collect();
    let [list, tx, id, at] = parts[..] else { panic!("{next}") };
    let day = 24 * 60 * 60;
    for (place, start_again) in [
        (format!("{list}.{tx}.{id}.{}", at - 88 * day), false),
        (format!("{list}.{tx}.{id}.{}", at - 90 * day), true),
        (format!("{}.{tx}.{id}.{at}", list ^ 1), true), // restored from a backup
        (format!("{list}.{}.{id}.{at}", tx + 1_000_000), true),
        ("nonsense".into(), true),
    ] {
        let (_, news) = ida.get(&format!("/api/changes?after={place}")).await;
        assert_eq!(news["startAgain"], start_again, "{place}");
        ida.news(news["next"].as_str().unwrap()).await;
    }

    testing::run(&db, "update changes set at = at - interval '91 days'").await;
    raff_db::keep_house(&db).await.unwrap();
    assert_eq!(testing::count(&db, "select count(*) from changes").await, 0);
}
