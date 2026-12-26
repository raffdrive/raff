//! Nobody misses a change, and nobody hears about what is not for them.

use std::collections::HashSet;

use axkit::axum::http::StatusCode;
use raff_db::changes::{self, Kind};
use raff_db::testing;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::browser::{Browser, raff, owner, person};
use crate::folders::ida;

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
    assert_eq!(news, [one("trashed", &day)], "it is gone before he asks");
    sam.must("POST", &format!("/api/items/{day}/restore"), Value::Null).await;
    testing::settle(&db).await;
    assert_eq!(leo.news(&next).await.0, [one("restored", &day)]);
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
