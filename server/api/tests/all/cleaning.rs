//! What nobody can get back any more leaves the disk, and nothing else.

use std::convert::Infallible;
use std::path::{Path, PathBuf};

use axkit::axum::body::Body;
use axkit::axum::http::StatusCode;
use futures_util::stream;
use raff_api::cleaning::Cleaner;
use raff_db::{Db, testing};
use serde_json::Value;

use crate::browser::{Browser, disk};
use crate::bundles::all_good;
use crate::folders::ida;

pub fn cleaner(db: &Db) -> Cleaner {
    Cleaner { db: db.clone(), disk: disk(), days: 30 }
}

pub async fn clean(db: &Db) {
    assert!(cleaner(db).all().await);
    all_good(db).await;
}

pub async fn later(db: &Db) {
    for older in [
        "update nodes set trashed_at = trashed_at - interval '31 days' where trashed_at > '-infinity'",
        "update versions set replaced_at = replaced_at - interval '31 days'",
        "update stored_files set removed_at = removed_at - interval '31 days',
           saved_at = saved_at - interval '31 days', created_at = created_at - interval '31 days'",
        "update uploads set used_at = used_at - interval '31 days'",
    ] {
        testing::run(db, older).await;
    }
}

async fn count(db: &Db, sql: &'static str) -> i64 {
    testing::count(db, sql).await
}

const CONTENTS: &str = "select count(*) from contents";
const STORED: &str = "select count(*) from stored_files";
const REMOVED: &str = "select count(*) from stored_files where removed_at is not null";

async fn on_disk(paths: &[String]) -> usize {
    let mut there = 0;
    for path in paths {
        there += usize::from(disk().read(path, 0, 1).await.is_ok());
    }
    there
}

fn on_this_computer(path: &str) -> PathBuf {
    Path::new(env!("CARGO_TARGET_TMPDIR")).join("files").join(path)
}

fn id(saved: &Value) -> &str {
    saved["id"].as_str().unwrap()
}

#[tokio::test]
async fn a_deleted_file_leaves_the_disk_a_week_after_the_trash() {
    let (mut ida, db) = ida().await;
    let top = ida.top().await;
    let gone = ida.upload(&top, &[("a", "only here"), ("b", "twice")]).await;
    let stays = ida.upload(&top, &[("c", "twice"), ("d", &"x".repeat(3000))]).await;
    let paths = testing::texts(&db, "select path from stored_files order by id").await;
    for file in [&gone[0], &gone[1]] {
        ida.delete(id(file)).await;
    }
    clean(&db).await;
    assert_eq!(count(&db, CONTENTS).await, 3, "still in the trash");

    testing::run(&db, "update nodes set trashed_at = trashed_at - interval '30 days'").await;
    clean(&db).await;
    assert_eq!(count(&db, CONTENTS).await, 2, "'twice' has another file");
    assert_eq!(count(&db, "select count(*) from nodes").await, 3);
    assert_eq!(ida.get("/api/drives").await.1[0]["usedBytes"], 3005);
    assert_eq!(ida.download(id(&stays[0])).await, "twice");

    // The hour after: what is left moved together, and the old one waits a week for the backups.
    assert_eq!((count(&db, REMOVED).await, on_disk(&paths).await), (1, 2));
    later(&db).await;
    clean(&db).await;
    assert_eq!((count(&db, REMOVED).await, on_disk(&paths).await), (0, 1));
    assert_eq!(ida.download(id(&stays[0])).await, "twice");
}

