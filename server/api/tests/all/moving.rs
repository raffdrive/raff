//! From one drive to another, and copies, with everything in it.

use std::time::Duration;

use axkit::axum::http::StatusCode;
use raff_db::testing;
use serde_json::{Value, json};
use tokio::task::JoinHandle;
use tokio::time::{sleep, timeout};

use crate::browser::{Browser, disk, owner, person, raff};
use crate::bundles::all_good;
use crate::cleaning::cleaner;
use crate::folders::ida;

fn into(folder: &str) -> Value {
    json!({ "folder": folder })
}

impl Browser {
    /// The ID of something in this folder.
    pub async fn inside(&mut self, folder: &str, name: &str) -> String {
        let (_, folder) = self.get(&format!("/api/folders/{folder}")).await;
        let items = folder["items"].as_array().unwrap();
        let item = items.iter().find(|item| item["name"] == name).unwrap();
        item["id"].as_str().unwrap().into()
    }

    /// The new thing: its ID and its name.
    pub async fn copy(&mut self, item: &str, folder: &str) -> Result<(String, String), StatusCode> {
        let path = format!("/api/items/{item}/copy");
        let (status, new) = self.send("POST", &path, into(folder)).await;
        let text = |name: &str| new[name].as_str().unwrap().to_owned();
        if status == StatusCode::OK { Ok((text("id"), text("name"))) } else { Err(status) }
    }

    /// How full my drives are.
    pub async fn used(&mut self) -> Vec<i64> {
        let (_, drives) = self.get("/api/drives").await;
        drives
            .as_array()
            .unwrap()
            .iter()
            .map(|drive| drive["usedBytes"].as_i64().unwrap())
            .collect()
    }
}

#[tokio::test]
async fn everything_goes_along() {
    let (raff, db) = raff().await;
    let mut sam = owner(&raff).await;
    let mine = sam.top().await;
    let (_, family) = sam.add_drive("Family", None).await;
    let files = [("Trip/Day 1/a", "first"), ("Trip/b", "in both"), ("Trip/c", "twice")];
    sam.upload(&mine, &files).await;
    sam.upload(&mine, &[("Trip/Day 1/a", "newer"), ("d", "twice"), ("Trip/secret", "x")]).await;
    sam.upload(&family, &[("e", "in both")]).await;
    let trip = sam.inside(&mine, "Trip").await;
    let secret = sam.inside(&trip, "secret").await;
    sam.delete(&secret).await;
    let film = sam.begin(&trip, &[("path", "film")], 10).await;
    assert_eq!(sam.go_on(&film, 0, "12345").await, Ok((5, None)));
    assert_eq!(sam.used().await, [23, 7]);

    assert_eq!(sam.change(&trip, into(&family)).await, StatusCode::NO_CONTENT);
    all_good(&db).await;
    assert_eq!(
        (sam.names(&mine).await, sam.names(&family).await),
        (vec!["d".into()], vec!["Trip".into(), "e".into()])
    );
    // "twice" is in both now, and "in both" only in the shared one.
    assert_eq!(sam.used().await, [6, 22]);
    let day = sam.inside(&trip, "Day 1").await;
    let a = sam.inside(&day, "a").await;
    assert_eq!(sam.download(&a).await, "newer");
    let (_, versions) = sam.get(&format!("/api/files/{a}/versions")).await;
    assert_eq!(versions.as_array().unwrap().len(), 2);
    // The upload goes on, into the other drive.
    assert_eq!(sam.go_on(&film, 5, "67890").await.unwrap().0, 10);
    let film = sam.inside(&trip, "film").await;
    assert_eq!(sam.download(&film).await, "1234567890");
    // What was deleted before is not for the others.
    sam.must("POST", &format!("/api/items/{secret}/restore"), Value::Null).await;
    assert_eq!(sam.names(&mine).await, ["d", "secret"]);

    // And back, only one file.
    let c = sam.inside(&trip, "c").await;
    assert_eq!(sam.change(&c, into(&mine)).await, StatusCode::NO_CONTENT);
    assert_eq!(sam.used().await, [6, 27]);
    all_good(&db).await;
}

#[tokio::test]
async fn not_everybody_can_take_something_out_of_a_drive() {
    let (raff, db) = raff().await;
    let mut sam = owner(&raff).await;
    let id_leo = person(&db, "leo").await;
    let mut leo = Browser::logged_in(&raff, &db, id_leo).await;
    let id_leo = id_leo.to_string();
    let mine = leo.top().await;
    let (drive, family) = sam.add_drive("Family", Some(5)).await;
    let trip = sam.add_folder(&family, "Trip").await;
    sam.give(&family, "person", &id_leo, "edit").await;
    assert_eq!(leo.change(&trip, into(&mine)).await, StatusCode::FORBIDDEN);
    sam.give(&family, "person", &id_leo, "manage").await;
    assert_eq!(leo.change(&trip, into(&mine)).await, StatusCode::NO_CONTENT);
    assert_eq!(sam.names(&trip).await, ["404"], "now it is Leo's");

    // Back, but it does not fit any more.
    leo.upload(&trip, &[("a", "123456")]).await;
    assert_eq!(leo.change(&trip, into(&family)).await, StatusCode::INSUFFICIENT_STORAGE);
    assert_eq!((leo.names(&trip).await, leo.used().await), (vec!["a".into()], vec![6, 0]));
    let more = json!({ "limitBytes": 6 });
    sam.must("PUT", &format!("/api/admin/drives/{drive}"), more).await;

    // What must be kept stays where it is, also in a drive that is kept as a whole.
    for (item, why) in [(&trip, "case 7"), (&mine, "case 8")] {
        let keep = json!({ "item": item, "reason": why });
        let keep = sam.must("POST", "/api/admin/keeps", keep).await;
        assert_eq!(leo.change(&trip, into(&family)).await, StatusCode::CONFLICT, "{why}");
        let (_, drives) = sam.get("/api/admin/drives?text=leo").await;
        let is_whole = drives.as_array().unwrap().iter().any(|it| it["hold"] == keep["id"]);
        assert_eq!(is_whole, item == &mine, "an admin sees which drives are on hold");
        let other = leo.add_folder(&mine, why).await;
        let moved = leo.change(&trip, into(&other)).await;
        assert_eq!(moved, StatusCode::NO_CONTENT, "but it can move inside");
        let keep = format!("/api/admin/keeps/{}", keep["id"].as_str().unwrap());
        sam.must("DELETE", &keep, Value::Null).await;
    }
    assert_eq!(leo.change(&trip, into(&family)).await, StatusCode::NO_CONTENT);
    assert_eq!(leo.used().await, [0, 6]);
    all_good(&db).await;
}

#[tokio::test]
async fn a_copy_of_everything() {
    let (raff, db) = raff().await;
    let mut sam = owner(&raff).await;
    let mine = sam.top().await;
    let (_, family) = sam.add_drive("Family", None).await;
    let files = [("Trip/Day 1/a", "first"), ("Trip/b", "both"), ("Trip/gone", "x"), ("c.txt", "c")];
    sam.upload(&mine, &files).await;
    sam.upload(&mine, &[("Trip/Day 1/a", "newer")]).await;
    sam.upload(&family, &[("e", "both")]).await;
    let trip = sam.inside(&mine, "Trip").await;
    let gone = sam.inside(&trip, "gone").await;
    sam.delete(&gone).await;
    let used = sam.used().await;

    // Beside itself: another name, and no more space.
    let file = sam.inside(&mine, "c.txt").await;
    let (copy, name) = sam.copy(&file, &mine).await.unwrap();
    assert_eq!((name.as_str(), sam.download(&copy).await), ("c (2).txt", "c".into()));
    let (second, name) = sam.copy(&trip, &mine).await.unwrap();
    assert_eq!(
        (name.as_str(), sam.names(&second).await),
        ("Trip (2)", vec!["Day 1".to_owned(), "b".to_owned()])
    );
    assert_eq!(sam.used().await, used);
    // One of the two changes, the other one does not.
    let day = sam.inside(&second, "Day 1").await;
    sam.upload(&day, &[("a", "other")]).await;
    let old = sam.inside(&trip, "Day 1").await;
    let [a, b] = [sam.inside(&old, "a").await, sam.inside(&day, "a").await];
    assert_eq!((sam.download(&a).await, sam.download(&b).await), ("newer".into(), "other".into()));
    let (_, versions) = sam.get(&format!("/api/files/{b}/versions")).await;
    assert_eq!(versions.as_array().unwrap().len(), 2, "the older ones are not copied");

    // Into another drive: there it counts, but not what is there already.
    let (third, _) = sam.copy(&trip, &family).await.unwrap();
    assert_eq!(sam.names(&family).await, ["Trip", "e"]);
    assert_eq!(sam.used().await[1], 4 + 5);
    all_good(&db).await;
    for folder in [&trip, &second] {
        sam.delete(folder).await;
        sam.must("DELETE", &format!("/api/trash/{folder}"), Value::Null).await;
    }
    testing::run(&db, "update stored_files set removed_at = '2000-01-01' where removed_at < now()")
        .await;
    assert!(cleaner(&db).all().await);
    let day = sam.inside(&third, "Day 1").await;
    let a = sam.inside(&day, "a").await;
    assert_eq!(sam.download(&a).await, "newer", "the first ones are gone, this one stays");
    all_good(&db).await;
}