#[tokio::test]
async fn a_folder_goes_with_everything_in_it() {
    let (mut ida, db) = ida().await;
    let top = ida.top().await;
    let files: Vec<_> =
        (0..250).map(|n| (format!("Trip/{}/{}/{n}", n % 7, n % 3), n.to_string())).collect();
    let files: Vec<_> = files.iter().map(|(path, bytes)| (path.as_str(), bytes.as_str())).collect();
    let saved = ida.upload(&top, &files).await;
    ida.upload(&top, &[("stays", "1")]).await;
    let trip = ida.get(&format!("/api/folders/{top}")).await.1["items"][0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    ida.delete(&trip).await;
    testing::run(&db, "update nodes set trashed_at = trashed_at - interval '31 days'").await;
    // This one was deleted before its folder, but its own time is not over yet.
    let late = "update nodes set trashed_at = now() - interval '29 days' where name = '8'";
    testing::run(&db, late).await;
    // And this one must be kept, whatever happens to its folder.
    testing::run(
        &db,
        "insert into keeps (node_id, reason, created_by)
        select id, 'a legal case', id from nodes where name = '9'",
    )
    .await;
    clean(&db).await;
    let left = testing::texts(&db, "select name from nodes order by name collate by_name").await;
    assert_eq!(left, ["", "0", "2", "8", "9", "stays", "Trip"]);
    let (status, back) =
        ida.send("POST", &format!("/api/items/{}/restore", id(&saved[8])), Value::Null).await;
    assert_eq!(back["folder"], top, "{status} {back}");
    assert_eq!(ida.names(&top).await, ["8", "stays"]);

    testing::run(&db, "delete from keeps").await;
    clean(&db).await;
    assert_eq!(count(&db, "select count(*) from nodes").await, 3);
}

#[tokio::test]
async fn old_versions_go() {
    let (mut ida, db) = ida().await;
    let top = ida.top().await;
    for n in 0..5 {
        ida.upload(&top, &[("a", &n.to_string()), ("other", "same")]).await;
    }
    clean(&db).await;
    assert_eq!(count(&db, "select count(*) from versions").await, 6);
    later(&db).await;
    clean(&db).await;
    assert_eq!(count(&db, "select count(*) from versions").await, 2);
    assert_eq!(count(&db, CONTENTS).await, 2);
}

#[tokio::test]
async fn what_never_became_a_file() {
    let (mut ida, db) = ida().await;
    let top = ida.top().await;
    let upload = ida.begin(&top, &[("path", "film")], 10).await;
    ida.go_on(&upload, 0, "half").await.unwrap();
    // Raff stopped in the middle of a bundle.
    let lost = raff_db::saving::begin(&db, ".tar").await.unwrap();
    disk().create(&lost.path).await.unwrap().confirm().await.unwrap();
    let paths = testing::texts(&db, "select path from stored_files").await;
    clean(&db).await;
    assert_eq!(on_disk(&paths).await, 2);
    testing::run(&db, "update stored_files set created_at = now() - interval '2 days'").await;
    clean(&db).await;
    assert_eq!(on_disk(&paths).await, 1, "the upload can still go on");
    assert_eq!(ida.go_on(&upload, 4, "a").await.unwrap().0, 5);
    let empty = ida.begin(&top, &[("path", "nothing came")], 10).await;
    testing::run(&db, "update uploads set used_at = now() - interval '25 hours'").await;
    clean(&db).await;
    assert_eq!(ida.is_here(&empty).await, Err(StatusCode::NOT_FOUND), "it only takes room");
    assert_eq!(ida.is_here(&upload).await, Ok(5));
    later(&db).await;
    clean(&db).await;
    assert_eq!((count(&db, STORED).await, on_disk(&paths).await), (0, 0));
}

#[tokio::test]
async fn one_that_the_disk_does_not_delete_stops_nothing() {
    let (mut ida, db) = ida().await;
    let top = ida.top().await;
    for n in ["0", "1", "2"] {
        let saved = ida.upload(&top, &[(n, n)]).await;
        ida.delete(id(&saved[0])).await;
    }
    let path = testing::texts(&db, "select path from stored_files order by id").await.remove(0);
    let path = on_this_computer(&path);
    std::fs::remove_file(&path).unwrap();
    std::fs::create_dir(&path).unwrap(); // this is not how a folder can be deleted
    for _ in 0..2 {
        later(&db).await;
        assert_eq!(cleaner(&db).all().await, count(&db, REMOVED).await == 3);
    }
    assert_eq!(count(&db, STORED).await, 1);
    std::fs::remove_dir(&path).unwrap();
    clean(&db).await;
    assert_eq!(count(&db, STORED).await, 0);
}

/// Somebody goes on in the last minute of the week.
#[tokio::test]
async fn an_upload_that_goes_on_is_not_old() {
    let (mut ida, db) = ida().await;
    let top = ida.top().await;
    let upload = ida.begin(&top, &[("path", "film")], 10).await;
    ida.go_on(&upload, 0, "01234").await.unwrap();
    testing::run(&db, "update uploads set used_at = now() - interval '8 days'").await;
    let cleaning = db.clone();
    let rest = stream::once(async move {
        clean(&cleaning).await;
        Ok::<_, Infallible>("56789")
    });
    let (_, file) = ida.go_on(&upload, 5, Body::from_stream(rest)).await.unwrap();
    assert_eq!(ida.download(&file.unwrap()).await, "0123456789");
}

/// The drive has most of a bundle already, so most of that file on the disk is not needed.
#[tokio::test]
async fn the_same_again_does_not_stay_on_the_disk() {
    let (mut ida, db) = ida().await;
    let top = ida.top().await;
    let big = "x".repeat(3_000_000);
    ida.upload(&top, &[("a", &big)]).await;
    ida.upload(&top, &[("b", &big), ("c", "new")]).await;
    ida.upload(&top, &[("d", "alone")]).await;
    clean(&db).await;
    let files = "select count(*) from stored_files where removed_at is null and bytes > 1000000";
    assert_eq!(count(&db, files).await, 1);
    assert_eq!((count(&db, REMOVED).await, count(&db, STORED).await), (1, 4));
    assert_eq!(ida.names(&top).await, ["a", "b", "c", "d"]);
}

#[tokio::test]
async fn many_small_ones_become_one() {
    let (mut ida, db) = ida().await;
    let top = ida.top().await;
    let mut files = Vec::new();
    for n in 0..100 {
        let text = n.to_string();
        files.push((ida.upload(&top, &[(&text, &text)]).await[0].clone(), text));
    }
    clean(&db).await;
    assert_eq!(count(&db, STORED).await, 100, "all of them are new");
    testing::run(&db, "update stored_files set saved_at = now() - interval '2 hours'").await;
    clean(&db).await;
    assert_eq!((count(&db, STORED).await, count(&db, REMOVED).await), (101, 100));
    for (file, text) in files {
        assert_eq!(ida.download(id(&file)).await, text);
    }
}

#[tokio::test]
async fn a_damaged_one_does_not_stop_the_others() {
    let (mut ida, db) = ida().await;
    let top = ida.top().await;
    for n in 0..250 {
        let text = n.to_string();
        ida.upload(&top, &[(&text, &text)]).await;
    }
    testing::run(&db, "update stored_files set saved_at = now() - interval '2 hours'").await;
    let path = testing::texts(&db, "select path from stored_files order by id").await.remove(0);
    let bytes = std::fs::read(on_this_computer(&path)).unwrap();
    std::fs::remove_file(on_this_computer(&path)).unwrap();
    assert!(cleaner(&db).all().await);
    let used = "select count(*) from stored_files where removed_at is null";
    assert_eq!(count(&db, used).await, 53, "two new ones, 50 that wait for more, and this one");
    let damaged = "select count(*) from contents where is_damaged";
    assert_eq!(count(&db, damaged).await, 1);
    // Somebody copies it back from the backup.
    std::fs::write(on_this_computer(&path), bytes).unwrap();
    assert_eq!(cleaner(&db).check_all().await.unwrap(), 0);
    assert_eq!(count(&db, damaged).await, 0);
    all_good(&db).await;
}

#[tokio::test]
async fn damaged_bytes_never_replace_anything() {
    let (mut ida, db) = ida().await;
    let top = ida.top().await;
    let saved = ida.upload(&top, &[("a", "gone soon"), ("good", "good"), ("bad", "bad")]).await;
    ida.delete(id(&saved[0])).await;
    let path = testing::texts(&db, "select path from stored_files").await.remove(0);
    let path = on_this_computer(&path);
    let mut tar = std::fs::read(&path).unwrap();
    let at = tar.windows(3).rposition(|three| three == b"bad").unwrap();
    tar[at] = b'm';
    std::fs::write(&path, tar).unwrap();
    testing::run(&db, "update nodes set trashed_at = trashed_at - interval '31 days'").await;
    testing::run(&db, "update stored_files set bytes = bytes * 10").await;
    assert!(cleaner(&db).all().await);
    let old = "select count(*) from contents c join stored_files s on s.id = stored_file_id
        where is_damaged and removed_at is null";
    assert_eq!(count(&db, old).await, 1, "it is still needed for what is damaged");
    assert_eq!(ida.download(id(&saved[1])).await, "good");
    let stored = count(&db, STORED).await;
    assert!(cleaner(&db).all().await);
    assert_eq!(count(&db, STORED).await, stored, "it does not try again and again");
    assert_eq!(cleaner(&db).check_all().await.unwrap(), 1);
}

/// The disk lost some files, and whoever has them uploads them again.
#[tokio::test]
async fn uploading_it_again_repairs_it() {
    let (mut ida, db) = ida().await;
    let top = ida.top().await;
    let files = [("a", "one"), ("b", "two"), ("c", "three"), ("d", "four")];
    let saved = ida.upload(&top, &files).await;
    let path = testing::texts(&db, "select path from stored_files").await.remove(0);
    disk().remove(&path).await.unwrap();
    assert_eq!(cleaner(&db).check_all().await.unwrap(), 1);

    assert_eq!(ida.upload(&top, &files[..1]).await[0], saved[0]);
    assert_eq!(ida.upload_as("skip", &top, &files[1..2]).await[0], saved[1]);
    ida.upload(&top, &[("another name", "three")]).await;
    assert_eq!(count(&db, REMOVED).await, 0, "one is still missing");
    let upload = ida.begin(&top, &[("path", "d")], 4).await;
    ida.go_on(&upload, 0, "four").await.unwrap();
    for (n, (_, bytes)) in files.iter().enumerate() {
        assert_eq!(ida.download(id(&saved[n])).await, *bytes);
    }
    assert_eq!(count(&db, "select count(*) from versions").await, 5, "nothing is newer");
    assert_eq!(count(&db, REMOVED).await, 1, "nobody needs the one that is gone");
    assert_eq!(ida.get("/api/drives").await.1[0]["usedBytes"], 15);
    all_good(&db).await;
}

#[tokio::test]
async fn every_byte_is_read_again_once_a_month() {
    let (mut ida, db) = ida().await;
    let top = ida.top().await;
    ida.upload(&top, &[("a", "one"), ("b", "")]).await;
    ida.upload(&top, &[("c", "two")]).await;
    assert_eq!(cleaner(&db).check_all().await.unwrap(), 0);
    let fresh = "select count(*) from stored_files where checked_at > now() - interval '1 day'";
    testing::run(&db, "update stored_files set checked_at = now() - interval '29 days'").await;
    clean(&db).await;
    assert_eq!(count(&db, fresh).await, 0);
    testing::run(&db, "update stored_files set checked_at = now() - interval '31 days'").await;
    clean(&db).await;
    assert_eq!(count(&db, fresh).await, 2);

    let path = testing::texts(&db, "select path from stored_files order by id").await.remove(1);
    disk().remove(&path).await.unwrap();
    assert_eq!(cleaner(&db).check_all().await.unwrap(), 1);
}

/// Uploads, deletions and cleaning, all about the same few bytes.
#[tokio::test(flavor = "multi_thread")]
async fn uploads_and_cleaning_want_the_same_bytes() {
    let (mut ida, db) = ida().await;
    let top = ida.top().await;
    let people = (0..6).map(|n| {
        let (mut ida, top): (Browser, _) = (ida.again(), top.clone());
        tokio::spawn(async move {
            for round in 0..40 {
                let files =
                    [0, 1, 2, 3].map(|m| (format!("{n}-{m}"), ((round + m * n) % 5).to_string()));
                let files = files.each_ref().map(|(name, bytes)| (name.as_str(), bytes.as_str()));
                let saved = ida.upload(&top, &files).await;
                for file in saved.as_array().unwrap() {
                    assert_eq!(file["problem"], Value::Null);
                }
                for (at, (_, bytes)) in files.iter().enumerate() {
                    assert_eq!(ida.download(id(&saved[at])).await, *bytes);
                }
                ida.delete(id(&saved[round % 4])).await;
                ida.delete(id(&saved[(round + 1) % 4])).await;
            }
        })
    });
    let people: Vec<_> = people.collect();
    let cleaners = (0..2).map(|_| {
        let db = db.clone();
        // No days in the trash at all: every deletion is final at once.
        tokio::spawn(async move {
            loop {
                assert!(Cleaner { days: 0, ..cleaner(&db) }.all().await);
                testing::run(
                    &db,
                    "update stored_files set removed_at = removed_at - interval '8 days'",
                )
                .await;
            }
        })
    });
    let cleaners: Vec<_> = cleaners.collect();
    for person in people {
        person.await.unwrap();
    }
    for cleaner in cleaners {
        cleaner.abort();
        assert!(cleaner.await.unwrap_err().is_cancelled(), "cleaning failed");
    }
    all_good(&db).await;
    let mut names = ida.names(&top).await;
    names.truncate(3);
    assert_eq!(names.len(), 3);
}

#[tokio::test]
async fn what_is_in_a_kept_folder_stays_in_it() {
    let (mut ida, db) = ida().await;
    let top = ida.top().await;
    let saved = ida.upload(&top, &[("Case/a", "a")]).await;
    ida.delete(id(&saved[0])).await;
    let case = ida.get(&format!("/api/folders/{top}")).await.1["items"][0].clone();
    ida.delete(id(&case)).await;
    for sql in [
        "update nodes set trashed_at = '-infinity' where name = 'Case'", // deleted for ever
        "insert into keeps (node_id, reason, created_by)
           select id, 'a legal case', id from nodes where name = 'Case'",
    ] {
        testing::run(&db, sql).await;
    }
    clean(&db).await;
    later(&db).await;
    clean(&db).await;
    assert_eq!(count(&db, "select count(*) from nodes").await, 3);
}

/// The database is from a backup, and the disk has something newer.
#[tokio::test]
async fn a_file_that_the_database_does_not_know() {
    let (mut ida, db) = ida().await;
    let top = ida.top().await;
    ida.upload(&top, &[("a", "a")]).await;
    let mine = testing::texts(&db, "select path from stored_files").await;
    let newer = raff_db::saving::begin(&db, ".tar").await.unwrap().path;
    disk().create(&newer).await.unwrap();
    assert!(!cleaner(&db).unknown().await.unwrap().contains(&newer));

    testing::run(&db, "delete from stored_files where saved_at is null").await;
    let unknown = cleaner(&db).unknown().await.unwrap();
    assert!(unknown.contains(&newer) && !unknown.contains(&mine[0]));
    disk().remove(&newer).await.unwrap();
}