/// All of them want the same name, and each gets one.
#[tokio::test]
async fn many_copies_at_the_same_moment() {
    let (raff, db) = raff().await;
    let sam = person(&db, "sam").await;
    let mut one = Browser::logged_in(&raff, &db, sam).await;
    let top = one.top().await;
    one.upload(&top, &[("Trip/a", "a"), ("Trip/b", "b")]).await;
    let trip = one.inside(&top, "Trip").await;
    let copies: Vec<_> = (0..6)
        .map(|_| {
            let (raff, db, trip, top) = (raff.clone(), db.clone(), trip.clone(), top.clone());
            tokio::spawn(async move {
                Browser::logged_in(&raff, &db, sam).await.copy(&trip, &top).await.unwrap()
            })
        })
        .collect();
    for copy in copies {
        assert_eq!(one.names(&copy.await.unwrap().0).await, ["a", "b"]);
    }
    assert_eq!(one.names(&top).await.len(), 7);
    all_good(&db).await;
}

#[tokio::test]
async fn who_may_copy_what() {
    let (raff, db) = raff().await;
    let mut sam = owner(&raff).await;
    let id_leo = person(&db, "leo").await;
    let mut leo = Browser::logged_in(&raff, &db, id_leo).await;
    let mine = leo.top().await;
    let (drive, family) = sam.add_drive("Family", None).await;
    let trip = sam.add_folder(&family, "Trip").await;
    let day = sam.add_folder(&trip, "Day 1").await;
    sam.upload(&day, &[("a", "12345")]).await;
    assert_eq!(leo.copy(&trip, &mine).await, Err(StatusCode::NOT_FOUND));
    sam.give(&family, "person", &id_leo.to_string(), "view").await;
    assert_eq!(leo.copy(&trip, &family).await, Err(StatusCode::FORBIDDEN));
    let (copy, _) = leo.copy(&trip, &mine).await.unwrap();
    assert_eq!(leo.names(&copy).await, ["Day 1"]);
    assert_eq!(leo.copy(&copy, &copy).await, Err(StatusCode::CONFLICT), "into itself");
    assert_eq!(leo.copy(&mine, &copy).await, Err(StatusCode::CONFLICT), "a whole drive");
    assert_eq!(sam.copy(&trip, &day).await, Err(StatusCode::CONFLICT), "into what is in it");

    let less = json!({ "limitBytes": 8 });
    sam.must("PUT", &format!("/api/admin/drives/{drive}"), less).await;
    sam.give(&family, "person", &id_leo.to_string(), "edit").await;
    let other = leo.upload(&mine, &[("b", "6789")]).await;
    let other = other[0]["id"].as_str().unwrap();
    assert_eq!(leo.copy(other, &family).await, Err(StatusCode::INSUFFICIENT_STORAGE));
    assert_eq!(sam.names(&family).await, ["Trip"]);
    all_good(&db).await;
}

/// Both drives have the same bytes, but the disk lost one of the two.
#[tokio::test]
async fn the_good_one_of_two_stays() {
    let (raff, db) = raff().await;
    let mut sam = owner(&raff).await;
    let mine = sam.top().await;
    let (_, family) = sam.add_drive("Family", None).await;
    let good = sam.upload(&mine, &[("Good/a", "the same")]).await;
    let path = testing::texts(&db, "select path from stored_files").await.remove(0);
    let bad = sam.upload(&family, &[("Bad/b", "the same")]).await;
    let [good, bad] = [good, bad].map(|saved| saved[0]["id"].as_str().unwrap().to_owned());
    let lost = "select path from stored_files order by id desc limit 1";
    disk().remove(&testing::texts(&db, lost).await[0]).await.unwrap();
    assert_eq!(cleaner(&db).check_all().await.unwrap(), 1);

    // What is damaged stays damaged in the next drive, and what is good repairs it.
    let folder = sam.inside(&family, "Bad").await;
    let (_, third) = sam.add_drive("Work", None).await;
    assert_eq!(sam.change(&folder, into(&third)).await, StatusCode::NO_CONTENT);
    let damaged = "select count(*) from contents where is_damaged";
    assert_eq!(testing::count(&db, damaged).await, 1);
    let folder = sam.inside(&mine, "Good").await;
    assert_eq!(sam.change(&folder, into(&third)).await, StatusCode::NO_CONTENT);
    assert_eq!(testing::count(&db, damaged).await, 0);
    for file in [good, bad] {
        assert_eq!(sam.download(&file).await, "the same");
    }
    let used = "select path from stored_files where removed_at is null";
    assert_eq!(testing::texts(&db, used).await, [path]);
    assert_eq!(sam.used().await, [0, 0, 8]);
    all_good(&db).await;
}

/// Uploads, moves, copies and cleaning at the same time, all with the same bytes.
#[tokio::test(flavor = "multi_thread")]
async fn a_folder_moves_while_it_is_used() {
    let (raff, db) = raff().await;
    let mut sam = owner(&raff).await;
    let mine = sam.top().await;
    let (_, family) = sam.add_drive("Family", None).await;
    let trip = sam.add_folder(&mine, "Trip").await;
    // The copies are not in the way of the folder that moves.
    let others = [sam.add_folder(&family, "2").await, sam.add_folder(&mine, "2").await];
    let mut again = [sam.again(), sam.again(), sam.again(), sam.again()];
    let [mover, one, two, three] = &mut again;
    let moves = async {
        for to in [&family, &mine].repeat(6) {
            assert_eq!(mover.change(&trip, into(to)).await, StatusCode::NO_CONTENT);
            sleep(Duration::from_millis(5)).await;
        }
    };
    let uploads = async |browser: &mut Browser, who: &str| {
        for round in 0..30 {
            let (own, same) = (format!("{who}{round}"), (round % 3).to_string());
            let files = [(own.as_str(), same.as_str()), ("same", own.as_str()), ("Sub/x", &same)];
            browser.upload(&trip, &files).await;
        }
    };
    let cleaning = async {
        for _ in 0..12 {
            let long_ago =
                "update versions set replaced_at = '2000-01-01' where replaced_at is not null";
            testing::run(&db, long_ago).await;
            assert!(cleaner(&db).all().await);
            sleep(Duration::from_millis(5)).await;
        }
    };
    let copies = async {
        for to in others.iter().cycle().take(12) {
            let (copy, _) = three.copy(&trip, to).await.unwrap();
            three.delete(&copy).await;
            sleep(Duration::from_millis(5)).await;
        }
    };
    tokio::join!(moves, uploads(one, "a"), uploads(two, "b"), cleaning, copies);
    all_good(&db).await;
    assert_eq!(sam.names(&trip).await.len(), 62);
    assert_eq!(sam.names(&mine).await, ["2", "Trip"]);
}

/// Tests like this one have only a single connection to the database. So if one of these kept it
/// while it waits, nobody else could do anything.
#[tokio::test]
async fn whoever_waits_for_a_big_move_stops_nobody_else() {
    let (mut ida, db) = ida().await;
    let top = ida.top().await;
    let trip = ida.add_folder(&top, "Trip").await;
    let big_move = testing::moving(&db, ida.my_drive().await.parse().unwrap()).await;
    let waiting = (0..30).map(|n| {
        let (mut ida, top, trip) = (ida.again(), top.clone(), trip.clone());
        tokio::spawn(async move {
            if n == 0 {
                ida.delete(&trip).await;
            } else {
                ida.upload(&top, &[(&n.to_string(), "x")]).await;
            }
        })
    });
    let waiting: Vec<_> = waiting.collect();
    for _ in 0..50 {
        let quick = timeout(Duration::from_secs(1), ida.get("/api/drives"));
        assert_eq!(quick.await.expect("everybody waits").0, StatusCode::OK);
        sleep(Duration::from_millis(10)).await;
    }
    assert!(!waiting.iter().any(JoinHandle::is_finished));
    drop(big_move);
    for one in waiting {
        one.await.unwrap();
    }
    assert_eq!(ida.names(&top).await.len(), 29);
    all_good(&db).await;
}
